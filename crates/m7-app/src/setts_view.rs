//! The picture of stone setts laid in fans: one small pattern, generated from the paving's
//! own description (`m7_scene::setts`: where every stone and joint lies), drawn on the
//! triangles laid in setts (`road_view::LAYER_SETTS`): stone streets, the junction pieces
//! that are theirs, the squares paved in setts. The tyres meet the same stones
//! (`SceneTerrain::sett_place` says where a point lies on the paving, for both).
//!
//! The pattern is one period of the paving (`setts::TILE`, 4.8 m by 4.8 m), the stones in
//! flat tones of their own and earth in the joints, with its smaller copies for the
//! distance. It is the game's first texture, and made in code: no file.
//!
//! A sett triangle's vertex colour is the stone's plain colour (`PLAIN`); the pattern
//! holds each texel's colour over `LIFT` times that, and the material multiplies by
//! `LIFT`, so the three together are the texel's colour.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use m7_scene::setts;
use m7_scene::terrain::SceneTerrain;

use crate::meshes::MeshBuilder;
use crate::quality::Preset;

/// The plain colour of a paving in setts (sRGB, as the palette is written): the vertex
/// colour of every sett triangle.
/// The paving's mean, stones and joints (`tests::pattern_fits_and_its_mean_is_plain`).
pub(crate) const PLAIN: [f32; 4] = [0.41, 0.40, 0.38, 1.0];
/// Not a colour: set as a builder's colour it says the triangles that follow are laid in
/// setts (`MeshBuilder::tri` keeps them apart; `place` puts them on their paving).
pub(crate) const LAID: [f32; 4] = [-1.0, 0.0, 0.0, 1.0];
/// The pattern's texels hold their colour over this times `PLAIN`, so that every texel
/// fits in 0..1 (the palest stone is about 2.3 times `PLAIN` in linear light).
const LIFT: f32 = 2.5;
/// The earth in the joints (sRGB). A look choice.
const EARTH: [f64; 3] = [0.23, 0.21, 0.18];

/// The colour of the paving at a place (across, along) [m], sRGB as the palette is
/// written: the stone's own tone of granite grey (a look choice: lightness 0.80 to 1.16 of
/// the mean by its first seed, a warm or cool cast by its second), darkening into the
/// joint's earth with depth.
pub(crate) fn colour_at(d: f64, s: f64) -> [f64; 3] {
    let st = setts::stone(d, s);
    let tone = 0.80 + 0.36 * st.tone[0];
    let cast = 0.03 * (st.tone[1] - 0.5);
    let stone = [0.50 * tone + cast, 0.49 * tone, 0.47 * tone - cast];
    let k = (st.below / setts::JOINT_DEPTH).clamp(0.0, 1.0).powf(1.5);
    std::array::from_fn(|i| stone[i] * (1.0 - k) + EARTH[i] * k)
}

fn to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn to_srgb(c: f64) -> f64 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// What a texel of the pattern holds for a colour (sRGB) of the paving, in linear light:
/// the colour over `LIFT` times `PLAIN`.
fn held(colour: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| to_linear(colour[i]) / (LIFT as f64 * to_linear(PLAIN[i] as f64)))
}

/// A texel's colour (sRGB bytes of the pattern) back as the paving's colour (sRGB).
#[cfg(test)]
fn shown(texel: [u8; 3]) -> [f64; 3] {
    std::array::from_fn(|i| to_srgb(to_linear(texel[i] as f64 / 255.0) * LIFT as f64 * to_linear(PLAIN[i] as f64)))
}

/// The pattern, `size` texels each way for one period of the paving, with its smaller
/// copies down to one texel: per level the RGBA bytes (sRGB), row by row, across the
/// paving along a row and along it from row to row. Each texel is the mean in linear
/// light of the paving's colour at four places in it (a joint is two texels wide at 1024).
pub(crate) fn levels(size: usize) -> Vec<Vec<u8>> {
    let mut lin = vec![[0.0f64; 3]; size * size];
    for y in 0..size {
        for x in 0..size {
            let mut c = [0.0; 3];
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let h = held(colour_at((x as f64 + ox) / size as f64 * setts::TILE[0], (y as f64 + oy) / size as f64 * setts::TILE[1]));
                for i in 0..3 {
                    c[i] += 0.25 * h[i];
                }
            }
            lin[y * size + x] = c;
        }
    }
    let bytes = |lin: &[[f64; 3]]| lin.iter().flat_map(|c| [0, 1, 2, 3].map(|i| if i == 3 { 255 } else { (to_srgb(c[i].clamp(0.0, 1.0)) * 255.0).round() as u8 })).collect::<Vec<u8>>();
    let mut out = vec![bytes(&lin)];
    let mut n = size;
    while n > 1 {
        let half = n / 2;
        let next: Vec<[f64; 3]> = (0..half * half)
            .map(|k| {
                let (x, y) = (2 * (k % half), 2 * (k / half));
                std::array::from_fn(|i| 0.25 * (lin[y * n + x][i] + lin[y * n + x + 1][i] + lin[(y + 1) * n + x][i] + lin[(y + 1) * n + x + 1][i]))
            })
            .collect();
        out.push(bytes(&next));
        lin = next;
        n = half;
    }
    out
}

/// The pattern as an image: repeating, its smaller copies with it, read with `filter`
/// samples along the steepest direction (anisotropic filtering; 1: none).
pub(crate) fn pattern(size: usize, filter: u16) -> Image {
    let levels = levels(size);
    let mut im = Image::new(
        Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        levels[0].clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    im.texture_descriptor.mip_level_count = levels.len() as u32;
    im.data = Some(levels.concat());
    im.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: filter,
        ..default()
    });
    im
}

/// The setts' material for a preset (`quality::Preset::setts`: the pattern's size and
/// filter), as the ground's own but for the pattern.
pub(crate) fn material(preset: Preset, images: &mut Assets<Image>) -> StandardMaterial {
    let (size, filter) = preset.setts();
    StandardMaterial {
        base_color: Color::linear_rgb(LIFT, LIFT, LIFT),
        base_color_texture: Some(images.add(pattern(size, filter))),
        perceptual_roughness: 0.9,
        ..default()
    }
}

/// The setts' one material, for a scene file's chunks and a brick's: made for the preset in
/// force and made again when the pattern that asks for changes (replaced in place, so the
/// chunks drawn keep their material). Making the 1024 pattern takes about half a second: the
/// views ask for it when a scene is loaded or the quality changes, not when the first stone
/// street comes into view.
#[derive(Resource, Default)]
pub(crate) struct Look {
    /// The pattern's size and filter it was made with, and the material.
    made: Option<((usize, u16), Handle<StandardMaterial>)>,
}

impl Look {
    pub(crate) fn handle(&mut self, preset: Preset, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> Handle<StandardMaterial> {
        let want = preset.setts();
        match &mut self.made {
            Some((p, h)) if *p == want => h.clone(),
            Some((p, h)) => {
                let new = material(preset, images);
                if let Some(mut m) = materials.get_mut(&*h) {
                    if let Some(old) = m.base_color_texture.take() {
                        images.remove(&old);
                    }
                    *m = new;
                }
                *p = want;
                h.clone()
            }
            None => {
                let h = materials.add(material(preset, images));
                self.made = Some((want, h.clone()));
                h
            }
        }
    }
}

/// The pattern's coordinates of a triangle whose corners lie at `place` on the paving,
/// (across, along) [m] (`SceneTerrain::sett_place`): places over `setts::TILE`, less the
/// whole tiles of the first corner taken off in f64, so a place far along a road or far
/// from the origin keeps its millimetres in f32.
pub(crate) fn coords(place: [[f64; 2]; 3]) -> [[f32; 2]; 3] {
    let tile = setts::TILE;
    let whole = [(place[0][0] / tile[0]).floor(), (place[0][1] / tile[1]).floor()];
    place.map(|at| [(at[0] / tile[0] - whole[0]) as f32, (at[1] / tile[1] - whole[1]) as f32])
}

/// Places the triangles of a setts' mesh (`MeshBuilder::setts`) that have no coordinates
/// yet on their paving. The paving is the one the terrain has under the triangle's middle
/// (`SceneTerrain::sett_lay`: a street's, by its centre line and stations, or a square's,
/// by the scene's metres), so the stones drawn are the stones felt; where the terrain has
/// no stone there (an island or a verge drawn paved, a filled hole) it is the nearest
/// stone street's, or by the scene's metres with none in reach or no terrain given. The
/// three corners are placed on that one paving, a street's near the middle's station
/// (`SceneTerrain::sett_place_on`), so the pattern does not tear inside a triangle.
pub(crate) fn place(t: Option<&SceneTerrain>, m: &mut MeshBuilder) {
    use crate::meshes::{wx, wz};
    for k in m.uv.len() / 3..m.pos.len() / 3 {
        let tri: [[f32; 3]; 3] = std::array::from_fn(|c| m.pos[3 * k + c]);
        let mid: [f32; 3] = std::array::from_fn(|i| (tri[0][i] + tri[1][i] + tri[2][i]) / 3.0);
        let (x, z) = (wx(mid[0]), wz(mid[2]));
        let on = t.and_then(|t| match t.sett_lay(x, z, mid[1] as f64 + 0.3) {
            Some((street, at)) => street.map(|road| (t, road, at[1])),
            None => {
                let off = |h: &m7_scene::terrain::Hit| h.d.abs() - h.lat.asphalt(h.d) + h.beyond;
                t.hits(x, z)
                    .into_iter()
                    .flatten()
                    .filter(|h| h.lat.surf == m7_scene::format::surf::STONE)
                    .min_by(|a, b| off(a).total_cmp(&off(b)))
                    .map(|h| (t, h.road, h.s))
            }
        });
        let at = tri.map(|p| {
            let (x, z) = (wx(p[0]), wz(p[2]));
            match on {
                Some((t, road, near)) => t.sett_place_on(road, x, z, near),
                None => [x, -z],
            }
        });
        m.uv.extend(coords(at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picture's pattern is the paving's description: a texel well inside a stone has
    /// that stone's tone, one in a joint the earth.
    #[test]
    fn pattern_is_the_fans() {
        let size = 1024;
        let top = &levels(size)[0];
        let texel = setts::TILE[0] / size as f64;
        let (mut stones, mut joints, mut k) = (0, 0, 0u64);
        while stones + joints < 1000 {
            k = k.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let (x, y) = ((k >> 20) as usize % size, (k >> 40) as usize % size);
            let at = |ox: f64, oy: f64| ((x as f64 + ox) * texel, (y as f64 + oy) * texel);
            let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(ox, oy)| setts::stone(at(ox, oy).0, at(ox, oy).1));
            let one = corners.iter().all(|c| c.cell == corners[0].cell);
            let flat = corners.iter().all(|c| c.below < 0.25 * setts::JOINT_DEPTH);
            let deep = corners.iter().all(|c| c.below >= setts::JOINT_DEPTH - 1e-9);
            if !(one && flat) && !deep {
                continue;
            }
            let i = (y * size + x) * 4;
            let got = shown([top[i], top[i + 1], top[i + 2]]);
            let want = colour_at(at(0.5, 0.5).0, at(0.5, 0.5).1);
            for c in 0..3 {
                assert!((got[c] - want[c]).abs() < 0.03, "texel {x},{y}: {got:?}, the paving {want:?}");
            }
            assert_eq!(top[i + 3], 255);
            if deep {
                joints += 1;
                assert!((want[0] - EARTH[0]).abs() < 1e-9);
            } else {
                stones += 1;
            }
        }
        assert!(stones > 300 && joints > 20, "{stones} stones, {joints} joints");
    }

    /// Every texel fits the pattern's bytes (`LIFT`), and the smaller copies go down to one
    /// texel of the paving's mean colour, near `PLAIN`.
    #[test]
    fn pattern_fits_and_its_mean_is_plain() {
        let mut most = 0.0f64;
        for i in 0..200_000 {
            let h = held(colour_at(i as f64 * 0.0137, i as f64 * 0.0091));
            most = most.max(h[0]).max(h[1]).max(h[2]);
        }
        assert!(most < 1.0, "a texel of {most}: LIFT is too small");
        let l = levels(256);
        assert_eq!(l.len(), 9);
        assert_eq!(l.iter().map(|v| v.len()).collect::<Vec<_>>(), (0..9).map(|k| 4 * (256usize >> k).pow(2)).collect::<Vec<_>>());
        let mean = shown([l[8][0], l[8][1], l[8][2]]);
        println!("the paving's mean colour {mean:?}, plain {PLAIN:?}");
        for c in 0..3 {
            assert!((mean[c] - PLAIN[c] as f64).abs() < 0.01, "{mean:?}");
        }
    }

    /// Review focus 5: the material follows the quality preset, in place.
    #[test]
    fn setts_material_follows_quality() {
        let (mut materials, mut images) = (Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut look = Look::default();
        let size = |materials: &Assets<StandardMaterial>, images: &Assets<Image>, h: &Handle<StandardMaterial>| {
            let im = images.get(materials.get(h).unwrap().base_color_texture.as_ref().unwrap()).unwrap();
            let filter = match &im.sampler {
                ImageSampler::Descriptor(d) => d.anisotropy_clamp,
                _ => 0,
            };
            (im.texture_descriptor.size.width as usize, filter)
        };
        let low = look.handle(Preset::Low, &mut materials, &mut images);
        assert_eq!(size(&materials, &images, &low), Preset::Low.setts());
        assert_eq!(look.handle(Preset::Low, &mut materials, &mut images), low);
        assert_eq!(images.len(), 1);
        let at = std::time::Instant::now();
        let high = look.handle(Preset::High, &mut materials, &mut images);
        println!("the 1024 pattern made in {:.0} ms", at.elapsed().as_secs_f64() * 1e3);
        assert_eq!(look.handle(Preset::Medium, &mut materials, &mut images), high);
        assert_eq!(images.len(), 1, "medium and high share the pattern");
        assert_eq!(high, low, "the chunks drawn keep their material");
        assert_eq!(size(&materials, &images, &high), Preset::High.setts());
        assert_eq!(images.len(), 1, "the old pattern is let go");
        assert_ne!(Preset::Low.setts(), Preset::High.setts());
    }

    /// Review focus 3: a place far along a road or far from the origin keeps its
    /// millimetres in the pattern's coordinates.
    #[test]
    fn far_places_keep_their_millimetres() {
        let near = [[0.3, 2.0], [1.3, 2.0], [0.3, 3.0]];
        let u = coords(near);
        for far in [[200_000.0, 0.0], [0.0, 28_000.0], [-88_000.0, -40_000.0], [4.8 * 12_345.0, -4.8 * 54_321.0]] {
            // (moved by whole tiles: the same stones)
            let shift = [(far[0] / setts::TILE[0]).round() * setts::TILE[0], (far[1] / setts::TILE[1]).round() * setts::TILE[1]];
            let v = coords(near.map(|p| [p[0] + shift[0], p[1] + shift[1]]));
            for k in 0..3 {
                for i in 0..2 {
                    let d = ((u[k][i] - v[k][i]) as f64 * setts::TILE[i]).abs();
                    assert!(d < 0.0005, "{d} m at {far:?}");
                    assert!(v[k][i] > -0.001 && v[k][i] < 2.0);
                }
            }
        }
    }

    /// A triangle in the setts' colour goes to the setts' own mesh, wound as any other, in
    /// the plain stone colour, and is placed by the scene's metres without a terrain.
    #[test]
    fn laid_triangles_go_to_the_setts_mesh() {
        let (a, b, c) = (Vec3::new(1.0, 0.0, 2.0), Vec3::new(2.0, 0.0, 2.0), Vec3::new(1.0, 0.0, 3.0));
        let mut bld = MeshBuilder::new();
        bld.colour = LAID;
        bld.tri(a, b, c, Some(Vec3::new(1.3, -1.0, 2.3)));
        bld.colour = [0.2, 0.2, 0.2, 1.0];
        bld.tri(a, b, c, None);
        assert_eq!(bld.pos.len(), 3);
        let mut s = *bld.setts.unwrap();
        assert!(s.nor[0][1] > 0.99);
        assert_eq!(s.col, vec![PLAIN; 3]);
        assert!(s.uv.is_empty());
        place(None, &mut s);
        assert_eq!(s.uv.len(), 3);
        // (the same stones as at the scene's metres: apart by whole tiles)
        for k in 0..3 {
            let (p, want) = (s.pos[k], [s.pos[k][0] as f64, -s.pos[k][2] as f64]);
            for i in 0..2 {
                let d = (s.uv[k][i] as f64 * setts::TILE[i] - want[i]).rem_euclid(setts::TILE[i]);
                assert!(d < 1e-4 || d > setts::TILE[i] - 1e-4, "{:?} {p:?}", s.uv[k]);
            }
        }
    }
}

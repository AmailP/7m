//! Every picture the game saves goes through here ([`save`]): the screenshot key's, the notes',
//! the course map's, `--screenshot`'s and `--shots`'. Each has the latitude and longitude of its
//! place written in it, as a map takes them (`38.00031, 14.27817`), and the compass heading after
//! them ([`Place`]).
//!
//! A picture is asked for as an entity ([`Asked`]). At the end of that frame [`take`] finds its
//! place, and a stretch along the bottom edge where the frame shows no dial, card or line of text
//! ([`Drawn`]), and has the frame captured; the words are put into the captured picture before it
//! is written. So the window never shows them, and a frame of which no picture is asked costs
//! nothing.

use crate::camera::{CamMode, CamState, MainCamera, OffscreenTarget, ViewImage};
use crate::views::ViewId;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{save_to_disk, Screenshot, ScreenshotCaptured};
use bevy::ui::{ComputedNode, ComputedUiTargetCamera, UiGlobalTransform};
use std::path::PathBuf;

/// Has this frame saved as `path`; `done` is called once the file is written, or could not be.
pub fn save(commands: &mut Commands, path: impl Into<PathBuf>, done: impl FnMut() + Send + Sync + 'static) {
    commands.spawn(Asked { path: path.into(), done: Some(Box::new(done)) });
}

/// A picture asked for in this frame.
#[derive(Component)]
pub struct Asked {
    path: PathBuf,
    done: Option<Box<dyn FnMut() + Send + Sync>>,
}

// ---------------------------------------------------------------------------------------
// The place

/// Where a picture was taken: latitude and longitude [deg], and the compass heading [deg].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: [f64; 2],
    pub heading: f64,
}

impl Place {
    /// What is written in the picture: five decimals, a metre.
    fn words(&self) -> String {
        let [lat, lng] = self.at;
        format!("{lat:.5}, {lng:.5}  {}", compass(self.heading))
    }
}

/// A heading as a compass shows it: `0°` to `359°`.
pub fn compass(deg: f64) -> String {
    format!("{}°", deg.round().rem_euclid(360.0))
}

/// Latitude and longitude for the `.txt` and the clipboard, ready for a map: six decimals (a
/// tenth of a metre), as the globe copies them.
pub fn lat_lng([lat, lng]: [f64; 2]) -> String {
    format!("{lat:.6}, {lng:.6}")
}

/// Where the lot stands: by this run's sets, without one that says it by the game's own file.
fn lot_or_own(of_sets: Option<[f64; 2]>) -> Option<[f64; 2]> {
    of_sets.or_else(crate::about::own_lot)
}

/// Where the point (x, z) of the scene's metres is on the earth: latitude, longitude [deg]. The lot
/// built in is where this run's set of bricks has it, and with no such set where the game's own
/// file puts it (`about::own_lot`).
pub fn on_earth(sim: &crate::sim::Sim, p: [f64; 2]) -> Option<[f64; 2]> {
    crate::globe::on_earth(sim, p, || lot_or_own(crate::about::lot())).map(m7_scene::s2cell::latlon_of_xyz)
}

/// The compass heading of the yaw `yaw` [rad] at (x, z).
pub fn heading(sim: &crate::sim::Sim, p: [f64; 2], yaw: f64) -> Option<f64> {
    on_earth(sim, p)?;
    let to = |x: f64, z: f64| on_earth(sim, [x, z]).unwrap_or_default();
    Some(crate::challenge_file::yaw_bearing(&to, p[0], p[1], yaw))
}

/// The yaw a camera looks along [rad]; straight down, the way its top is.
fn look_yaw(forward: [f64; 3], up: [f64; 3]) -> f64 {
    let d = if forward[1].abs() > 0.99 { up } else { forward };
    (-d[2]).atan2(d[0])
}

/// What says where a picture is taken.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Where<'w, 's> {
    sim: Option<Res<'w, crate::SimRes>>,
    rewind: Option<Res<'w, crate::replay::Rewind>>,
    globe: Option<Res<'w, crate::globe::Globe>>,
    map: Option<Res<'w, crate::course_map::CourseMap>>,
    alone: Option<Res<'w, crate::vehicles::ShowSpec>>,
    cams: Query<'w, 's, (&'static ViewId, &'static Transform, &'static CamState), With<MainCamera>>,
}

impl Where<'_, '_> {
    /// The place of a picture taken now: the car's while the camera goes with it, the camera's own
    /// when it stands free, the middle of the picture on the course map and on the globe. None: a
    /// vehicle shown by itself (`--show-vehicle`).
    fn place(&self) -> Option<Place> {
        if self.alone.is_some() {
            return None;
        }
        // (North is up on the globe.)
        if let Some(g) = self.globe.as_ref().filter(|g| g.open) {
            return Some(Place { at: [g.view.lat, g.view.lon], heading: 0.0 });
        }
        let sim = &self.sim.as_ref()?.0;
        let place = |p: [f64; 2], yaw: f64| Some(Place { at: on_earth(sim, p)?, heading: heading(sim, p, yaw)? });
        if let Some(m) = self.map.as_ref().filter(|m| m.open) {
            let (p, rot) = m.middle(sim);
            let (f, u) = (rot * bevy::math::DVec3::NEG_Z, rot * bevy::math::DVec3::Y);
            return place(p, look_yaw(f.to_array(), u.to_array()));
        }
        // (The first view, as the notes.)
        let cam = self.cams.iter().find(|c| *c.0 == ViewId::FIRST);
        if let Some((_, tf, _)) = cam.filter(|(_, _, c)| stands_free(c)) {
            let eye = crate::origin::to_world(tf.translation);
            let (f, u) = (tf.forward().as_dvec3(), tf.up().as_dvec3());
            return place([eye[0], eye[2]], look_yaw(f.to_array(), u.to_array()));
        }
        let (p, yaw) = car(sim, self.rewind.as_deref());
        place([p[0], p[2]], yaw)
    }
}

/// Whether a camera is somewhere of its own, and not carried along by the car.
fn stands_free(c: &CamState) -> bool {
    c.fixed.is_some() || (c.mode == CamMode::Orbit && c.car_eye.is_none())
}

/// The car as shown, the replayed one while replaying: its place (world) and yaw [rad].
pub fn car(sim: &crate::sim::Sim, rewind: Option<&crate::replay::Rewind>) -> ([f64; 3], f64) {
    let (pos, rot) = match rewind.and_then(|r| r.shown()) {
        Some(v) => (v.world, v.chassis.q),
        None => {
            let p = sim.cars[0].car.chassis_pose();
            let (q, t) = (p.rotation, p.translation.vector);
            ([t.x, t.y, t.z], Quat::from_xyzw(q.i as f32, q.j as f32, q.k as f32, q.w as f32))
        }
    };
    let f = rot * Vec3::X;
    (pos, (-f.z as f64).atan2(f.x as f64))
}

// ---------------------------------------------------------------------------------------
// What the frame shows over the view

/// The shapes drawn over the 3D view in a frame, in the picture's pixels.
#[derive(Clone, Default)]
pub struct Drawn {
    boxes: Vec<Rect>,
    triangles: Vec<[Vec2; 3]>,
}

type Nodes<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        &'static ComputedUiTargetCamera,
        Option<&'static BackgroundColor>,
        Option<&'static BorderColor>,
        Has<ImageNode>,
        Has<Text>,
    ),
    Without<ViewImage>,
>;

type Panels<'w, 's> =
    Query<'w, 's, (&'static Camera, &'static bevy_egui::EguiRenderOutput, &'static bevy_egui::EguiOutput)>;

/// The HUD's nodes and egui's triangles, of the cameras that draw.
fn drawn(nodes: &Nodes, panels: &Panels, cameras: &Query<&Camera>) -> Drawn {
    let mut out = Drawn::default();
    for (node, at, seen, camera, back, border, image, text) in nodes {
        let paints = image
            || text
            || back.is_some_and(|c| c.0.alpha() > 0.0)
            || border.is_some_and(|b| [b.top, b.right, b.bottom, b.left].iter().any(|c| c.alpha() > 0.0));
        let Some(camera) = camera.get().and_then(|c| cameras.get(c).ok()).filter(|c| c.is_active) else {
            continue;
        };
        if seen.get() && paints && !node.is_empty() {
            let corner = camera.physical_viewport_rect().map_or(Vec2::ZERO, |r| r.min.as_vec2());
            let half = 0.5 * node.size;
            let c = [half, -half, Vec2::new(half.x, -half.y), Vec2::new(-half.x, half.y)];
            let c = c.map(|p| corner + at.transform_point2(p));
            let (low, high) = c.iter().fold((c[0], c[0]), |(l, h), p| (l.min(*p), h.max(*p)));
            out.boxes.push(Rect { min: low, max: high });
        }
    }
    for (camera, panel, how) in panels {
        if !camera.is_active {
            continue;
        }
        let k = how.pixels_per_point;
        for job in &panel.paint_jobs {
            let bevy_egui::egui::epaint::Primitive::Mesh(m) = &job.primitive else { continue };
            let clip = job.clip_rect;
            for t in m.indices.as_chunks::<3>().0 {
                let v = t.map(|i| m.vertices[i as usize]);
                if v.iter().all(|v| v.color.a() == 0) || !clip.intersects(bounds(&v)) {
                    continue;
                }
                out.triangles.push(v.map(|v| k * Vec2::new(v.pos.x, v.pos.y).clamp(vec(clip.min), vec(clip.max))));
            }
        }
    }
    out
}

fn vec(p: bevy_egui::egui::Pos2) -> Vec2 {
    Vec2::new(p.x, p.y)
}

fn bounds(v: &[bevy_egui::egui::epaint::Vertex; 3]) -> bevy_egui::egui::Rect {
    bevy_egui::egui::Rect::from_points(&v.map(|v| v.pos))
}

/// The picture in cells of `CELL` pixels: which have something drawn on them.
struct Cells {
    wide: usize,
    high: usize,
    used: Vec<bool>,
}

const CELL: usize = 2;

impl Cells {
    fn of(d: &Drawn, [w, h]: [usize; 2]) -> Cells {
        let (wide, high) = (w.div_ceil(CELL), h.div_ceil(CELL));
        let mut c = Cells { wide, high, used: vec![false; wide * high] };
        for b in &d.boxes {
            c.mark(*b, [w, h], |_| true);
        }
        for t in &d.triangles {
            let low = t[0].min(t[1]).min(t[2]);
            let high = t[0].max(t[1]).max(t[2]);
            // (A cell is on it when no side of the triangle has the cell wholly beyond it.)
            let turn = (t[1] - t[0]).perp_dot(t[2] - t[0]).signum();
            let sides: [(Vec2, Vec2); 3] = std::array::from_fn(|i| (t[i], turn * (t[(i + 1) % 3] - t[i]).perp()));
            let reach = 0.5 * CELL as f32;
            c.mark(Rect { min: low, max: high }, [w, h], |p| {
                sides.iter().all(|(a, n)| n.dot(p - *a) >= -reach * (n.x.abs() + n.y.abs()))
            });
        }
        c
    }

    /// Marks the cells of `b` that are `on` the shape. A shade over the whole picture, as under a
    /// card, is not in the way.
    fn mark(&mut self, b: Rect, [w, h]: [usize; 2], on: impl Fn(Vec2) -> bool) {
        if b.width() > 0.9 * w as f32 && b.height() > 0.9 * h as f32 {
            return;
        }
        let cell = |v: f32, n: usize| ((v / CELL as f32).max(0.0) as usize).min(n);
        for y in cell(b.min.y, self.high)..cell(b.max.y + CELL as f32, self.high) {
            for x in cell(b.min.x, self.wide)..cell(b.max.x + CELL as f32, self.wide) {
                let middle = (Vec2::new(x as f32, y as f32) + 0.5) * CELL as f32;
                self.used[y * self.wide + x] |= on(middle);
            }
        }
    }

    /// The last stretch of cells `from..to` of at least `need`, free over the rows `y0..y1`.
    fn free(&self, y0: usize, y1: usize, need: usize) -> Option<(usize, usize)> {
        let free = |x: usize| (y0..y1.min(self.high)).all(|y| !self.used[y * self.wide + x]);
        let mut to = self.wide;
        for x in (0..self.wide).rev() {
            if !free(x) {
                if to - (x + 1) >= need {
                    return Some((x + 1, to));
                }
                to = x;
            }
        }
        (to >= need).then_some((0, to))
    }
}

/// Where the words go on a picture `size`, `wide` dots wide with their plate: the plate's corner and
/// the pixels to a dot. At the bottom edge where there is room for them, at most one size smaller;
/// else over what stands there, near the edge if they can be, and as high as they must.
fn spot(d: &Drawn, size: [usize; 2], wide: usize) -> Option<([usize; 2], usize)> {
    let [w, h] = size;
    let fits = |s: usize| wide * s + 2 * MARGIN * s <= w && (TALL + 2 * MARGIN) * s <= h;
    // (14 pixels to a figure on 900 lines, and no fewer on a smaller picture that has the room.)
    let most = (1..=((h + 225) / 450).max(2)).rev().find(|s| fits(*s))?;
    let cells = Cells::of(d, size);
    let at = |s: usize, up: usize| {
        let y = h.checked_sub((TALL + MARGIN) * s + up)?;
        let need = ((wide + 2 * MARGIN) * s).div_ceil(CELL);
        let (from, to) = cells.free(y / CELL, (y + TALL * s).div_ceil(CELL), need)?;
        let x = if to == cells.wide {
            w - (wide + MARGIN) * s
        } else {
            (from + to) * CELL / 2 - wide * s / 2
        };
        Some(([x, y], s))
    };
    let less = if most > 2 { most - 1 } else { most };
    let low = [most, less].into_iter().find_map(|s| at(s, 0));
    let within = |high: usize| (1..=most).rev().find_map(|s| (0..high).step_by(CELL).find_map(|up| at(s, up)));
    let above = || within(h * 9 / 20).or_else(|| within(h));
    low.or_else(above).or(Some(([w - (wide + MARGIN) * most, h - (TALL + MARGIN) * most], most)))
}

// ---------------------------------------------------------------------------------------
// The words in the picture

/// Dots between the plate's edge and the words, and between the plate and the picture's edge.
const PAD: usize = 2;
const MARGIN: usize = 2;
/// The plate's height in dots: a figure's seven, and its edges.
const TALL: usize = 7 + 2 * PAD;
/// What the plate leaves of the picture under it.
const SHADE: f32 = 0.35;

/// The rows of a character from the top, and its width [dots]; the row's last dot is the lowest
/// bit. Our own drawing.
fn glyph(c: char) -> ([u8; 8], usize) {
    match c {
        '0' => ([0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110, 0], 5),
        '1' => ([0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110, 0], 5),
        '2' => ([0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111, 0], 5),
        '3' => ([0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110, 0], 5),
        '4' => ([0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010, 0], 5),
        '5' => ([0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110, 0], 5),
        '6' => ([0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110, 0], 5),
        '7' => ([0b11111, 0b00001, 0b00010, 0b00100, 0b00100, 0b01000, 0b01000, 0], 5),
        '8' => ([0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110, 0], 5),
        '9' => ([0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100, 0], 5),
        '-' => ([0, 0, 0, 0b111, 0, 0, 0, 0], 3),
        '.' => ([0, 0, 0, 0, 0, 0, 0b1, 0], 1),
        ',' => ([0, 0, 0, 0, 0, 0b01, 0b01, 0b10], 2),
        '°' => ([0b111, 0b101, 0b111, 0, 0, 0, 0, 0], 3),
        _ => ([0; 8], 3),
    }
}

/// The width of `words` with their plate [dots].
fn width(words: &str) -> usize {
    words.chars().map(|c| glyph(c).1 + 1).sum::<usize>() - 1 + 2 * PAD
}

/// Writes `words` into the picture, white on a dark plate, clear of what is `drawn` there. Why not,
/// if it cannot.
fn write(image: &mut Image, words: &str, drawn: &Drawn) -> Result<(), String> {
    let size = [image.width() as usize, image.height() as usize];
    let wide = width(words);
    let ([x0, y0], s) = spot(drawn, size, wide).ok_or("the picture is too small")?;
    let mut lit = vec![false; wide * TALL];
    let mut x = PAD;
    for c in words.chars() {
        let (rows, w) = glyph(c);
        for (y, row) in rows.iter().enumerate() {
            for i in 0..w {
                lit[(PAD + y) * wide + x + i] = row >> (w - 1 - i) & 1 == 1;
            }
        }
        x += w + 1;
    }
    for y in 0..TALL * s {
        for x in 0..wide * s {
            let on = lit[y / s * wide + x / s];
            dot(image, [(x0 + x) as u32, (y0 + y) as u32], on)?;
        }
    }
    Ok(())
}

/// One pixel: white, or the picture's own shaded.
fn dot(image: &mut Image, [x, y]: [u32; 2], on: bool) -> Result<(), String> {
    use TextureFormat::*;
    let format = image.texture_descriptor.format;
    if matches!(format, Rgba8Unorm | Rgba8UnormSrgb | Bgra8Unorm | Bgra8UnormSrgb) {
        let b = image.pixel_bytes_mut(UVec3::new(x, y, 0)).map_err(|e| e.to_string())?;
        for v in &mut b[..3] {
            *v = if on { 255 } else { (*v as f32 * SHADE) as u8 };
        }
        return Ok(());
    }
    let c = image.get_color_at(x, y).map_err(|e| e.to_string())?.to_srgba();
    let c = if on { Srgba::WHITE } else { Srgba::rgb(c.red * SHADE, c.green * SHADE, c.blue * SHADE) };
    image.set_color_at(x, y, c.into()).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------------------
// The capture

/// Has the frame captured for each picture asked for in it (the only place that does).
pub fn take(
    mut commands: Commands,
    mut asked: Query<(Entity, &mut Asked)>,
    offscreen: Option<Res<OffscreenTarget>>,
    here: Where,
    (nodes, panels, cameras): (Nodes, Panels, Query<&Camera>),
) {
    if asked.is_empty() {
        return;
    }
    let start = bevy::platform::time::Instant::now();
    let words = here.place().map(|p| p.words());
    let drawn = drawn(&nodes, &panels, &cameras);
    let found = start.elapsed();
    for (e, mut asked) in &mut asked {
        // (An offscreen run has its picture in an image, not the window.)
        let shot = match &offscreen {
            Some(o) => o.screenshot(),
            None => Screenshot::primary_window(),
        };
        let mut done = asked.done.take();
        let (path, words, drawn) = (asked.path.clone(), words.clone(), drawn.clone());
        let mut to_disk = save_to_disk(path.clone());
        commands.entity(e).despawn();
        commands.spawn(shot).observe(move |mut shot: On<ScreenshotCaptured>| {
            if let Some(words) = &words {
                let t = bevy::platform::time::Instant::now();
                match write(&mut shot.event_mut().image, words, &drawn) {
                    Ok(()) => info!("{words} in {} ({:.2} ms)", path.display(), (found + t.elapsed()).as_secs_f64() * 1e3),
                    Err(e) => warn!("{}: without its coordinates, {words}: {e}", path.display()),
                }
            }
            to_disk(shot);
            if let Some(done) = &mut done {
                done();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::render::render_resource::{Extent3d, TextureDimension};

    fn picture([width, height]: [u32; 2], format: TextureFormat, pixel: &[u8]) -> Image {
        let size = Extent3d { width, height, depth_or_array_layers: 1 };
        Image::new_fill(size, TextureDimension::D2, pixel, format, RenderAssetUsages::default())
    }

    /// The words of a picture, read back from its pixels at the spot they were put.
    fn read(image: &Image, at: [usize; 2], s: usize, wide: usize) -> String {
        let lit = |x: usize, y: usize| {
            let c = image.get_color_at((at[0] + x * s) as u32, (at[1] + y * s) as u32).unwrap().to_srgba();
            c.red > 0.99 && c.green > 0.99 && c.blue > 0.99
        };
        let column = |x: usize| (0..8).fold(0u8, |b, y| b << 1 | lit(x, PAD + y) as u8);
        let all = "0123456789-.,° ";
        let (mut x, mut out) = (PAD, String::new());
        while x < wide - PAD {
            let found = all.chars().find(|c| {
                let (rows, w) = glyph(*c);
                let its = |i: usize| (0..8).fold(0u8, |b, y| b << 1 | (rows[y] >> (w - 1 - i) & 1));
                x + w <= wide - PAD && (0..w).all(|i| column(x + i) == its(i)) && column(x + w) == 0
            });
            let c = found.unwrap_or_else(|| panic!("no character at {x} after {out:?}"));
            out.push(c);
            x += glyph(c).1 + 1;
        }
        out
    }

    const HERE: Place = Place { at: [38.000_31, 14.278_17], heading: 359.7 };

    #[test]
    fn the_words_are_a_map_s() {
        assert_eq!(HERE.words(), "38.00031, 14.27817  0°");
        let south = Place { at: [-33.9, -151.200_004], heading: 87.4 };
        assert_eq!(south.words(), "-33.90000, -151.20000  87°");
        assert_eq!(lat_lng(HERE.at), "38.000310, 14.278170");
    }

    /// The words are in the picture, whole and white on dark, on every size, format and ground;
    /// a picture too small for them stays as it was.
    #[test]
    fn the_words_can_be_read_back() {
        use TextureFormat::*;
        let words = "-38.01234, 156.27899  57°";
        let sizes = [[640, 360], [375, 812], [1280, 720], [1600, 900], [2360, 1640], [6016, 3384]];
        for (size, want) in sizes.into_iter().zip([2, 2, 2, 2, 4, 8]) {
            for (format, grey) in [(Rgba8Unorm, 250), (Bgra8UnormSrgb, 90), (Rgba8UnormSrgb, 0)] {
                let mut p = picture(size, format, &[grey; 4]);
                write(&mut p, words, &Drawn::default()).unwrap();
                let (at, s) = spot(&Drawn::default(), size.map(|v| v as usize), width(words)).unwrap();
                assert_eq!(s, want, "{size:?}");
                // (every pixel of a format is read as it was written, for the white alone)
                assert_eq!(read(&p, at, s, width(words)), words, "{size:?} {format:?}");
                let plate = p.pixel_bytes(UVec3::new(at[0] as u32, at[1] as u32, 0)).unwrap()[0];
                assert_eq!(plate, (grey as f32 * SHADE) as u8);
                assert_eq!(p.pixel_bytes(UVec3::ZERO).unwrap(), [grey; 4], "nothing else is touched");
            }
        }
        let mut wide = picture([1600, 900], Rgba16Float, &[0; 8]);
        write(&mut wide, words, &Drawn::default()).unwrap();
        let mut tiny = picture([100, 60], Rgba8Unorm, &[9; 4]);
        assert!(write(&mut tiny, words, &Drawn::default()).is_err());
        assert!(tiny.data.unwrap().iter().all(|b| *b == 9));
    }

    fn plate(d: &Drawn, size: [usize; 2]) -> (Rect, usize) {
        let wide = width(&HERE.words());
        let ([x, y], s) = spot(d, size, wide).unwrap();
        let (x, y) = (x as f32, y as f32);
        (Rect::new(x, y, x + (wide * s) as f32, y + (TALL * s) as f32), s)
    }

    /// The HUD's panels at 1600x900 leave room between them, the course map's line of keys over
    /// it, and a shade over the whole picture is not in the way.
    #[test]
    fn nothing_drawn_is_covered() {
        let size = [1600, 900];
        let hud = [
            Rect::new(16.0, 684.0, 470.0, 884.0),
            Rect::new(680.0, 736.0, 920.0, 884.0),
            Rect::new(1194.0, 684.0, 1584.0, 884.0),
        ];
        let clear = |r: Rect, all: &[Rect]| all.iter().all(|b| b.intersect(r).is_empty());
        let (r, s) = plate(&Drawn { boxes: hud.to_vec(), triangles: vec![] }, size);
        assert!(clear(r, &hud) && s == 2 && r.min.x > 920.0 && r.max.y > 890.0, "{r:?}");
        let keys = Rect::new(74.0, 842.0, 1526.0, 890.0);
        let two = |b: Rect| {
            let c = [b.min, Vec2::new(b.max.x, b.min.y), b.max, Vec2::new(b.min.x, b.max.y)];
            [[c[0], c[1], c[2]], [c[0], c[2], c[3]]]
        };
        let (r, s) = plate(&Drawn { boxes: vec![], triangles: two(keys).to_vec() }, size);
        assert!(clear(r, &[keys]) && s == 2 && r.max.y > 830.0, "{r:?}");
        let shade = Rect::new(0.0, 0.0, 1600.0, 900.0);
        let d = Drawn { boxes: vec![shade], triangles: two(shade).to_vec() };
        assert_eq!(plate(&d, size), plate(&Drawn::default(), size));
        // A line from corner to corner takes the cells it goes through, not its whole box.
        let line = [Vec2::ZERO, Vec2::new(1600.0, 900.0), Vec2::new(1598.0, 900.0)];
        let (r, _) = plate(&Drawn { boxes: vec![], triangles: vec![line] }, size);
        assert!(r.max.y > 890.0, "{r:?}");
        // Plots over most of the picture: above them, however high.
        let plots = [Rect::new(0.0, 100.0, 1600.0, 900.0)];
        let (r, s) = plate(&Drawn { boxes: plots.to_vec(), triangles: vec![] }, size);
        assert!(clear(r, &plots) && s == 2, "{r:?}");
        // No room anywhere: at the edge all the same.
        let full = [Rect::new(0.0, 0.0, 800.0, 900.0), Rect::new(800.0, 0.0, 1600.0, 900.0)];
        let (r, _) = plate(&Drawn { boxes: full.to_vec(), triangles: vec![] }, size);
        assert!(r.max.y > 890.0, "{r:?}");
    }

    fn world(sim: crate::sim::Sim, cam: CamState, at: Vec3, to: Vec3) -> World {
        let mut w = World::new();
        w.insert_resource(crate::SimRes(sim));
        w.spawn((ViewId::FIRST, MainCamera, cam, Transform::from_translation(at).looking_at(to, Vec3::Y)));
        w
    }

    fn place(w: &mut World) -> Option<Place> {
        w.run_system_once(|here: Where| here.place()).unwrap()
    }

    /// The car's place while the camera goes with it, the camera's own when it stands free; on the
    /// lot too, whose place with no set of bricks is the game's own file's; none for a vehicle by itself.
    #[test]
    fn the_place_is_the_car_s_or_the_camera_s() {
        // (The lot stands where the first set of the run says: the other tests open sets too, one with the
        // lot in another part of the earth. This one is known from here on, so the first stays the first.)
        crate::about::of(crate::lot_brick::here());
        let own = crate::about::lot().unwrap();
        assert_eq!(lot_or_own(Some(own)), Some(own));
        assert!(lot_or_own(None).is_some_and(|l| Some(l) == crate::about::own_lot()));
        let (at, to) = (Vec3::new(400.0, 9.0, 30.0), Vec3::new(400.0, 5.0, 60.0));
        let cam = |set: fn(&mut CamState)| {
            let mut c = CamState::default();
            set(&mut c);
            c
        };
        let fixed = cam(|c| c.fixed = Some(Default::default()));
        let orbit = cam(|c| c.mode = CamMode::Orbit);
        let eye = cam(|c| (c.mode, c.car_eye) = (CamMode::Orbit, Some((Vec3::ZERO, Vec3::X, 60.0))));
        let sim = || crate::sim::Sim::new();
        let (p, yaw) = car(&sim(), None);
        let of_car = place(&mut world(sim(), CamState::default(), at, to)).unwrap();
        assert_eq!(of_car.at, on_earth(&sim(), [p[0], p[2]]).unwrap());
        // (a degree is 111 km: the car is on the lot)
        assert!((of_car.at[0] - own[0]).abs() < 0.01 && (of_car.at[1] - own[1]).abs() < 0.01, "{of_car:?}");
        assert!((of_car.heading - heading(&sim(), [p[0], p[2]], yaw).unwrap()).abs() < 1e-9);
        assert_eq!(place(&mut world(sim(), eye, at, to)).unwrap(), of_car);
        for free in [fixed, orbit] {
            let mut w = world(sim(), free, at, to);
            let own = place(&mut w).unwrap();
            let o = crate::origin::get();
            assert_eq!(own.at, on_earth(&sim(), [400.0 + o[0], 30.0 + o[1]]).unwrap());
            // South, but for the frame's own turn against the meridian there.
            assert!((own.heading - 180.0).abs() < 5.0, "{own:?}");
            w.insert_resource(crate::vehicles::ShowSpec::any());
            assert_eq!(place(&mut w), None);
        }
    }

    /// Nothing else in the workspace asks the renderer for a picture or writes one.
    #[test]
    fn no_picture_is_saved_past_this() {
        let words = ["save_to_disk", "ScreenshotCaptured", "Screenshot::", "Screenshot(", ".screenshot()", "png::Encoder", "save_with_format"];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let (mut dirs, mut seen, mut found) = (vec![root], 0, Vec::new());
        while let Some(d) = dirs.pop() {
            for f in std::fs::read_dir(d).unwrap().map(|f| f.unwrap().path()) {
                if f.is_dir() {
                    dirs.push(f);
                } else if f.extension().is_some_and(|e| e == "rs") && !f.ends_with("m7-app/src/picture.rs") {
                    seen += 1;
                    let text = std::fs::read_to_string(&f).unwrap();
                    // (The tests of a file make pictures of their own: left out, to the brace that
                    // ends them.)
                    let mut parts = text.split("mod tests {");
                    let first = parts.next().into_iter();
                    let game = first.chain(parts.filter_map(|p| Some(p.split_once("\n}")?.1)));
                    let lines = game.flat_map(str::lines).filter(|l| !l.trim_start().starts_with("//")).filter(|l| words.iter().any(|w| l.contains(w)));
                    found.extend(lines.map(|l| format!("{}: {}", f.display(), l.trim())));
                }
            }
        }
        assert!(seen > 100);
        // (`OffscreenTarget::screenshot`: the capture `take` asks for.)
        found.retain(|l| !l.ends_with("camera.rs: bevy::render::view::screenshot::Screenshot(self.target())"));
        assert!(found.is_empty(), "{found:#?}");
    }
}

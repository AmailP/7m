//! The globe of the world scene (docs/superpowers/specs/2026-12-19-world-globe-design.md):
//! the earth as a sphere, seen from space down to one tile, with the S2 grid of the
//! world's objects over it and the tiles that exist lit, in one colour where they are in
//! the cloud and in another where they are on this machine's disk.
//!
//! It covers the whole view while it is open, and the game holds still under it
//! (`UiFlags::frozen`). A camera of its own draws it into an image of its own, on a
//! render layer nothing else is on, so no scene, sky or light of the game takes part:
//! every colour here is the colour on screen.
//!
//! What is drawn, from below: the sea (a sphere, the only part that writes depth, 3 km
//! under the rest so that the land's flat triangles never dip below it), the land, the
//! water on it and its islands (`m7_scene::globe::Globe`, made once by the pack tool: no
//! triangle is computed here), the map close in ([`map`]), the lit tiles where it is not, the
//! outline of what can be driven to, the coast and the shores, the grid. All but
//! the sea are blended layers drawn in that order whatever their depth; the sea's depth
//! hides the far side of each.
//!
//! It has two looks, dark and light ([`change_look`]).
//!
//! What exists comes from the world itself (`globe_world`: the lists of its scene
//! bricks), read in the background from one of two sources (`world_fetch::Side`):
//! the bricks on this machine, or the online ones with their cache. It starts on the side
//! this run reads its world from; the plate under the legend, clicked, or Space shows the
//! other one ([`switch_side`]). That changes the globe alone: the car moves to the other
//! source's ground when a place there is driven to. The tiles listed, those on this disk, the
//! places' names and where each area starts. Close in, the places are named; a ring marks an area's start.
//!
//! Every challenge on the earth (`challenge_list`) has a ring of its own at its start box,
//! gold with a dark line round it where an area's is white, and its name beside it close
//! in. A click within a challenge's ring chooses its box: Enter lands the car exactly in
//! it, facing the run's way (`globe_jump`). Nothing is accepted on arrival.
//!
//! A click chooses a place (a pin); Enter drives there, in one camera move from the globe
//! down to the back of the car (`shot`, `globe_shot`): the world scene becomes the
//! scene and the car goes onto the nearest road (`globe_jump`). A tile that is not on this
//! disk is fetched first, when the source is a download.
//!
//! Its key (Cmd-G or Ctrl-G) and the touch menu open it, over the car, which has a mark of
//! its own ([`car_place`]); `--globe` opens it at the start, over the place it names. Not
//! during a timed run, as G ([`Ask::open`]). Nothing of it is made, and nothing read, before
//! it is first opened. The copy key (Cmd-C or Ctrl-C) copies the latitude and longitude of
//! the place chosen, or with none chosen the car's ([`copy_place`]). The browser's build
//! opens it from the touch menu, and finds no bricks to show.

use crate::camera::HudCamera;
use crate::controls::driver::read_keyboard;
use crate::controls::keymap::fixed_first;
use crate::controls::players::players;
use crate::controls::{bindings, Function};
use crate::globe_shot::{DIVE_RATE, DIVE_TO, SLIDE_RATE};
use crate::globe_world::{Area, Listing, Place, Reader};
use crate::views::{hud_camera, HudCams, ViewId};
use crate::world_fetch::Side;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::RenderTarget;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use m7_scene::globe as g;
use m7_scene::s2cell::{self, Cell};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

mod map;
pub use map::coming;

/// The earth's land and water (`cargo run -p m7-scene --example globe_pack`).
const EARTH: &[u8] = include_bytes!("../../m7-scene/globe/earth.m7globe");

/// The sphere's radius [km]: the earth's mean radius (IUGG: 6371.0088 km). One unit of
/// the globe's space is a kilometre.
const R: f64 = 6371.0;
/// The sea's sphere lies this far under the rest [km]: more than the land's flat
/// triangles dip (0.97 km for `globe::MAX_EDGE`) and its own facets only go lower.
const SEA_UNDER: f64 = 3.0;
/// The render layer of everything on the globe, and of nothing else: the globe's camera is
/// on it alone, so whatever is loaded and wherever the car is, the world is not in its
/// picture (0 to 10 are the world's and the views': `views::eye_layer`,
/// `views::SHADOW_LAYER`).
pub const LAYER: usize = 7 + crate::views::MAX;
/// The camera's vertical field of view.
const FOV: f32 = 40.0 * std::f32::consts::PI / 180.0;
/// The camera's height above the ground [km]: from a tile filling the view (a tile is
/// about a kilometre) to the whole earth with room round it.
const HEIGHT: [f64; 2] = [1.5, 25_000.0];
/// The levels of the world's objects that the grid shows: directory, far, mid, tile.
const LEVELS: [u8; 4] = [5, 9, 11, 13];
/// A level's lines appear when its cells are this many points wide on screen and are
/// at full strength at twice that.
const LINE_FROM: f64 = 14.0;
/// Lit cells are shown at the finest level whose cells are at least this wide [points].
const CELL_FROM: f64 = 6.0;

// Colours (sRGB). A choice, shown to the owner.
const SPACE: [f32; 3] = [0.055, 0.065, 0.09];
const SEA: [f32; 3] = [0.69, 0.84, 0.94];
const LAND: [f32; 3] = [0.945, 0.935, 0.90];
const COAST: [f32; 4] = [0.36, 0.50, 0.62, 0.85];
const SHORE: [f32; 4] = [0.36, 0.50, 0.62, 0.55];
const GRID: [f32; 3] = [0.16, 0.20, 0.28];
/// A tile in the cloud, and one on this machine's disk: see-through, so the land, the
/// water and the grid under a lit tile still show.
const CLOUD: [f32; 4] = [1.0, 0.50, 0.05, 0.60];
const DISK: [f32; 4] = [0.0, 0.62, 0.35, 0.65];

/// Where the globe's camera is: over a latitude and longitude [deg], at a height [km].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub lat: f64,
    pub lon: f64,
    pub height: f64,
}

impl View {
    /// The whole earth, Europe in the middle.
    pub const START: View = View {
        lat: 30.0,
        lon: 10.0,
        height: 20_000.0,
    };

    /// `LAT,LON,KM` (`--globe`).
    pub fn parse(s: &str) -> Result<View, String> {
        let v: Vec<f64> = s
            .split(',')
            .map(|x| x.trim().parse::<f64>())
            .collect::<Result<_, _>>()
            .map_err(|_| format!("'{s}' is not LAT,LON,KM"))?;
        match v[..] {
            [lat, lon, height]
                if (-90.0..=90.0).contains(&lat)
                    && (-180.0..=180.0).contains(&lon)
                    && (HEIGHT[0]..=HEIGHT[1]).contains(&height) =>
            {
                Ok(View { lat, lon, height })
            }
            [_, _, _] => Err(format!(
                "'{s}': latitude -90 to 90, longitude -180 to 180, height {} to {} km",
                HEIGHT[0], HEIGHT[1]
            )),
            _ => Err(format!("'{s}' is not LAT,LON,KM")),
        }
    }

    /// `--globe`'s value: `LAT,LON,KM`, or `LAT,LON,KM,jump` (the place under the camera
    /// chosen and driven to at once, as a click and Enter would).
    pub fn parse_option(s: &str) -> Result<(View, bool), String> {
        match s.strip_suffix(",jump") {
            Some(v) => Ok((View::parse(v)?, true)),
            None => Ok((View::parse(s)?, false)),
        }
    }

    fn clamped(self) -> View {
        View {
            lat: self.lat.clamp(-89.5, 89.5),
            lon: (self.lon + 180.0).rem_euclid(360.0) - 180.0,
            height: self.height.clamp(HEIGHT[0], HEIGHT[1]),
        }
    }

    /// The direction of the place under the camera (S2's axes).
    fn middle(self) -> [f64; 3] {
        s2cell::xyz_of_latlon(self.lat, self.lon)
    }

    /// The camera's frame in the globe's space [km]: its position, and unit vectors to
    /// its right, up and forwards (north is up).
    fn frame(self) -> [[f64; 3]; 4] {
        let m = to_space(self.middle(), 1.0);
        let back = m;
        let up0 = [0.0, 1.0, 0.0];
        let right = unit(cross(up0, back));
        let up = cross(back, right);
        [
            m.map(|x| x * (R + self.height)),
            right,
            up,
            back.map(|x| -x),
        ]
    }

    /// Kilometres of ground a point of the screen covers under the camera, for a view
    /// `h` points high.
    fn km_per_point(self, h: f64) -> f64 {
        2.0 * self.height * (FOV as f64 / 2.0).tan() / h
    }

    /// The ray through a place of the view (`x`, `y` in points from its top left corner,
    /// the view `w` by `h`) meets the sphere here (S2's axes), if it does.
    fn pick(self, x: f64, y: f64, w: f64, h: f64) -> Option<[f64; 3]> {
        let [eye, right, up, fwd] = self.frame();
        let t = (FOV as f64 / 2.0).tan();
        let (nx, ny) = ((2.0 * x / w - 1.0) * t * w / h, (1.0 - 2.0 * y / h) * t);
        let dir = [0, 1, 2].map(|i| fwd[i] + nx * right[i] + ny * up[i]);
        g::ray_hit(from_space(eye.map(|v| v / R)), from_space(dir))
    }

    /// The latitude and longitude under the pixel `px` of a picture `size` of this view.
    pub fn at(self, px: [f64; 2], size: [u32; 2]) -> Option<[f64; 2]> {
        self.pick(px[0], px[1], size[0] as f64, size[1] as f64).map(m7_scene::s2cell::latlon_of_xyz)
    }

    /// Where a place (a direction, S2's axes) is in the view, in points from its top left
    /// corner; None on the far side of the earth. The inverse of [`View::pick`]. It may be
    /// outside the view.
    fn project(self, p: [f64; 3], w: f64, h: f64) -> Option<(f64, f64)> {
        let p = unit(p);
        // (in front of the horizon as the camera sees it)
        if dot(p, self.middle()) <= R / (R + self.height) {
            return None;
        }
        let [eye, right, up, fwd] = self.frame();
        let q = to_space(p, R);
        let v = [q[0] - eye[0], q[1] - eye[1], q[2] - eye[2]];
        let depth = dot(v, fwd);
        if depth <= 0.0 {
            return None;
        }
        let t = (FOV as f64 / 2.0).tan();
        let (nx, ny) = (dot(v, right) / depth / (t * w / h), dot(v, up) / depth / t);
        Some(((nx + 1.0) / 2.0 * w, (1.0 - ny) / 2.0 * h))
    }

    /// The view from `height`, the ground at a place of the view (`x`, `y` in points, as
    /// [`View::pick`]) still at that place. Where that place is no ground, now or from there,
    /// or no view with north up has it there (at a pole, or past it: the camera would have to
    /// go over the pole): the same place under the camera.
    fn zoomed(self, height: f64, x: f64, y: f64, w: f64, h: f64) -> View {
        let straight = View { height, ..self }.clamped();
        let (Some(p), Some(q)) = (self.pick(x, y, w, h), straight.pick(x, y, w, h)) else {
            return straight;
        };
        // How far the ground at that place is to the camera's right, up and towards it, of
        // one: the same for every place under a camera at that height.
        let (q, [_, right, up, fwd]) = (to_space(unit(q), 1.0), straight.frame());
        let (a, b, d) = (dot(q, right), dot(q, up), -dot(q, fwd));
        // The camera over which latitude and longitude has `p` there: east of it by the
        // angle whose sine is `a` over the cosine of `p`'s latitude (this side of the pole,
        // or past it, whichever `p` is now), then north of it by what is left.
        let [lat, lon] = s2cell::latlon_of_xyz(p);
        let (sin, cos) = lat.to_radians().sin_cos();
        let near = (cos * cos - a * a).max(0.0).sqrt();
        let past = (lon - self.lon).to_radians().cos() < 0.0;
        let along = if past { -near } else { near };
        let found = View {
            lat: (d * sin - b * along).atan2(b * sin + d * along).to_degrees(),
            lon: lon - a.atan2(along).to_degrees(),
            height,
        };
        let v = found.clamped();
        let there = v.project(p, w, h).is_some_and(|(px, py)| (px - x).hypot(py - y) < 0.5);
        if there { v } else { straight }
    }

    /// The part of the sphere in view, as a cap round the place under the camera [rad]:
    /// out to the view's corners, or to the horizon where a corner looks past the earth.
    fn cap(self, w: f64, h: f64) -> f64 {
        let horizon = (R / (R + self.height)).acos();
        match self.pick(0.0, 0.0, w, h) {
            Some(p) => g::angle(p, self.middle()).min(horizon),
            None => horizon,
        }
    }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    a.map(|x| x / l)
}

/// A direction of S2 (z to the north pole) in the globe's space (y up), `r` long: the
/// axes in turn, so nothing is mirrored.
fn to_space(p: [f64; 3], r: f64) -> [f64; 3] {
    [p[1] * r, p[2] * r, p[0] * r]
}

fn from_space(p: [f64; 3]) -> [f64; 3] {
    [p[2], p[0], p[1]]
}

fn vertex(p: [f64; 3], r: f64) -> [f32; 3] {
    to_space(p, r).map(|x| x as f32)
}

/// How wide a cell of a level is [km], near enough for choosing what to show (a quarter
/// of the earth's girth over the cells along a face; the Busa's tiles are 1,067 by 918 m).
fn cell_km(level: u8) -> f64 {
    10_000.0 / (1u64 << level) as f64
}

/// The tiles that exist: in the cloud, and on this machine's disk (cells of level 13).
#[derive(Resource, Default, Clone)]
pub struct GlobeTiles {
    pub cloud: BTreeSet<Cell>,
    pub disk: BTreeSet<Cell>,
    /// Whether a tile that is not on this disk can be fetched (the source is a download).
    pub fetches: bool,
}

/// The tile level (the world scene's felt tiles).
pub const TILE: u8 = 13;

/// The places and areas the globe knows (from the world's bricks).
#[derive(Resource, Default, Clone)]
pub struct GlobeWorld {
    pub places: Vec<Place>,
    pub areas: Vec<Area>,
    /// The challenges whose course these bricks build (`course_run::built_in`): only their
    /// rings are shown, so none leads to a box with no run.
    pub runs: Vec<crate::challenges::Place>,
    /// The regions they are judged by, and the reading of the race files they were (`challenge_list::file_generation`).
    regions: Vec<crate::world_store::AreaFrame>,
    races_of: u64,
}

impl GlobeWorld {
    /// The races are others by now (one made in the game, `--watch-challenges`): those built here.
    fn see_races(&mut self) {
        (self.runs, self.races_of) = (crate::course_run::built_in(&self.regions), crate::challenge_list::file_generation());
    }

    fn builds(&self, e: &crate::challenge_list::Entry) -> bool {
        crate::challenge_list::place_of(e).is_some_and(|p| self.runs.contains(&p))
    }
}

/// What exists, read through `reader` (`globe_world::list`): the tiles of the bricks
/// listed are in the cloud's colour, those on this disk in the disk's. Where the bricks
/// cannot be read, nothing is known and nothing is lit.
/// Also returned: the listing, and what was found in words.
pub fn load_world(reader: &dyn Reader) -> (GlobeTiles, GlobeWorld, Listing, String) {
    let mut l = crate::globe_world::list(reader);
    let unread = match l.unread.len() {
        0 => String::new(),
        n => format!("; {n} not read (what is under them is not known), the first: {}", l.unread[0]),
    };
    if l.dirs.is_empty() {
        let said = format!("{}: nothing could be read{unread}", reader.name());
        return (GlobeTiles::default(), GlobeWorld::default(), l, said);
    }
    let said = format!(
        "{}: {} regions, {} tiles listed, {} of them on this disk, {} places, {} areas{unread}",
        reader.name(),
        l.dirs.len(),
        l.tiles.len(),
        l.on_disk.len(),
        l.places.len(),
        l.areas.len(),
    );
    let tiles = GlobeTiles { cloud: l.tiles.clone(), disk: l.on_disk.clone(), fetches: l.fetches };
    let races_of = crate::challenge_list::file_generation();
    let regions = match reader.home().map(|h| crate::world_store::areas_of(&h)) {
        Some(Ok(areas)) => areas,
        Some(Err(e)) => {
            warn!("globe: {e}: no challenge's ring");
            l.unread.push(e);
            Vec::new()
        }
        None => Vec::new(),
    };
    let runs = crate::course_run::built_in(&regions);
    let world = GlobeWorld { places: important(l.places.clone(), NAMED), areas: l.areas.clone(), runs, regions, races_of };
    (tiles, world, l, said)
}

/// What reads a side of the switch: this run's two sources (`globe_world::reader_of`); a
/// test's own folders, which ask no network.
#[derive(Resource)]
struct Sides(Box<dyn Fn(Side) -> Result<Arc<dyn Reader>, String> + Send + Sync>);

/// What the background reading of the world hands the globe when it is done.
type Loaded = (GlobeTiles, GlobeWorld, Listing, String);

/// The reading of the world under way (`receive` takes what it hands over), and the
/// reader, kept for asking what is on this disk and for the jump (None:
/// this side has no bricks).
#[derive(Resource, Default)]
struct Source {
    reader: Option<Arc<dyn Reader>>,
    loading: Mutex<Option<std::sync::mpsc::Receiver<Loaded>>>,
    /// What was read, when all of it was: kept for a switch back.
    listing: Option<Listing>,
}

/// The side not shown, as it was left: being read, or read whole. A switch back goes on
/// from there and asks its source nothing again; one that could not be read whole is not
/// kept, and is read anew.
#[derive(Resource, Default)]
struct Left(Option<(Source, GlobeTiles, GlobeWorld)>);

impl Source {
    /// Begins to read `reader` beside the game (of a download it is some seconds of
    /// requests; until it is done the globe shows the earth alone). What another reading
    /// still finds is dropped.
    fn read(reader: Result<Arc<dyn Reader>, String>) -> Result<Source, String> {
        let reader = reader?;
        let (give, loading) = std::sync::mpsc::channel::<Loaded>();
        let for_thread = reader.clone();
        crate::aside::spawn(move || {
            let _ = give.send(load_world(&*for_thread));
        });
        Ok(Source { reader: Some(reader), loading: Mutex::new(Some(loading)), listing: None })
    }
}

/// The globe asked for by its key or the touch menu ([`toggle`] opens it).
#[derive(Resource, Default, Debug, PartialEq)]
pub struct Ask(bool);

impl Ask {
    /// Asks for the globe; during a timed run, why not (a jump would leave the run's scene).
    pub fn open(&mut self, runs: &crate::course_run::Runs) -> Result<(), String> {
        if let Some(why) = crate::course_run::scene_held(runs) {
            return Err(crate::course_run::held_text(runs, why));
        }
        self.0 = true;
        Ok(())
    }
}

/// Where the car is on the earth (a direction, S2's axes): the car the player sees (while
/// replaying, the recorded one). The lot built in has the place the set of bricks gives the
/// lot, its middle at `lot` (`about::lot`). None on the lot with no such place.
fn car_place(sim: &crate::sim::Sim, rewind: Option<&crate::replay::Rewind>, lot: impl FnOnce() -> Option<[f64; 2]>) -> Option<[f64; 3]> {
    let p = match rewind.and_then(|r| r.shown()) {
        Some(v) => [v.world[0], v.world[2]],
        None => sim.ground_place(),
    };
    on_earth(sim, p, lot)
}

/// Where the point (x, z) of the scene's metres is on the earth (a direction, S2's axes), as `car_place`.
pub fn on_earth(sim: &crate::sim::Sim, p: [f64; 2], lot: impl FnOnce() -> Option<[f64; 2]>) -> Option<[f64; 3]> {
    match &sim.world {
        Some(w) => Some(w.frame.xyz(p[0], p[1])),
        None => lot().map(|at| crate::lot_brick::on_earth(at, p)),
    }
}

/// The globe's key and Close: opened over the car when asked for, nothing chosen yet; closed
/// by the same key. While it is open it knows where the car is.
fn toggle(
    mut ask: ResMut<Ask>,
    mut globe: ResMut<Globe>,
    keys: Res<ButtonInput<KeyCode>>,
    wheel: Res<crate::wheel::WheelState>,
    notes: Res<crate::notes::NoteMode>,
    sim: Res<crate::SimRes>,
    rewind: Option<Res<crate::replay::Rewind>>,
) {
    let car = || car_place(&sim.0, rewind.as_deref(), crate::about::lot);
    if std::mem::take(&mut ask.0) {
        globe.open = true;
        if let Some(p) = car() {
            let [lat, lon] = s2cell::latlon_of_xyz(p);
            globe.view = View { lat, lon, height: CAR_HEIGHT }.clamped();
            (globe.pin, globe.challenge) = (None, None);
        }
        // (`--globe ...,jump` closed before it set off: the view is of another place now)
        globe.jump_at_start = false;
    } else if globe.open && !notes.holds() {
        let given = read_keyboard(&wheel.keys, players(), &keys, false);
        if given.shared.pressed.contains(Function::Globe) || globe.tap == Some(Tap::On(Plate::Close)) {
            globe.close();
        }
    }
    if globe.open {
        globe.car = car();
    }
}

/// The switch: the globe on its other side, read when first shown (`Left`), the place chosen kept. Not while a
/// jump is under way, whose ground is the side's it was asked on.
#[allow(clippy::too_many_arguments)]
fn switch_side(
    mut globe: ResMut<Globe>,
    keys: Res<ButtonInput<KeyCode>>,
    jump: Res<crate::globe_jump::Jump>,
    notes: Res<crate::notes::NoteMode>,
    sides: Res<Sides>,
    mut source: ResMut<Source>,
    mut tiles: ResMut<GlobeTiles>,
    mut world: ResMut<GlobeWorld>,
    mut left: ResMut<Left>,
) {
    let key = bindings::keyboard().fixed_pressed(&keys, Function::GlobeSource) && !notes.holds();
    let asked = key || globe.tap == Some(Tap::On(Plate::Source));
    if !globe.open || !asked || globe.shot.is_some() || jump.pending() {
        return;
    }
    globe.side = globe.side.other();
    let was = (std::mem::take(&mut *source), std::mem::take(&mut *tiles), std::mem::take(&mut *world));
    let keep = was.0.listing.is_some() || was.0.loading.lock().unwrap().is_some();
    match std::mem::replace(&mut left.0, keep.then_some(was)) {
        Some(back) => {
            (*source, *tiles, *world) = back;
            (globe.loaded, globe.said, globe.drawn) = (source.listing.is_some(), None, None);
        }
        None => {
            let reader = (sides.0)(globe.side);
            globe.show(reader, &mut source, &mut tiles, &mut world);
        }
    }
}

/// The world as read in the background, taken in: the tiles and the places.
fn receive(
    mut source: ResMut<Source>,
    mut globe: ResMut<Globe>,
    mut tiles: ResMut<GlobeTiles>,
    mut world: ResMut<GlobeWorld>,
) {
    use std::sync::mpsc::TryRecvError;
    if world.races_of != crate::challenge_list::file_generation() {
        world.see_races();
        globe.drawn = None;
    }
    let got = match source.loading.lock().unwrap().as_ref().map(|r| r.try_recv()) {
        None | Some(Err(TryRecvError::Empty)) => return,
        Some(got) => got.ok(),
    };
    *source.loading.lock().unwrap() = None;
    // (The reading ended without a word: a switch and back reads the side anew.)
    let Some(got) = got else {
        globe.loaded = true;
        globe.said = Some("the bricks could not be read".into());
        return;
    };
    let Some(reader) = source.reader.clone() else {
        return;
    };
    let (t, w, listing, said) = got;
    info!("globe: {said}");
    *tiles = t;
    *world = w;
    globe.loaded = true;
    globe.drawn = None;
    if tiles.cloud.is_empty() {
        globe.said = Some(match globe.side {
            Side::Online => "the online bricks could not be read".into(),
            Side::Local => format!("{} cannot be read", reader.name()),
        });
    } else if reader.out_of_date() {
        globe.said = Some("no answer from the network: the world shown may be out of date".into());
    } else if listing.unread.is_empty() {
        source.listing = Some(listing);
    }
}

/// The places named on the globe at most, of each area.
pub const NAMED: usize = 5;

/// The places the globe names: of each area the `n` most important. By kind (cities,
/// towns, the places the route's own entry signs name, villages, the rest) and, within a
/// kind, in the bake's order (along the route).
pub fn important(places: Vec<Place>, n: usize) -> Vec<Place> {
    let mut areas: Vec<(String, Vec<Place>)> = Vec::new();
    for p in places {
        match areas.iter_mut().find(|a| a.0 == p.area) {
            Some(a) => a.1.push(p),
            None => areas.push((p.area.clone(), vec![p])),
        }
    }
    let mut out = Vec::new();
    for (_, mut of_area) in areas {
        // (a stable sort: the bake's order within a kind)
        of_area.sort_by_key(|p| place_rank(&p.kind));
        of_area.truncate(n);
        out.extend(of_area);
    }
    out
}

/// The camera move of a jump (`globe_shot`): while one runs, the globe's camera is its,
/// not the player's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shot {
    /// The car is put down and the view round it drawn, the globe's camera standing still:
    /// the dive begins once nothing is waited for. `waited`: seconds so far; `landed`: the
    /// car was in its place at the last frame, so what the view says is of there.
    Set { waited: f64, landed: bool },
    /// The globe's camera dives onto the place; `still`: seconds its height has been at
    /// the dive's end, still sliding over the car.
    Dive { still: f64 },
    /// The game's camera comes down from above the car to where the player's camera is,
    /// the globe fading out over it; `t`: seconds so far, `rate0`: the rate the dive
    /// arrived with (0 after a wait).
    Descent { t: f64, rate0: f64 },
}

/// The dive waits this long at most for the ground read to be drawn, then begins [s]
/// (ESTIMATE: some seconds more than a slow machine needs to show what is in memory).
const DRAW_WAIT: f64 = 20.0;

/// One step of the dive: the height shrinks (or grows) towards the dive's end at its
/// rate, and the camera slides towards over `target` (latitude, longitude).
fn dive_step(v: View, target: [f64; 2], dt: f64) -> View {
    let a = 1.0 - (-SLIDE_RATE * dt).exp();
    let dlon = (target[1] - v.lon + 180.0).rem_euclid(360.0) - 180.0;
    let k = (DIVE_RATE * dt).exp();
    View {
        lat: v.lat + (target[0] - v.lat) * a,
        lon: (v.lon + dlon * a + 180.0).rem_euclid(360.0) - 180.0,
        height: if v.height > DIVE_TO {
            (v.height / k).max(DIVE_TO)
        } else {
            (v.height * k).min(DIVE_TO)
        },
    }
}

/// `M7_GLOBE_HOLD=S`: the descent stops S seconds in and stays (pictures of a moment of
/// the shot: with `--globe LAT,LON,KM,jump --screenshot`).
fn descent_hold() -> Option<f64> {
    static HOLD: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    *HOLD.get_or_init(|| std::env::var("M7_GLOBE_HOLD").ok()?.parse().ok())
}

/// The globe: whether it is open and where its camera is.
#[derive(Resource)]
pub struct Globe {
    pub open: bool,
    pub view: View,
    /// What the overlay (grid, lit cells) was last made for.
    drawn: Option<(View, [u32; 2])>,
    /// Whether the cameras and the game's hold follow `open` already.
    applied: Option<bool>,
    /// The game was holding still for another reason when the globe opened.
    was_frozen: bool,
    /// The place chosen by a click (a direction, S2's axes), and what was last said about
    /// it (why Enter did nothing).
    pub pin: Option<[f64; 3]>,
    pub said: Option<String>,
    /// The challenge whose ring was clicked (its id in the list): the pin is its start
    /// box, and Enter lands the car exactly there.
    pub challenge: Option<String>,
    /// Where the car is (a direction, S2's axes), while the globe is open.
    car: Option<[f64; 3]>,
    /// What the copy key last did, in words, and until when they are shown [s, real time].
    copied: Option<(String, f64)>,
    /// `--globe ...,jump`: the place under the camera is to be driven to at once.
    jump_at_start: bool,
    /// The camera move of the jump under way.
    pub shot: Option<Shot>,
    /// Whether the world has been read (`receive`): before, nothing is known to exist.
    pub loaded: bool,
    /// The source shown.
    pub side: Side,
    /// The dark look, or the light one.
    pub dark: bool,
    /// This frame's click or touch.
    tap: Option<Tap>,
    /// A controller is the device in use: the crosshair is shown, and it is the place the
    /// globe zooms about and chooses.
    pub aim: bool,
    /// Drive to the place chosen (a controller's button; `drive_there` takes it).
    go: bool,
}

impl Globe {
    pub(crate) fn new(open: Option<View>, jump_at_start: bool, side: Side) -> Globe {
        Globe {
            open: open.is_some(),
            view: open.unwrap_or(View::START).clamped(),
            drawn: None,
            applied: None,
            was_frozen: false,
            pin: None,
            said: None,
            challenge: None,
            car: None,
            copied: None,
            jump_at_start,
            shot: None,
            loaded: false,
            side,
            dark: false,
            tap: None,
            // (for pictures)
            aim: std::env::var_os("M7_GLOBE_AIM").is_some(),
            go: false,
        }
    }

    /// Open over the game.
    #[cfg(test)]
    pub fn for_tests() -> Globe {
        Globe::new(Some(View::START), false, Side::Local)
    }

    /// Closed, a jump's shot ended with it.
    pub fn close(&mut self) {
        self.open = false;
        self.shot = None;
        self.copied = None;
        // (what was said of the place chosen; of the bricks it stays while there are none)
        if self.pin.is_some() {
            self.said = None;
        }
    }

    /// Shows what `reader` reads: what the globe knew of another source goes, and the new
    /// one's comes in with `receive`. No reader: nothing, and why.
    fn show(
        &mut self,
        reader: Result<Arc<dyn Reader>, String>,
        source: &mut Source,
        tiles: &mut GlobeTiles,
        world: &mut GlobeWorld,
    ) {
        (*tiles, *world) = Default::default();
        self.drawn = None;
        let read = Source::read(reader);
        (self.loaded, self.said) = (read.is_err(), read.as_ref().err().cloned());
        *source = read.unwrap_or_default();
    }
}

/// A click, or a finger's touch, that did not drag.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tap {
    /// On one of the globe's plates.
    On(Plate),
    /// On the picture [points].
    At(Vec2),
}

/// The crosshair in the middle of the globe's picture.
#[derive(Component)]
struct Crosshair;

/// The plates that take a click.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
enum Plate {
    /// The switch: this machine or online.
    Source,
    /// The look: light or dark.
    Look,
    /// Drive there and Close, for a touch screen: no keys.
    Drive,
    Close,
}

pub struct GlobePlugin {
    /// `--globe [LAT,LON,KM]`: open at the start, there.
    pub open: Option<View>,
    /// `--globe LAT,LON,KM,jump`: and driven to at once.
    pub jump: bool,
}

impl Plugin for GlobePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(GlobeTiles::default())
            .insert_resource(GlobeWorld::default())
            .insert_resource(Source::default())
            .insert_resource(Sides(Box::new(crate::globe_world::reader_of)))
            .init_resource::<Left>()
            .insert_resource(Globe::new(self.open, self.jump, start_side()))
            .init_resource::<Ask>()
            .init_resource::<map::Drawn>()
            .init_resource::<Hands>()
            .init_resource::<crate::globe_jump::Jump>()
            .init_resource::<crate::globe_ahead::Ahead>()
            // After the game's input: it reads Esc as "quit" unless the game holds still,
            // so the Esc that closes the globe must not let the game go in the same frame
            // before the input has looked.
            .add_systems(
                Update,
                (
                    // (Made, and the world first read, when first opened.)
                    (toggle, (setup, first_read).run_if(first_opened)).chain(),
                    (
                        receive,
                        apply_open,
                        fit_image,
                        taps,
                        switch_side,
                        control,
                        drive_there,
                        shot,
                        place_camera,
                        (change_look, map::view_size.pipe(map::stream), overlay).chain(),
                        labels,
                        challenge_labels,
                        copy_place,
                        (readout, switch_look, crosshair, car_mark),
                    )
                        .chain()
                        .run_if(resource_exists::<GlobeImage>),
                )
                    .chain()
                    .after(crate::Stage::Input),
            )
            // The jump's second half; before the physics, so the car is on its road
            // before it is stepped.
            .add_systems(
                Update,
                crate::globe_jump::land
                    .after(crate::Stage::Input)
                    .before(crate::Stage::Physics),
            )
            // The shot's last part on the game's camera: over what the game's own camera
            // system has just put there, and after the shot's clock.
            .add_systems(
                Update,
                crate::globe_shot::fly
                    .after(crate::Stage::Camera)
                    .after(shot),
            );
    }
}

/// The side the globe starts on: this run's own (`world_fetch::own_side`). For pictures,
/// `M7_GLOBE_SOURCE=local` or `online`.
fn start_side() -> Side {
    match std::env::var("M7_GLOBE_SOURCE").as_deref() {
        Ok("local") => Side::Local,
        Ok("online") => Side::Online,
        _ => crate::world_fetch::own_side(),
    }
}

fn first_opened(globe: Res<Globe>, made: Option<Res<GlobeImage>>) -> bool {
    globe.open && made.is_none()
}

/// A side's name on the switch.
fn side_name(side: Side) -> &'static str {
    match side {
        Side::Local => "this machine",
        Side::Online => "online",
    }
}

/// The first reading of the side the globe starts on.
fn first_read(
    mut globe: ResMut<Globe>,
    mut source: ResMut<Source>,
    mut tiles: ResMut<GlobeTiles>,
    mut world: ResMut<GlobeWorld>,
) {
    let reader = crate::globe_world::reader_of(globe.side);
    globe.show(reader, &mut source, &mut tiles, &mut world);
}

#[derive(Component)]
struct GlobeCamera;
/// The node that shows the globe's image over the whole view.
#[derive(Component)]
struct GlobeRoot;
/// Everything over the globe's picture (names, marks, the two plates): hidden while the
/// globe fades into the game's view.
#[derive(Component)]
struct Chrome;
#[derive(Component)]
struct Readout;
/// A side's word on the switch's plate: lit when the globe shows that side.
#[derive(Component)]
struct SideWord(Side);
/// A look's word on its plate (true: dark).
#[derive(Component)]
struct LookWord(bool);
/// A place's name on the globe (one of a fixed number, used again as the view moves): the
/// node, and the text in it.
#[derive(Component)]
struct PlaceLabel(usize);
#[derive(Component)]
struct PlaceName(usize);
/// The ring at an area's start.
#[derive(Component)]
struct AreaMark(usize);
/// The ring at a challenge's start box (one of a fixed number, given to the challenges in
/// view in the list's order), and its name beside it: the node, and the text in it.
#[derive(Component)]
struct ChallengeMark(usize);
#[derive(Component)]
struct ChallengeLabel(usize);
#[derive(Component)]
struct ChallengeName(usize);
/// The most challenges' rings shown at once (a choice: the list has one on the earth now).
const CHALLENGES: usize = 8;
/// A challenge's ring: its width [points], a little wider than an area's, and its gold (a
/// choice: apart from the areas' white rings, the pin's red and the tiles' orange and
/// green).
const CHALLENGE_MARK: f32 = 20.0;
const CHALLENGE_GOLD: [f32; 3] = [0.93, 0.70, 0.10];
/// A challenge is named when a point of the screen covers less than this [km] (a choice:
/// as the towns, `NAMED_UNDER`).
const CHALLENGE_NAMED_UNDER: f64 = 0.35;
/// The switch's place under the legend [points], and the least height of what a finger
/// touches (Apple's 44 pt).
const SWITCH_TOP: f32 = 50.0;
const FINGER: f32 = 44.0;
/// The pin on the place chosen.
#[derive(Component)]
struct PinMark;
const PIN: f32 = 14.0;
/// The mark on the car: a blue dot with a white edge and a dark line round it, small enough
/// to leave a challenge's ring round it in sight (a choice: a colour nothing else here has).
#[derive(Component)]
struct CarMark;
const CAR_MARK: f32 = 12.0;
const CAR_INK: [f32; 3] = [0.10, 0.36, 0.95];
/// The crosshair's strokes [points]: from this far off the middle (clear of the pin and of a
/// ring's inside), this long and this wide. A choice, by eye.
const AIM_GAP: f32 = 12.0;
const AIM_LONG: f32 = 16.0;
const AIM_WIDE: f32 = 3.0;
const PIN_INK: [f32; 3] = [0.78, 0.08, 0.20];
/// A press and release of the mouse that moved less than this is a click [points].
const CLICK_SLACK: f32 = 4.0;
/// The same for a finger, which is never still [points] (a choice).
const TOUCH_SLACK: f32 = 12.0;
/// The most names and rings shown at once.
const LABELS: usize = 40;
const MARKS: usize = 8;
/// A name's text size [points] and, for keeping names apart, the width of one of its
/// letters (the HUD's font has one width: 0.6 of the size) and its height.
const LABEL_SIZE: f32 = 13.0;
const LABEL_LETTER: f64 = 0.6 * LABEL_SIZE as f64;
const LABEL_HIGH: f64 = 18.0;
/// The room left and right of a name on its plate [points].
const LABEL_PAD: f32 = 4.0;
/// The ring's width [points].
const MARK: f32 = 16.0;
/// The height the camera goes to over an area's start (Home) [km]: the Busa's tiles
/// fill most of the view.
const AREA_HEIGHT: f64 = 14.0;
/// The height it opens at over the car [km]: about four kilometres of ground from the top
/// of the view to the bottom (a choice).
const CAR_HEIGHT: f64 = 6.0;
/// How long what was copied stays on screen [s] (a choice: as the panels' toast for it).
const COPIED_S: f64 = 3.0;
const INK: [f32; 3] = [0.12, 0.15, 0.22];

/// What is made again when the view changes: the grid's lines and the lit cells.
#[derive(Component)]
struct Overlay;

/// The image the globe's camera draws into.
#[derive(Resource)]
struct GlobeImage(Handle<Image>);

/// The materials of what is made again with the view.
#[derive(Resource)]
struct OverlayLook {
    /// The sea, the land, the water on it, its islands, and the coasts' lines.
    earth: [Handle<StandardMaterial>; 5],
    cells: Handle<StandardMaterial>,
    lines: Handle<StandardMaterial>,
}

/// A blended, unlit layer: `order` says which is drawn over which (the layers share one
/// place, so the order alone sorts them; the greater is drawn later). Lines must have 0:
/// the order is also the pipeline's depth bias, which only triangles can have. So the
/// filled layers count up to the lines from below.
fn layer(colour: Color, order: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: colour,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        double_sided: true,
        alpha_mode: AlphaMode::Blend,
        depth_bias: order,
        ..default()
    }
}

fn fill_mesh(f: &g::Fill) -> Mesh {
    let dirs: Vec<[f64; 3]> = f
        .points
        .iter()
        .map(|p| g::xyz([p[0] as f64, p[1] as f64]))
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        dirs.iter().map(|&d| vertex(d, R)).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        dirs.iter().map(|&d| vertex(d, 1.0)).collect::<Vec<_>>(),
    )
    .with_inserted_indices(Indices::U32(f.tris.clone()))
}

/// Lines of directions as one mesh of line pieces, each point with a colour (linear).
fn line_mesh<'a>(lines: impl Iterator<Item = (&'a [[f64; 3]], [f32; 4])>) -> Mesh {
    let (mut pos, mut nor, mut col) = (Vec::new(), Vec::new(), Vec::new());
    for (l, c) in lines {
        for w in l.windows(2) {
            for p in w {
                pos.push(vertex(*p, R));
                nor.push(vertex(*p, 1.0));
                col.push(c);
            }
        }
    }
    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
}

/// A see-through colour as it comes out over the land (blended in linear light, as the
/// picture is): the legend's squares.
fn over_land(c: [f32; 4]) -> Color {
    let (top, under) = (linear(c), linear([LAND[0], LAND[1], LAND[2], 1.0]));
    let mix = |i: usize| top[i] * top[3] + under[i] * (1.0 - top[3]);
    Color::linear_rgb(mix(0), mix(1), mix(2))
}

fn linear(c: [f32; 4]) -> [f32; 4] {
    let l = Color::srgba(c[0], c[1], c[2], c[3]).to_linear();
    [l.red, l.green, l.blue, l.alpha]
}

/// The font of the globe's words (the names of places and challenges, the line at the
/// bottom): the HUD's Fira Mono, and for the accented letters
/// it lacks egui's monospace (Hack, built in with the drawer's fonts), as the drawer falls
/// back for them, so a name reads as the drawer and the run's card write it ("LAMPARE -
/// CEFALÙ"). Hack's letters are 0.602 of the size wide, Fira Mono's 0.6 (`LABEL_LETTER`).
fn accented_font(fonts: &mut Assets<Font>) -> bevy::text::FontSource {
    let defs = bevy_egui::egui::FontDefinitions::default();
    let mut list = vec![bevy::text::FontSource::Handle(Handle::default())];
    if let Some(d) = defs.font_data.get("Hack") {
        list.push(bevy::text::FontSource::Handle(fonts.add(Font::from_bytes(d.font.to_vec()))));
    }
    bevy::text::FontSource::List(list)
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fonts: ResMut<Assets<Font>>,
    touch: Res<crate::touch_view::TouchMode>,
    mut globe: ResMut<Globe>,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
) {
    globe.dark = map::starts_dark(offscreen.is_none());
    let accented = accented_font(&mut fonts);
    let image = images.add(Image::new_target_texture(
        64,
        64,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands.insert_resource(GlobeImage(image.clone()));
    commands.spawn((
        GlobeCamera,
        Camera3d::default(),
        Camera {
            // (before the minimap, -2, the 3D view, -1, and the HUD, 0, which shows it)
            order: -3,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::srgb(SPACE[0], SPACE[1], SPACE[2])),
            ..default()
        },
        RenderTarget::Image(image.clone().into()),
        Projection::Perspective(PerspectiveProjection {
            fov: FOV,
            ..default()
        }),
        // (thin lines: without it they crawl as the globe turns)
        Msaa::Sample4,
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        bevy::core_pipeline::tonemapping::DebandDither::Disabled,
        RenderLayers::layer(LAYER),
        Transform::default(),
    ));
    commands
        .spawn((
            GlobeRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: Display::None,
                ..default()
            },
            ImageNode::new(image),
            // (over the 3D view and the HUD)
            GlobalZIndex(1000),
        ))
        .with_children(|root| {
            root.spawn((
                Chrome,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ))
            .with_children(|p| {
                // The areas' rings and the places' names (under the plates).
                let ink = Color::srgb(INK[0], INK[1], INK[2]);
                for i in 0..MARKS {
                    p.spawn((
                        AreaMark(i),
                        Node {
                            position_type: PositionType::Absolute,
                            display: Display::None,
                            width: Val::Px(MARK),
                            height: Val::Px(MARK),
                            border: UiRect::all(Val::Px(2.0)),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        // (white with a dark line round it: seen on the land and on the map)
                        BorderColor::all(Color::WHITE),
                        Outline::new(Val::Px(1.0), Val::ZERO, ink),
                    ));
                }
                // The challenges' rings and names.
                let gold = Color::srgb(CHALLENGE_GOLD[0], CHALLENGE_GOLD[1], CHALLENGE_GOLD[2]);
                for i in 0..CHALLENGES {
                    p.spawn((
                        ChallengeMark(i),
                        Node {
                            position_type: PositionType::Absolute,
                            display: Display::None,
                            width: Val::Px(CHALLENGE_MARK),
                            height: Val::Px(CHALLENGE_MARK),
                            border: UiRect::all(Val::Px(4.0)),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BorderColor::all(gold),
                        Outline::new(Val::Px(1.0), Val::ZERO, ink),
                    ));
                    p.spawn((
                        ChallengeLabel(i),
                        Node {
                            position_type: PositionType::Absolute,
                            display: Display::None,
                            height: Val::Px(LABEL_HIGH as f32),
                            align_items: AlignItems::Center,
                            padding: UiRect::horizontal(Val::Px(LABEL_PAD)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        // (a dark plate with gold letters: apart from the places' light ones)
                        BackgroundColor(Color::srgba(SPACE[0], SPACE[1], SPACE[2], 0.82)),
                    ))
                    .with_children(|l| {
                        l.spawn((
                            ChallengeName(i),
                            Text::new(""),
                            TextFont {
                                font: accented.clone(),
                                font_size: LABEL_SIZE.into(),
                                ..default()
                            },
                            TextColor(gold),
                        ));
                    });
                }
                p.spawn((
                    CarMark,
                    // (over the places' names, which are spawned after it)
                    ZIndex(1),
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::None,
                        width: Val::Px(CAR_MARK),
                        height: Val::Px(CAR_MARK),
                        border: UiRect::all(Val::Px(2.0)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BorderColor::all(Color::WHITE),
                    BackgroundColor(Color::srgb(CAR_INK[0], CAR_INK[1], CAR_INK[2])),
                    Outline::new(Val::Px(1.0), Val::ZERO, ink),
                ));
                p.spawn((
                    PinMark,
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::None,
                        width: Val::Px(PIN),
                        height: Val::Px(PIN),
                        border: UiRect::all(Val::Px(3.0)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BorderColor::all(Color::srgb(PIN_INK[0], PIN_INK[1], PIN_INK[2])),
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
                ));
                for i in 0..LABELS {
                    p.spawn((
                        PlaceLabel(i),
                        Node {
                            position_type: PositionType::Absolute,
                            display: Display::None,
                            height: Val::Px(LABEL_HIGH as f32),
                            column_gap: Val::Px(5.0),
                            align_items: AlignItems::Center,
                            padding: UiRect::horizontal(Val::Px(LABEL_PAD)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        // (a light plate: a name reads over the pale land and the map alike)
                        BackgroundColor(Color::srgba(LAND[0], LAND[1], LAND[2], 0.82)),
                    ))
                    .with_children(|l| {
                        l.spawn((
                            Node {
                                width: Val::Px(5.0),
                                height: Val::Px(5.0),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(ink),
                        ));
                        l.spawn((
                            PlaceName(i),
                            Text::new(""),
                            TextFont {
                                font: accented.clone(),
                                font_size: LABEL_SIZE.into(),
                                ..default()
                            },
                            TextColor(ink),
                        ));
                    });
                }
                // The crosshair: four strokes round the middle, white with a dark line round
                // them as the marks.
                p.spawn((
                    Crosshair,
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::None,
                        left: Val::Percent(50.0),
                        top: Val::Percent(50.0),
                        ..default()
                    },
                ))
                .with_children(|c| {
                    let (near, long, wide) = (AIM_GAP, AIM_LONG, AIM_WIDE);
                    for (left, top, width, height) in [
                        (near, -wide / 2.0, long, wide),
                        (-near - long, -wide / 2.0, long, wide),
                        (-wide / 2.0, near, wide, long),
                        (-wide / 2.0, -near - long, wide, long),
                    ] {
                        c.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(left),
                                top: Val::Px(top),
                                width: Val::Px(width),
                                height: Val::Px(height),
                                ..default()
                            },
                            BackgroundColor(Color::WHITE),
                            Outline::new(Val::Px(1.0), Val::ZERO, ink),
                        ));
                    }
                });
                // Both lines of text on a dark plate: the land under them is light.
                let plate = |node: Node| {
                    (
                        Node {
                            position_type: PositionType::Absolute,
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                            column_gap: Val::Px(8.0),
                            align_items: AlignItems::Center,
                            border_radius: BorderRadius::all(Val::Px(6.0)),
                            ..node
                        },
                        BackgroundColor(Color::srgba(SPACE[0], SPACE[1], SPACE[2], 0.82)),
                    )
                };
                let words = |s: &str| {
                    (
                        Text::new(s),
                        TextFont {
                            font: accented.clone(),
                            font_size: 14.0.into(),
                            ..default()
                        },
                        TextColor(Color::srgb(0.86, 0.89, 0.93)),
                    )
                };
                p.spawn(plate(Node {
                    left: Val::Px(14.0),
                    bottom: Val::Px(12.0),
                    ..default()
                }))
                .with_children(|l| {
                    l.spawn((Readout, words("")));
                });
                p.spawn(plate(Node {
                    left: Val::Px(14.0),
                    top: Val::Px(12.0),
                    ..default()
                }))
                .with_children(|l| {
                    for (c, name) in [(CLOUD, "in the cloud"), (DISK, "on this disk")] {
                        l.spawn((
                            Node {
                                width: Val::Px(13.0),
                                height: Val::Px(13.0),
                                ..default()
                            },
                            BackgroundColor(over_land(c)),
                        ));
                        l.spawn((
                            words(name),
                            Node {
                                margin: UiRect::right(Val::Px(10.0)),
                                ..default()
                            },
                        ));
                    }
                });
                // The switch, under the legend.
                p.spawn((
                    Plate::Source,
                    plate(Node {
                        left: Val::Px(14.0),
                        top: Val::Px(SWITCH_TOP),
                        min_height: if touch.enabled { Val::Px(FINGER) } else { Val::Auto },
                        ..default()
                    }),
                ))
                .with_children(|l| {
                    l.spawn(words("bricks:"));
                    for side in [Side::Local, Side::Online] {
                        l.spawn((
                            SideWord(side),
                            words(side_name(side)),
                            Node {
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                        ));
                    }
                    if !touch.enabled {
                        l.spawn(words(&fixed_first(Function::GlobeSource)));
                    }
                });
                // The look, under the switch.
                let high = if touch.enabled { FINGER + 8.0 } else { 38.0 };
                p.spawn((
                    Plate::Look,
                    plate(Node {
                        left: Val::Px(14.0),
                        top: Val::Px(SWITCH_TOP + high),
                        min_height: if touch.enabled { Val::Px(FINGER) } else { Val::Auto },
                        ..default()
                    }),
                ))
                .with_children(|l| {
                    l.spawn(words("map:"));
                    for (dark, name) in [(false, "light"), (true, "dark")] {
                        l.spawn((
                            LookWord(dark),
                            words(name),
                            Node {
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                        ));
                    }
                });
                // A touch screen has no keys: Drive there and Close.
                if touch.enabled {
                    p.spawn(Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(14.0 + touch.insets.right),
                        bottom: Val::Px(12.0 + touch.insets.bottom),
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|row| {
                        for (kind, name) in [(Plate::Drive, "Drive there"), (Plate::Close, "Close")] {
                            let (mut node, back) = plate(Node {
                                min_height: Val::Px(FINGER),
                                ..default()
                            });
                            node.position_type = PositionType::Relative;
                            row.spawn((kind, node, back))
                            .with_children(|l| {
                                l.spawn(words(name));
                            });
                        }
                    });
                }
            });
        });

    let earth = match g::Globe::read(EARTH) {
        Ok(e) => e,
        Err(e) => {
            warn!("{e}");
            g::Globe::default()
        }
    };
    let mut part = |mesh: Mesh, material: StandardMaterial| -> Handle<StandardMaterial> {
        let material = materials.add(material);
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            RenderLayers::layer(LAYER),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
        material
    };
    let rgb = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]);
    // The sea: the one opaque part.
    let sea = part(
        Sphere::new((R - SEA_UNDER) as f32).mesh().uv(180, 90),
        StandardMaterial {
            base_color: rgb(SEA),
            unlit: true,
            fog_enabled: false,
            ..default()
        },
    );
    let ground = part(fill_mesh(&earth.land), layer(rgb(LAND), -6.0));
    let water = part(fill_mesh(&earth.water), layer(rgb(SEA), -5.0));
    let islands = part(fill_mesh(&earth.islands), layer(rgb(LAND), -4.0));
    let dirs = |lines: &Vec<Vec<[f32; 2]>>| -> Vec<Vec<[f64; 3]>> {
        lines
            .iter()
            .map(|l| {
                l.iter()
                    .map(|p| g::xyz([p[0] as f64, p[1] as f64]))
                    .collect()
            })
            .collect()
    };
    let (coast, shore) = (dirs(&earth.coast), dirs(&earth.shore));
    let coasts = part(
        line_mesh(
            coast
                .iter()
                .map(|l| (&l[..], linear(COAST)))
                .chain(shore.iter().map(|l| (&l[..], linear(SHORE)))),
        ),
        layer(Color::WHITE, 0.0),
    );
    commands.insert_resource(OverlayLook {
        earth: [sea, ground, water, islands, coasts],
        cells: materials.add(layer(Color::WHITE, -3.0)),
        lines: materials.add(layer(Color::WHITE, 0.0)),
    });
}

/// Opening and closing: the globe's camera and node on, the panels' layer off and the
/// game held still, and back. Esc closes it. The 3D view's camera stays on under the globe: under the real sky
/// Bevy 0.20.1's atmosphere stops the program when no camera with an atmosphere is drawn
/// (`bevy_pbr` `atmosphere/environment.rs`, the probe's bind group), so the scene is
/// still drawn, unseen, while the globe is open.
fn apply_open(
    mut globe: ResMut<Globe>,
    mut flags: ResMut<crate::UiFlags>,
    mut cams: Query<&mut Camera, With<GlobeCamera>>,
    mut panels: Query<
        (&mut Camera, &mut bevy_egui::EguiContextSettings),
        (With<bevy_egui::PrimaryEguiContext>, Without<GlobeCamera>),
    >,
    mut root: Query<(&mut Node, &mut ImageNode), With<GlobeRoot>>,
    mut chrome: Query<&mut Visibility, With<Chrome>>,
    notes: Res<crate::notes::NoteMode>,
    jump: Res<crate::globe_jump::Jump>,
) {
    // (the drawer's tab and the panels are not part of the globe; the notes taken on it are)
    // Hidden, they take no click, wheel or key either.
    for (mut c, mut settings) in &mut panels {
        let on = !globe.open || notes.holds();
        if c.is_active != on {
            c.is_active = on;
            let input = &mut settings.input_system_settings;
            input.run_write_window_pointer_moved_messages = on;
            input.run_write_pointer_button_messages = on;
            input.run_write_window_touch_messages_system = on;
            input.run_write_mouse_wheel_messages_system = on;
            input.run_write_pinch_gesture_messages_system = on;
            input.run_write_keyboard_input_messages_system = on;
        }
    }
    // (Esc closes it: `esc`, the one rule for Esc.)
    if globe.applied == Some(globe.open) {
        return;
    }
    let open = globe.open;
    if open {
        globe.was_frozen = flags.frozen;
        flags.frozen = true;
        globe.drawn = None;
        // (closed before the car was in its place: it goes on)
        if jump.pending() {
            globe.shot = Some(Shot::Set { waited: 0.0, landed: false });
        }
    } else if globe.applied.is_some() {
        flags.frozen = globe.was_frozen;
        // (a jump's shot leaves the camera at the car: opened again, it is over the car's
        // country)
        if globe.view.height < HEIGHT[0] {
            globe.view.height = AREA_HEIGHT;
        }
    }
    for mut c in &mut cams {
        c.is_active = open;
    }
    for (mut n, mut image) in &mut root {
        n.display = if open { Display::Flex } else { Display::None };
        // (as it was before a shot faded it)
        image.color = Color::WHITE;
    }
    for mut v in &mut chrome {
        *v = Visibility::Inherited;
    }
    globe.applied = Some(open);
}

/// The globe's image at the size of what the HUD draws into, pixel for pixel.
fn fit_image(
    globe: Res<Globe>,
    image: Res<GlobeImage>,
    hud: HudCams,
    mut cam: Query<&mut Camera, (With<GlobeCamera>, Without<HudCamera>)>,
    mut images: ResMut<Assets<Image>>,
) {
    if !globe.open {
        return;
    }
    let Some(want) = hud_camera(&hud, ViewId::FIRST).and_then(|c| c.physical_target_size()) else {
        return;
    };
    if want.x == 0 || want.y == 0 || images.get(&image.0).is_some_and(|i| i.size() == want) {
        return;
    }
    if let Some(mut img) = images.get_mut(&image.0) {
        img.resize(bevy::render::render_resource::Extent3d {
            width: want.x,
            height: want.y,
            depth_or_array_layers: 1,
        });
    }
    // (The camera's target size is recomputed only when the camera changes.)
    for mut c in &mut cam {
        c.set_changed();
    }
}

/// The size in points of the view the globe is drawn in: the first's HUD's.
fn view_points(hud: &HudCams) -> Option<Vec2> {
    hud_camera(hud, ViewId::FIRST).and_then(|c| c.logical_viewport_size())
}

/// The same size in the units its marks are laid out in: Bevy multiplies a node's figures by
/// the HUD's scale, which is not 1 on a touch screen (`touch_view::fit_hud`).
fn mark_points(hud: &HudCams, scale: &UiScale) -> Option<Vec2> {
    view_points(hud).map(|size| size / scale.0)
}

/// This frame's click or touch, on a plate or on the picture: a press and release that did
/// not drag. Not in a screenshot run, whose window may be under the pointer.
#[allow(clippy::too_many_arguments)]
fn taps(
    mut globe: ResMut<Globe>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    touches: Res<Touches>,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
    notes: Res<crate::notes::NoteMode>,
    plates: Query<(&Plate, &ComputedNode, &bevy::ui::UiGlobalTransform)>,
    mut dragged: Local<Option<f32>>,
    mut pinched: Local<bool>,
) {
    globe.tap = None;
    let tapped = touched(&touches, &mut pinched);
    if !globe.open || offscreen.is_some() || notes.holds() {
        return;
    }
    if buttons.just_pressed(MouseButton::Left) {
        *dragged = Some(0.0);
    }
    if let Some(d) = dragged.as_mut() {
        *d += motion.delta.length();
    }
    let Ok(window) = window.single() else {
        return;
    };
    let click = buttons.just_released(MouseButton::Left) && dragged.take().is_some_and(|d| d < CLICK_SLACK);
    let at = if click { window.cursor_position() } else { tapped };
    globe.tap = at.map(|at| {
        let on = plates.iter().find(|(_, n, t)| n.contains_point(**t, at * window.scale_factor()));
        on.map_or(Tap::At(at), |(plate, ..)| Tap::On(*plate))
    });
}

/// Where the only finger on the screen was lifted without having moved [points]; not the
/// last of two that zoomed (`pinched`: a second one has been down since the screen was free).
fn touched(touches: &Touches, pinched: &mut bool) -> Option<Vec2> {
    let down = touches.iter().count();
    *pinched |= down + touches.iter_just_released().count() > 1;
    if down == 0 && std::mem::take(pinched) {
        return None;
    }
    let mut up = touches.iter_just_released();
    let one = up.next().filter(|_| up.next().is_none() && touches.iter().next().is_none())?;
    (one.distance().length() < TOUCH_SLACK).then(|| one.position())
}

/// What the fingers do in this frame: how far they drag the ground [points], and by two of
/// them closing or spreading the height's factor and the place midway between them.
fn fingers(touches: &Touches) -> (Vec2, Option<(f64, Vec2)>) {
    let down: Vec<_> = touches.iter().collect();
    match down[..] {
        [a] => (a.delta(), None),
        [a, b] => {
            let was = a.previous_position().distance(b.previous_position());
            let is = a.position().distance(b.position());
            let middle = (a.position() + b.position()) / 2.0;
            ((a.delta() + b.delta()) / 2.0, Some(((was.max(1.0) / is.max(1.0)) as f64, middle)))
        }
        _ => (Vec2::ZERO, None),
    }
}

/// What the controllers ask of the globe in this frame, by its functions: how the earth is
/// turned (east, north; whole at 1), how the view goes closer (farther below 0), and whether
/// the place under the crosshair is driven to or the globe closed. Read with the other input
/// (`input::gather_input`): a gamepad by its map (`gamepad::PAD_GLOBE`), a wheel by its bindings.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Hands {
    turn: [f64; 2],
    closer: f64,
    drive: bool,
    pub back: bool,
}

impl Hands {
    /// A controller's button for "back", pressed or not.
    #[cfg(test)]
    pub(crate) fn closing(back: bool) -> Hands {
        Hands { back, ..default() }
    }

    pub(crate) fn read(pad: Option<&Gamepad>, wheel: &crate::wheel::WheelInput) -> Hands {
        use crate::gamepad::PAD_GLOBE;
        use crate::controls::wheel_functions::Func;
        let on_wheel = |f: Function| Func::ALL.into_iter().find(|w| Function::from(*w) == f);
        let on_pad = |f: Function| PAD_GLOBE.iter().filter(move |r| r.1 == f).map(|r| r.0);
        // (The wheel's D-pad, as a gamepad's.)
        let on_globe = |f: Function| PAD_GLOBE.iter().any(|r| r.1 == f);
        let on_dpad = |f: Function| wheel.dpad.given(&PAD_GLOBE, on_globe).any(|g| g.0 == f);
        let far = |f: Function| {
            let pad: f64 = pad.map_or(0.0, |p| on_pad(f).map(|i| i.travel(p)).sum());
            pad + on_dpad(f) as i32 as f64
                + on_wheel(f).is_some_and(|w| wheel.held[w.idx()]) as i32 as f64
        };
        let pressed = |f: Function| {
            pad.is_some_and(|p| on_pad(f).any(|i| i.pressed(p)))
                || on_wheel(f).is_some_and(|w| wheel.pressed[w.idx()])
        };
        let between = |to: Function, from: Function| (far(to) - far(from)).clamp(-1.0, 1.0);
        Hands {
            turn: [
                between(Function::GlobePanEast, Function::GlobePanWest),
                between(Function::GlobePanNorth, Function::GlobePanSouth),
            ],
            closer: between(Function::GlobeIn, Function::GlobeOut),
            drive: pressed(Function::GlobeDrive),
            back: pressed(Function::Back),
        }
    }
}

/// Turning and zooming: drag with the mouse or a finger (the ground follows it), the wheel
/// (or two fingers, on a trackpad or the screen) zooms about the pointer (about the middle of
/// the fingers on the screen); the arrow keys turn, Page Up and Page Down zoom; Home goes to
/// an area's start. A click or a touch chooses a place (`drive_there`). A gamepad and a wheel
/// (`Hands`) turn, zoom and choose about the middle, where the crosshair is while one of them is
/// in use; the keys work there too, and Enter drives to it. Not in a screenshot run, whose window may be under the pointer.
#[allow(clippy::too_many_arguments)]
fn control(
    mut globe: ResMut<Globe>,
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    touches: Res<Touches>,
    hud: HudCams,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
    world: Res<GlobeWorld>,
    jump: Res<crate::globe_jump::Jump>,
    notes: Res<crate::notes::NoteMode>,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    (hands, wheel, scale): (Res<Hands>, Res<crate::wheel::WheelState>, Res<UiScale>),
    // (When a controller was last moved, as of the last frame.)
    mut seen: Local<f64>,
    mut next_area: Local<usize>,
) {
    // (below 0: connected, and not touched yet)
    let last = wheel.devices.iter().map(|d| d.last_input).fold(0.0, f64::max);
    let moved = last > std::mem::replace(&mut *seen, last);
    // (during a jump's shot the camera is the shot's)
    if !globe.open || offscreen.is_some() || globe.shot.is_some() || notes.holds() {
        return;
    }
    let Some(size) = view_points(&hud) else {
        return;
    };
    // The device in use: the last one touched. (A key points at nothing: it leaves the
    // crosshair as it is.)
    let pointed = motion.delta != Vec2::ZERO
        || scroll.delta != Vec2::ZERO
        || buttons.get_just_pressed().next().is_some()
        || touches.any_just_pressed();
    let aim = !pointed && (moved || *hands != Hands::default() || globe.aim);
    if globe.aim != aim {
        globe.aim = aim;
    }
    // A click chooses the place under it; a controller's button, or Enter with the crosshair
    // there, the one under the crosshair.
    let enter = bindings::keyboard().fixed_pressed(&keys, Function::GlobeDrive);
    let go = aim && (hands.drive || enter);
    let chosen = match globe.tap {
        Some(Tap::At(c)) => Some(c),
        _ => go.then_some(size / 2.0),
    };
    if let (Some(c), false) = (chosen, jump.pending()) {
        globe.go = go;
        let (w, h) = (size.x as f64, size.y as f64);
        // (A click on a challenge's ring, as large as it is drawn, chooses its start box.)
        let list = crate::challenge_list::list();
        let (at, of) = (c / scale.0, size / scale.0);
        match challenge_at(globe.view, of.x as f64, of.y as f64, &list, &|e| world.builds(e), (at.x as f64, at.y as f64)) {
            Some(i) => {
                let e = &list[i];
                globe.pin = Some(s2cell::xyz_of_latlon(e.start.at[0], e.start.at[1]));
                globe.challenge = Some(e.id.clone());
            }
            None => {
                globe.pin = globe.view.pick(c.x as f64, c.y as f64, w, h);
                globe.challenge = None;
            }
        }
        globe.said = None;
    }
    // Home: over the start of an area, the next one at each press.
    if bindings::keyboard().fixed_pressed(&keys, Function::GlobeNextArea) && !world.areas.is_empty()
    {
        let a = &world.areas[*next_area % world.areas.len()];
        *next_area += 1;
        globe.view = View {
            lat: a.start[0],
            lon: a.start[1],
            height: AREA_HEIGHT,
        }
        .clamped();
        return;
    }
    let mut v = globe.view;
    // A point of the screen as degrees of the sphere under the camera (never more than
    // a quarter of a degree a point: from far away the sphere's edge moves faster).
    let deg = (v.km_per_point(size.y as f64) / R).to_degrees().min(0.25);
    let (mut dx, mut dy) = (0.0, 0.0);
    if buttons.pressed(MouseButton::Left) {
        dx -= motion.delta.x as f64;
        dy += motion.delta.y as f64;
    }
    let (finger, two) = fingers(&touches);
    dx -= finger.x as f64;
    dy += finger.y as f64;
    let key = |f: Function| bindings::keyboard().fixed_held(&keys, f) as i32 as f64;
    let pace = 500.0 * time.delta_secs_f64();
    dx += pace * (key(Function::GlobePanEast) - key(Function::GlobePanWest) + hands.turn[0]);
    dy += pace * (key(Function::GlobePanNorth) - key(Function::GlobePanSouth) + hands.turn[1]);
    v.lon += dx * deg / v.lat.to_radians().cos().max(0.05);
    v.lat += dy * deg;
    v = v.clamped();
    let closer = |v: View, by: f64, at: Vec2| v.zoomed(v.height * by, at.x as f64, at.y as f64, size.x as f64, size.y as f64);
    let lines = |n: f64| (-0.15 * n).exp();
    // (the keys and a controller: about the middle)
    let held = key(Function::GlobeIn) - key(Function::GlobeOut) + hands.closer;
    v = closer(v, lines(6.0 * time.delta_secs_f64() * held), size / 2.0);
    let turned = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y as f64,
        MouseScrollUnit::Pixel => scroll.delta.y as f64 / 40.0,
    };
    if turned != 0.0 {
        let pointer = window.single().ok().and_then(|w| w.cursor_position());
        v = closer(v, lines(turned), pointer.unwrap_or(size / 2.0));
    }
    if let Some((by, middle)) = two {
        v = closer(v, by, middle);
    }
    if v != globe.view {
        globe.view = v;
    }
}

/// What Enter would do at a place: Ok when its tile is on this disk, or can be fetched;
/// else why not.
pub fn can_drive_to(tiles: &GlobeTiles, p: [f64; 3]) -> Result<(), &'static str> {
    let tile = Cell::of_xyz(p, TILE);
    if tiles.disk.contains(&tile) || (tiles.cloud.contains(&tile) && tiles.fetches) {
        Ok(())
    } else if tiles.cloud.contains(&tile) {
        Err("that tile is listed, but it is not in this folder")
    } else {
        Err("no tile there: nothing to drive on")
    }
}

/// The place chosen: its ground is read from the moment it is chosen (`globe_ahead`); Enter
/// asks to go, and once the ground is there the car is put on it (`globe_jump::ask`) and the
/// shot begins. With `--globe ...,jump`: the place under the camera, at the first frame.
#[allow(clippy::too_many_arguments)]
fn drive_there(
    mut globe: ResMut<Globe>,
    keys: Res<ButtonInput<KeyCode>>,
    tiles: Res<GlobeTiles>,
    world: Res<GlobeWorld>,
    mut sim: ResMut<crate::SimRes>,
    mut jump: ResMut<crate::globe_jump::Jump>,
    mut ahead: ResMut<crate::globe_ahead::Ahead>,
    source: Res<Source>,
    notes: Res<crate::notes::NoteMode>,
    time: Res<Time<Real>>,
    rewind: Option<ResMut<crate::replay::Rewind>>,
) {
    let mut go = std::mem::take(&mut globe.go);
    if jump.pending() || globe.shot.is_some() {
        return;
    }
    // (a jump asked for at the start waits until the world has been read)
    if !globe.open || !globe.loaded {
        ahead.choose(None);
        return;
    }
    if std::mem::take(&mut globe.jump_at_start) {
        globe.pin = Some(globe.view.middle());
        globe.challenge = None;
        go = true;
    }
    go |= globe.tap == Some(Tap::On(Plate::Drive))
        || (!notes.holds() && bindings::keyboard().fixed_pressed(&keys, Function::GlobeDrive));
    // (A challenge chosen: its start box, exactly, facing the run's way; only one whose
    // course the bricks shown build, as only its ring is drawn.)
    let challenge = globe.challenge.as_ref().and_then(|id| {
        crate::challenge_list::list()
            .iter()
            .find(|e| &e.id == id && world.builds(e))
            .map(|e| (e.start.at, e.start.deg))
    });
    let none = if globe.aim { "no ground under the crosshair" } else { "click a place first" };
    let place = globe.pin.ok_or(none).and_then(|p| {
        can_drive_to(&tiles, p)?;
        let root = source.reader.as_ref().and_then(|r| r.home()).ok_or("no bricks to drive on")?;
        Ok(crate::globe_ahead::place(root, p, challenge))
    });
    ahead.choose(place.as_ref().ok().cloned());
    match place {
        Err(why) if go => globe.said = Some(why.into()),
        Ok(_) if go => ahead.go(),
        _ => {}
    }
    // (of a download every tile listed is to be had, fetched as it is asked for)
    let there = if tiles.fetches { &tiles.cloud } else { &tiles.disk };
    let replay = rewind.as_ref().is_some_and(|r| r.active);
    if let Err(e) = ahead.read(&mut sim.0, there, replay) {
        warn!("globe: {e}");
        globe.said = Some(e);
    }
    if !ahead.going() {
        return;
    }
    let words = crate::globe_ahead::waiting_words(&tiles, &globe, ahead.left(there));
    if globe.said.as_ref() != Some(&words) {
        globe.said = Some(words);
    }
    match ahead.set_off(&mut sim.0, &mut jump, time.elapsed_secs_f64()) {
        None => {}
        // (the globe stays open, and the game still, until the shot has come down to the
        // car: `shot`)
        Some(Ok(())) => {
            // (a jump ends a replay: the shot comes down to the live car)
            if let Some(mut r) = rewind {
                r.to_live();
            }
            globe.shot = Some(Shot::Set { waited: 0.0, landed: false });
        }
        Some(Err(e)) => {
            warn!("globe: {e}");
            globe.said = Some(e);
        }
    }
}

/// The game holds still during a jump's shot, so nobody else asks the store for the ground
/// round the car.
fn keep_ground(sim: &mut crate::sim::Sim) {
    if let Some(w) = sim.world.clone() {
        w.pump(sim.ground_place(), &mut sim.layout);
    }
}

/// The clock of a jump's shot, and the globe's side of it (`globe_shot` has the words):
/// the dive on the globe's camera; then, while the game's camera comes down
/// (`globe_shot::fly`), the globe's camera with it and its picture fading; at the end the
/// globe closes and the game goes on.
#[allow(clippy::too_many_arguments)]
fn shot(
    mut globe: ResMut<Globe>,
    mut jump: ResMut<crate::globe_jump::Jump>,
    mut sim: ResMut<crate::SimRes>,
    time: Res<Time<Real>>,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
    mut image: Query<&mut ImageNode, With<GlobeRoot>>,
    mut chrome: Query<&mut Visibility, With<Chrome>>,
    // (Frames of the dive and the descent with ground still to be drawn, for the log.)
    mut unfinished: Local<usize>,
) {
    let Some(now) = globe.shot else {
        return;
    };
    if !globe.open {
        globe.shot = None;
        return;
    }
    // (a screenshot run steps evenly, whatever the machine is doing)
    let dt = match offscreen {
        Some(_) => 1.0 / 60.0,
        None => time.delta_secs_f64().min(0.05),
    };
    match now {
        Shot::Set { waited, landed } => {
            if !jump.pending() && jump.landed.is_none() {
                // (the jump was given up: `globe_jump::land` has said why)
                globe.shot = None;
                return;
            }
            keep_ground(&mut sim.0);
            let waited = waited + dt;
            globe.shot = Some(if landed && (crate::world_view::settled() || waited > DRAW_WAIT) {
                info!("globe: the ground there drawn, {:.2} s after the jump was asked for: the dive", time.elapsed_secs_f64() - jump.asked);
                globe.said = None;
                *unfinished = 0;
                Shot::Dive { still: 0.0 }
            } else {
                Shot::Set { waited, landed: jump.landed.is_some() }
            });
        }
        Shot::Dive { still } => {
            *unfinished += !crate::world_view::settled() as usize;
            let Some(target) = jump.landed else {
                globe.shot = None;
                return;
            };
            let mut v = dive_step(globe.view, target, dt);
            let to = s2cell::xyz_of_latlon(target[0], target[1]);
            let there = v.height == DIVE_TO && g::angle(v.middle(), to) * R * 1000.0 < 2.0;
            keep_ground(&mut sim.0);
            if there {
                v.lat = target[0];
                v.lon = target[1];
                globe.view = v;
                // (arriving in motion, the descent goes on at the dive's rate)
                let rate0 = if still < 0.05 { DIVE_RATE } else { 0.0 };
                globe.shot = Some(Shot::Descent { t: 0.0, rate0 });
                for mut vis in &mut chrome {
                    *vis = Visibility::Hidden;
                }
            } else {
                let still = if v.height == DIVE_TO { still + dt } else { 0.0 };
                globe.view = v;
                globe.shot = Some(Shot::Dive { still });
            }
        }
        Shot::Descent { t, rate0 } => {
            *unfinished += !crate::world_view::settled() as usize;
            let t = (t + dt).min(descent_hold().unwrap_or(f64::INFINITY));
            if t >= crate::globe_shot::DESCENT {
                info!("globe: down at the car, {} frames of the dive with ground still to be drawn", *unfinished);
                globe.shot = None;
                globe.open = false;
                globe.pin = None;
                globe.challenge = None;
                globe.said = None;
                jump.landed = None;
                return;
            }
            globe.shot = Some(Shot::Descent { t, rate0 });
            // The globe's camera comes down with the game's while its picture fades (the
            // game's ends some metres from the car: any figure does for these first
            // moments).
            globe.view.height = crate::globe_shot::distance(t, rate0, 7.0) / 1000.0;
            for mut i in &mut image {
                i.color = Color::WHITE.with_alpha(crate::globe_shot::globe_alpha(t));
            }
        }
    }
}

fn place_camera(
    globe: Res<Globe>,
    mut cam: Query<(&mut Transform, &mut Projection), With<GlobeCamera>>,
) {
    if !globe.open {
        return;
    }
    let Ok((mut t, mut proj)) = cam.single_mut() else {
        return;
    };
    let v = globe.view;
    let [eye, _, _, _] = v.frame();
    let at = Transform::from_translation(Vec3::new(eye[0] as f32, eye[1] as f32, eye[2] as f32))
        .looking_at(Vec3::ZERO, Vec3::Y);
    if *t != at {
        *t = at;
    }
    if let Projection::Perspective(p) = &mut *proj {
        // Nothing is nearer than the ground under the camera (the land dips a kilometre
        // at most), nothing farther than the sphere's far side.
        let (near, far) = ((0.4 * v.height) as f32, (2.0 * R + v.height) as f32);
        if p.near != near || p.far != far {
            p.near = near;
            p.far = far;
        }
    }
}

/// What the overlay shows for a view: per level of the grid its lines' strength (0: not
/// shown), and the level the lit cells are shown at.
fn levels_for(view: View, h: f64) -> ([f32; 4], u8) {
    let km = view.km_per_point(h);
    let strength = LEVELS.map(|l| ((cell_km(l) / km / LINE_FROM - 1.0).clamp(0.0, 1.0)) as f32);
    let cells = LEVELS
        .iter()
        .rev()
        .copied()
        .find(|&l| cell_km(l) / km >= CELL_FROM)
        .unwrap_or(LEVELS[0]);
    (strength, cells)
}

/// The lit cells of a level over a cap: each with how much of it is in the cloud's
/// colour and how much on disk's (the share of its tiles that are on disk).
/// Whether a cell is in or near a cap of the sphere (its middle within the cap's reach
/// and a cell and a half).
fn near_cap(c: Cell, middle: [f64; 3], cap: f64) -> bool {
    let k = c.corners_xyz();
    let mid = unit([0, 1, 2].map(|i| k[0][i] + k[1][i] + k[2][i] + k[3][i]));
    g::angle(mid, middle) <= cap + 1.5 * cell_km(c.level) / R
}

fn lit_cells(tiles: &GlobeTiles, level: u8, middle: [f64; 3], cap: f64) -> Vec<(Cell, f32)> {
    let mut all: std::collections::BTreeMap<Cell, (u32, u32)> = Default::default();
    for c in &tiles.cloud {
        all.entry(c.parent(level)).or_default().0 += 1;
    }
    for c in &tiles.disk {
        all.entry(c.parent(level)).or_default().1 += 1;
    }
    all.into_iter()
        .filter(|(c, _)| near_cap(*c, middle, cap))
        .map(|(c, (n, d))| (c, d as f32 / n.max(1) as f32))
        .collect()
}

/// The grid's lines and the lit cells, made again when the view has changed.
#[allow(clippy::too_many_arguments)]
fn overlay(
    mut commands: Commands,
    mut globe: ResMut<Globe>,
    tiles: Res<GlobeTiles>,
    look: Option<Res<OverlayLook>>,
    hud: HudCams,
    old: Query<Entity, With<Overlay>>,
    mut meshes: ResMut<Assets<Mesh>>,
    drawn: Res<map::Drawn>,
) {
    if !globe.open {
        return;
    }
    let (Some(look), Some(size)) = (look, view_points(&hud)) else {
        return;
    };
    let key = (globe.view, [size.x as u32, size.y as u32]);
    if globe.drawn == Some(key) && !tiles.is_changed() {
        return;
    }
    globe.drawn = Some(key);
    for e in &old {
        commands.entity(e).despawn();
    }
    let v = globe.view;
    let (w, h) = (size.x as f64, size.y as f64);
    let (middle, cap) = (v.middle(), v.cap(w, h));
    let (strength, cell_level) = levels_for(v, h);

    // The lit cells. A tile is in the cloud's colour or the disk's. A coarser cell holding
    // tiles of both is the cloud's colour with a square of the disk's in its middle, as
    // much of the cell's area as the share of its tiles that are on disk.
    let (mut pos, mut nor, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (cloud, disk) = (linear(CLOUD), linear(DISK));
    for (c, on_disk) in lit_cells(&tiles, cell_level, middle, cap) {
        // (none under the map)
        let much = drawn.square(c);
        if much <= 0.0 {
            continue;
        }
        // (a piece of a cell no longer than a degree, as the lines')
        let n = (cell_km(c.level) / R).to_degrees().ceil().max(1.0) as usize;
        let (square, frame) = g::cell_inset(c, n, on_disk as f64);
        for (parts, colour) in [(frame, cloud), (square, disk)] {
            let colour = [colour[0], colour[1], colour[2], colour[3] * much];
            for (p, t) in parts {
                let base = pos.len() as u32;
                pos.extend(p.iter().map(|&d| vertex(d, R)));
                nor.extend(p.iter().map(|&d| vertex(d, 1.0)));
                col.extend(std::iter::repeat_n(colour, p.len()));
                idx.extend(t.iter().map(|i| i + base));
            }
        }
    }
    for (k, colour) in map::outline(&tiles, v, h, cap, globe.dark) {
        let base = pos.len() as u32;
        pos.extend(k.map(|d| vertex(d, R)));
        nor.extend(k.map(|d| vertex(d, 1.0)));
        col.extend([colour; 4]);
        idx.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }
    if !idx.is_empty() {
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx));
        commands.spawn((
            Overlay,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(look.cells.clone()),
            Transform::default(),
            RenderLayers::layer(LAYER),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    }

    // The grid: every level whose cells are wide enough, the coarser the stronger.
    let piece = (cap / 48.0).clamp(1e-7, 1f64.to_radians());
    let mut lines: Vec<(Vec<[f64; 3]>, [f32; 4])> = Vec::new();
    let shown = strength.iter().filter(|&&s| s > 0.0).count();
    let mut rank = 0;
    for (l, s) in LEVELS.into_iter().zip(strength) {
        if s <= 0.0 {
            continue;
        }
        rank += 1;
        // (the finest level shown is the faintest)
        let alpha =
            s * (0.62 - 0.13 * (rank - 1) as f32).max(0.22) * if shown == 1 { 0.7 } else { 1.0 };
        // (faint over the map)
        let alpha = alpha * (1.0 - 0.7 * map::seen_from(v.height)) * if globe.dark { 0.5 } else { 1.0 };
        let grid = map::Ink::of(globe.dark).grid;
        let c = linear([grid[0], grid[1], grid[2], alpha]);
        lines.extend(
            g::grid_lines(middle, cap, l, piece)
                .into_iter()
                .map(|line| (line, c)),
        );
    }
    if !lines.is_empty() {
        commands.spawn((
            Overlay,
            Mesh3d(meshes.add(line_mesh(lines.iter().map(|(l, c)| (&l[..], *c))))),
            MeshMaterial3d(look.lines.clone()),
            Transform::default(),
            RenderLayers::layer(LAYER),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    }
}

/// How important a kind of place is: 0 the most (cities), then towns, the places the
/// route's own entry signs name (`city_limit`), villages, the rest.
fn place_rank(kind: &str) -> usize {
    match kind {
        "city" => 0,
        "town" => 1,
        "city_limit" => 2,
        "village" => 3,
        _ => 4,
    }
}

/// A rank's places are named when a point of the screen covers less than this [km]
/// (a choice: cities from 3,700 km up at the usual size, towns from 430, the signed
/// places and villages from 60, the rest from 25).
const NAMED_UNDER: [f64; 5] = [3.0, 0.35, 0.05, 0.05, 0.02];

/// The gap between a name's dot and its text [points].
const LABEL_GAP: f64 = 5.0;

/// Whether two rectangles (left, right, top, bottom) lie over each other.
fn over(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[1] && b[0] < a[1] && a[2] < b[3] && b[2] < a[3]
}

/// The places named in a view `w` by `h` points, and where: (the place's index, x, y of
/// its dot, the gap between the dot and the text). The more important kinds first, each
/// in the list's order; a name that would lie over one already taken, or not wholly in
/// the view, is left out; `max` at most. `marks`: the middles of the areas' rings in the
/// view: a name whose text would cross a ring starts after it (a wider gap). `plates`: the
/// challenges' names, taken before any place's.
fn labels_for(
    view: View,
    w: f64,
    h: f64,
    places: &[Place],
    marks: &[(f64, f64)],
    plates: &[[f64; 4]],
    max: usize,
) -> Vec<(usize, f64, f64, f64)> {
    let km = view.km_per_point(h);
    let mut order: Vec<usize> = (0..places.len())
        .filter(|&i| km < NAMED_UNDER[place_rank(&places[i].kind)])
        .collect();
    order.sort_by_key(|&i| (place_rank(&places[i].kind), i));
    let mut taken = plates.to_vec();
    let mut out = Vec::new();
    let ring = MARK as f64 / 2.0;
    for i in order {
        if out.len() >= max {
            break;
        }
        let p = &places[i];
        let at = s2cell::xyz_of_latlon(p.latlon[0], p.latlon[1]);
        let Some((x, y)) = view.project(at, w, h) else {
            continue;
        };
        let text = LABEL_LETTER * p.name.chars().count() as f64;
        // The dot (5 points), the gap, the name; a few points of air round it.
        let rect = |gap: f64| {
            [
                x - 2.5 - LABEL_PAD as f64 - 2.0,
                x + 2.5 + gap + text + LABEL_PAD as f64 + 2.0,
                y - LABEL_HIGH / 2.0 - 1.0,
                y + LABEL_HIGH / 2.0 + 1.0,
            ]
        };
        let mut gap = LABEL_GAP;
        for &(mx, my) in marks {
            let r = rect(gap);
            let crosses =
                mx + ring > x + 2.5 && mx - ring < r[1] && my + ring > r[2] && my - ring < r[3];
            if crosses {
                gap = gap.max(mx + ring + 3.0 - (x + 2.5));
            }
        }
        let r = rect(gap);
        if r[0] < 0.0 || r[1] > w || r[2] < 0.0 || r[3] > h {
            continue;
        }
        if taken.iter().any(|t| over(&r, t)) {
            continue;
        }
        taken.push(r);
        out.push((i, x, y, gap));
    }
    out
}

/// The places' names and the areas' rings, put where their places are in the view.
#[allow(clippy::type_complexity)]
fn labels(
    globe: Res<Globe>,
    world: Res<GlobeWorld>,
    hud: HudCams,
    scale: Res<UiScale>,
    mut names: Query<(&PlaceLabel, &mut Node), Without<AreaMark>>,
    mut texts: Query<(&PlaceName, &mut Text)>,
    mut marks: Query<(&AreaMark, &mut Node), Without<PlaceLabel>>,
    mut pin: Query<&mut Node, (With<PinMark>, Without<PlaceLabel>, Without<AreaMark>)>,
    mut done: Local<Option<(View, [u32; 2], u64, Option<[f64; 3]>)>>,
) {
    if !globe.open {
        return;
    }
    let Some(size) = mark_points(&hud, &scale) else {
        return;
    };
    let (w, h) = (size.x as f64, size.y as f64);
    // The pin on the place chosen (it moves with a click, not only with the view).
    for mut node in &mut pin {
        match globe.pin.and_then(|p| globe.view.project(p, w, h)) {
            Some((x, y)) => {
                node.display = Display::Flex;
                node.left = Val::Px(x as f32 - PIN / 2.0);
                node.top = Val::Px(y as f32 - PIN / 2.0);
            }
            None => node.display = Display::None,
        }
    }
    let key = (
        globe.view,
        [size.x as u32, size.y as u32],
        crate::challenge_list::generation(),
        globe.car,
    );
    if *done == Some(key) && !world.is_changed() {
        return;
    }
    *done = Some(key);
    let rings: Vec<Option<(f64, f64)>> = world
        .areas
        .iter()
        // (Only the rings drawn: a name steps aside for no other.)
        .take(MARKS)
        .map(|a| {
            let at = s2cell::xyz_of_latlon(a.start[0], a.start[1]);
            globe.view.project(at, w, h)
        })
        .collect();
    // (The names keep clear of the challenges' rings and the car's mark as of the areas'.)
    let list = crate::challenge_list::list();
    let starts = challenge_rings(globe.view, w, h, &list, &|e| world.builds(e));
    let plates: Vec<_> = challenge_plates(globe.view, h, &list, &starts).into_iter().flatten().collect();
    let seen: Vec<(f64, f64)> = rings
        .iter()
        .flatten()
        .copied()
        .chain(starts.iter().map(|r| (r.1, r.2)))
        .chain(globe.car.and_then(|p| globe.view.project(p, w, h)))
        .collect();
    let shown = labels_for(globe.view, w, h, &world.places, &seen, &plates, LABELS);
    for (label, mut node) in &mut names {
        match shown.get(label.0) {
            Some(&(_, x, y, gap)) => {
                node.display = Display::Flex;
                node.column_gap = Val::Px(gap as f32);
                // (the dot, 5 points wide, on the place)
                node.left = Val::Px(x as f32 - 2.5 - LABEL_PAD);
                node.top = Val::Px((y - LABEL_HIGH / 2.0) as f32);
            }
            None => node.display = Display::None,
        }
    }
    for (name, mut text) in &mut texts {
        if let Some(&(i, _, _, _)) = shown.get(name.0) {
            let s = world.places[i].name.clone();
            if text.0 != s {
                text.0 = s;
            }
        }
    }
    for (mark, mut node) in &mut marks {
        let at = rings.get(mark.0).copied().flatten();
        match at {
            Some((x, y)) => {
                node.display = Display::Flex;
                node.left = Val::Px(x as f32 - MARK / 2.0);
                node.top = Val::Px(y as f32 - MARK / 2.0);
            }
            None => node.display = Display::None,
        }
    }
}

/// Which challenges have a ring: those whose course is built where a ring leads, the bricks
/// of the side shown (`GlobeWorld::builds`), whatever ground the car is on.
type Built<'a> = &'a dyn Fn(&crate::challenge_list::Entry) -> bool;

/// The rings of the challenges on the earth (`challenge_list::Entry::on_earth`) whose
/// course is `built` in a view `w` by `h` points: (the entry's index in the list, x, y of
/// the ring's middle, its start box), those on the near side of the earth and within the
/// view, in the list's order.
fn challenge_rings(
    view: View,
    w: f64,
    h: f64,
    list: &[crate::challenge_list::Entry],
    built: Built,
) -> Vec<(usize, f64, f64)> {
    let r = CHALLENGE_MARK as f64 / 2.0;
    list.iter()
        .enumerate()
        .filter(|(_, e)| e.on_earth() && built(e))
        .filter_map(|(i, e)| {
            let at = s2cell::xyz_of_latlon(e.start.at[0], e.start.at[1]);
            let (x, y) = view.project(at, w, h)?;
            (x > -r && x < w + r && y > -r && y < h + r).then_some((i, x, y))
        })
        .collect()
}

/// Where the name of each of `rings` stands (left, right, top, bottom), beside its ring, close in
/// (`CHALLENGE_NAMED_UNDER`); None: farther off, or it would lie over the name of one before it.
fn challenge_plates(view: View, h: f64, list: &[crate::challenge_list::Entry], rings: &[(usize, f64, f64)]) -> Vec<Option<[f64; 4]>> {
    let mut out: Vec<Option<[f64; 4]>> = Vec::new();
    for &(i, x, y) in rings.iter().take(CHALLENGES) {
        let left = x + CHALLENGE_MARK as f64 / 2.0 + 3.0;
        let wide = LABEL_LETTER * list[i].name.chars().count() as f64 + 2.0 * LABEL_PAD as f64;
        let r = [left, left + wide, y - LABEL_HIGH / 2.0, y + LABEL_HIGH / 2.0];
        let free = view.km_per_point(h) < CHALLENGE_NAMED_UNDER && !out.iter().flatten().any(|t| over(&r, t));
        out.push(free.then_some(r));
    }
    out
}

/// The challenge whose ring a click at `c` (points) is within, the nearest if several:
/// its index in the list.
fn challenge_at(
    view: View,
    w: f64,
    h: f64,
    list: &[crate::challenge_list::Entry],
    built: Built,
    c: (f64, f64),
) -> Option<usize> {
    let r = CHALLENGE_MARK as f64 / 2.0;
    // (Only the rings drawn: the first `CHALLENGES`.)
    challenge_rings(view, w, h, list, built)
        .into_iter()
        .take(CHALLENGES)
        .map(|(i, x, y)| (i, (x - c.0).hypot(y - c.1)))
        .filter(|&(_, d)| d <= r)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The challenges' rings at their start boxes, and their names beside them close in
/// (`CHALLENGE_NAMED_UNDER`).
#[allow(clippy::type_complexity)]
fn challenge_labels(
    globe: Res<Globe>,
    hud: HudCams,
    scale: Res<UiScale>,
    mut marks: Query<(&ChallengeMark, &mut Node), Without<ChallengeLabel>>,
    mut plates: Query<(&ChallengeLabel, &mut Node), Without<ChallengeMark>>,
    mut texts: Query<(&ChallengeName, &mut Text)>,
    world: Res<GlobeWorld>,
) {
    if !globe.open {
        return;
    }
    let Some(size) = mark_points(&hud, &scale) else {
        return;
    };
    let (w, h) = (size.x as f64, size.y as f64);
    let list = crate::challenge_list::list();
    let rings = challenge_rings(globe.view, w, h, &list, &|e| world.builds(e));
    let names = challenge_plates(globe.view, h, &list, &rings);
    let half = CHALLENGE_MARK / 2.0;
    for (mark, mut node) in &mut marks {
        match rings.get(mark.0) {
            Some(&(_, x, y)) => {
                node.display = Display::Flex;
                node.left = Val::Px(x as f32 - half);
                node.top = Val::Px(y as f32 - half);
            }
            None => node.display = Display::None,
        }
    }
    for (plate, mut node) in &mut plates {
        match names.get(plate.0).copied().flatten() {
            Some([left, _, top, _]) => {
                node.display = Display::Flex;
                node.left = Val::Px(left as f32);
                node.top = Val::Px(top as f32);
            }
            None => node.display = Display::None,
        }
    }
    for (name, mut text) in &mut texts {
        if let Some(&(i, _, _)) = rings.get(name.0) {
            // (As the drawer and the run's card write it, in `accented_font`.)
            let s = list[i].name.clone();
            if text.0 != s {
                text.0 = s;
            }
        }
    }
}

/// What a place is, for the readout: its latitude and longitude, its tile's token, and
/// whether the tile is in the cloud, on disk, or not there.
pub fn describe(tiles: &GlobeTiles, p: [f64; 3]) -> String {
    let [lat, lon] = s2cell::latlon_of_xyz(p);
    let tile = Cell::of_xyz(p, TILE);
    let state = if tiles.disk.contains(&tile) {
        "on this disk"
    } else if tiles.cloud.contains(&tile) {
        "in the cloud"
    } else {
        "no brick here"
    };
    // (no degree sign: the HUD's font has none)
    format!(
        "{} {:.4}  {} {:.4}    brick {}    {state}",
        if lat >= 0.0 { "N" } else { "S" },
        lat.abs(),
        if lon >= 0.0 { "E" } else { "W" },
        lon.abs(),
        tile.token()
    )
}

/// The line at the bottom: the place under the pointer (in a screenshot run, with no
/// pointer: the place under the camera); under it the place chosen and what Enter does.
fn readout(
    globe: Res<Globe>,
    tiles: Res<GlobeTiles>,
    hud: HudCams,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
    touch: Res<crate::touch_view::TouchMode>,
    mut text: Query<&mut Text, With<Readout>>,
) {
    if !globe.open {
        return;
    }
    let (Some(size), Ok(mut text)) = (view_points(&hud), text.single_mut()) else {
        return;
    };
    let (w, h) = (size.x as f64, size.y as f64);
    let pointer = match offscreen {
        Some(_) => None,
        // (the crosshair's place)
        None if globe.aim => None,
        None => window.single().ok().and_then(|w| w.cursor_position()),
    };
    let hit = match pointer {
        Some(c) => globe.view.pick(c.x as f64, c.y as f64, w, h),
        None => Some(globe.view.middle()),
    };
    let mut line = match hit {
        Some(p) => format!("{}    {:.0} km up", describe(&tiles, p), globe.view.height),
        None => format!("{:.0} km up", globe.view.height),
    };
    // The place chosen, and what Enter does there.
    match (&globe.said, globe.pin) {
        _ if matches!(globe.shot, Some(Shot::Dive { .. })) => {}
        (Some(said), _) => line = format!("{line}\n{said}"),
        (None, _) if !globe.loaded => line = format!("{line}\nreading the bricks..."),
        (None, Some(p)) => {
            let what = match can_drive_to(&tiles, p) {
                // (a touch screen has the plate)
                Ok(()) if touch.enabled => String::new(),
                Ok(()) if globe.aim => String::new(),
                Ok(()) => format!("{}: drive there", fixed_first(Function::GlobeDrive)),
                Err(why) => why.to_string(),
            };
            // (A challenge's box: its name first.)
            let name = globe.challenge.as_ref().and_then(|id| {
                crate::challenge_list::list()
                    .iter()
                    .find(|e| &e.id == id)
                    .map(|e| format!("{}, its start box    ", e.name))
            });
            line = format!(
                "{line}\nchosen: {}{}    {what}",
                name.unwrap_or_default(),
                describe(&tiles, p)
            );
        }
        (None, None) => {}
    }
    if let Some((words, _)) = &globe.copied {
        line = format!("{line}\n{words}");
    }
    if text.0 != line {
        text.0 = line;
    }
}

/// The mark on the car, put where the car is in the view.
fn car_mark(globe: Res<Globe>, hud: HudCams, scale: Res<UiScale>, mut mark: Query<&mut Node, With<CarMark>>) {
    let (true, Some(size)) = (globe.open, mark_points(&hud, &scale)) else {
        return;
    };
    let at = globe.car.and_then(|p| globe.view.project(p, size.x as f64, size.y as f64));
    for mut node in &mut mark {
        match at {
            Some((x, y)) => {
                node.display = Display::Flex;
                node.left = Val::Px(x as f32 - CAR_MARK / 2.0);
                node.top = Val::Px(y as f32 - CAR_MARK / 2.0);
            }
            None => node.display = Display::None,
        }
    }
}

/// A place as it is copied: latitude and longitude [deg], six decimals (a tenth of a metre).
fn copy_text(p: [f64; 3]) -> String {
    let [lat, lon] = s2cell::latlon_of_xyz(p);
    format!("{lat:.6}, {lon:.6}")
}

/// What the copy key copies: the place chosen, else the car's; and which of them it is.
fn to_copy(globe: &Globe) -> Option<(String, &'static str)> {
    let chosen = globe.pin.map(|p| (p, "the place chosen"));
    let (p, which) = chosen.or(globe.car.map(|p| (p, "the car's place")))?;
    Some((copy_text(p), which))
}

/// The copy key: the place chosen, or with none chosen the car's, to the clipboard, and a
/// line that says so for a while. (The key is not the panels' while the globe is open,
/// `egui_copy`, and their toasts are not seen.) Not while notes are typed on the globe.
fn copy_place(
    mut globe: ResMut<Globe>,
    keys: Res<ButtonInput<KeyCode>>,
    notes: Res<crate::notes::NoteMode>,
    time: Res<Time<Real>>,
    clipboard: Option<ResMut<bevy::clipboard::Clipboard>>,
) {
    let now = time.elapsed_secs_f64();
    globe.copied.take_if(|c| now >= c.1);
    if !globe.open || notes.holds() || !crate::controls::keymap::Platform::here().copy_pressed(&keys) {
        return;
    }
    let Some((text, which)) = to_copy(&globe) else {
        return;
    };
    // (On iOS Bevy's clipboard stays inside the app: not reported as copied.)
    let took = clipboard.is_some_and(|mut c| c.set_text(text.clone()).is_ok()) && !cfg!(target_os = "ios");
    globe.copied = Some((copy_words(took, &text, which), now + COPIED_S));
}

fn copy_words(took: bool, text: &str, which: &str) -> String {
    match took {
        true => format!("copied: {text} ({which})"),
        false => format!("could not copy {text} ({which}): the clipboard refused it"),
    }
}

/// Shown while a controller is in use.
fn crosshair(globe: Res<Globe>, mut node: Query<&mut Node, With<Crosshair>>) {
    let want = if globe.aim { Display::Flex } else { Display::None };
    for mut n in &mut node {
        if n.display != want {
            n.display = want;
        }
    }
}

/// The look's plate, clicked: the other look, kept for the next run; and the earth's own colours in the look shown.
fn change_look(
    mut globe: ResMut<Globe>,
    look: Option<Res<OverlayLook>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    jump: Res<crate::globe_jump::Jump>,
    mut shown: Local<bool>,
) {
    // (not on the way to a place, as the switch)
    let still = globe.shot.is_none() && !jump.pending();
    if globe.open && still && globe.tap == Some(Tap::On(Plate::Look)) {
        globe.dark = !globe.dark;
        // (a test leaves the player's settings alone)
        if !cfg!(test) {
            map::keep_dark(globe.dark);
        }
    }
    let Some(look) = look.filter(|_| *shown != globe.dark) else { return };
    *shown = globe.dark;
    globe.drawn = None;
    let ink = map::Ink::of(globe.dark);
    let rgb = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]);
    for (h, c) in look.earth.iter().zip([rgb(ink.sea), rgb(ink.land), rgb(ink.sea), rgb(ink.land), ink.coast]) {
        if let Some(mut m) = materials.get_mut(h) {
            m.base_color = c;
        }
    }
}

/// The words of the switch and of the look: the side and the look shown are lit.
fn switch_look(globe: Res<Globe>, mut words: Query<(Option<&SideWord>, Option<&LookWord>, &mut BackgroundColor, &mut TextColor), Or<(With<SideWord>, With<LookWord>)>>) {
    for (side, dark, mut back, mut ink) in &mut words {
        let lit = side.is_some_and(|s| s.0 == globe.side) || dark.is_some_and(|d| d.0 == globe.dark);
        let (b, i) = match lit {
            true => (Color::srgb(LAND[0], LAND[1], LAND[2]), Color::srgb(INK[0], INK[1], INK[2])),
            false => (Color::NONE, Color::srgb(0.86, 0.89, 0.93)),
        };
        back.set_if_neq(BackgroundColor(b));
        ink.set_if_neq(TextColor(i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click on the look's plate, and on nothing else, changes the look, and the earth's colours with it.
    #[test]
    fn the_plate_changes_the_look() {
        let mut app = App::new();
        app.insert_resource(Globe::for_tests()).init_resource::<Assets<StandardMaterial>>().init_resource::<crate::globe_jump::Jump>().add_systems(Update, change_look);
        let earth: [_; 5] = std::array::from_fn(|_| app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(layer(Color::WHITE, 0.0)));
        let sea = earth[0].clone();
        app.insert_resource(OverlayLook { earth, cells: Handle::default(), lines: Handle::default() });
        let mut tapped = |tap| {
            app.world_mut().resource_mut::<Globe>().tap = tap;
            app.update();
            let c = app.world().resource::<Assets<StandardMaterial>>().get(&sea).unwrap().base_color;
            (app.world().resource::<Globe>().dark, c)
        };
        let of = |dark| {
            let c = map::Ink::of(dark).sea;
            (dark, Color::srgb(c[0], c[1], c[2]))
        };
        assert!(!tapped(None).0);
        assert_eq!(tapped(Some(Tap::On(Plate::Look))), of(true));
        assert_eq!(tapped(None), of(true));
        assert_eq!(tapped(Some(Tap::On(Plate::Source))), of(true));
        assert_eq!(tapped(Some(Tap::On(Plate::Look))), of(false));
    }

    #[test]
    fn view_values() {
        assert_eq!(
            View::parse("45.885, 10.842, 12"),
            Ok(View {
                lat: 45.885,
                lon: 10.842,
                height: 12.0
            })
        );
        let v = View::parse("45.885,10.842,12").unwrap();
        assert_eq!(View::parse_option("45.885,10.842,12,jump"), Ok((v, true)));
        assert_eq!(View::parse_option("45.885,10.842,12"), Ok((v, false)));
        assert!(View::parse_option("45.885,10.842,jump").is_err());
        for bad in [
            "",
            "45,10",
            "45,10,x",
            "95,10,100",
            "45,200,100",
            "45,10,0.5",
            "45,10,90000",
        ] {
            assert!(View::parse(bad).is_err(), "{bad}");
        }
        // Past the 180th meridian the longitude comes round; the poles are not reached.
        let v = View {
            lat: 95.0,
            lon: 190.0,
            height: 1e9,
        }
        .clamped();
        assert_eq!((v.lat, v.lon, v.height), (89.5, -170.0, HEIGHT[1]));
    }

    /// A challenge on the earth whose course is built has its ring at its start box: a
    /// click on the ring picks it, one beside it does not, and a challenge on the lot has
    /// none; where no course is built none has, and the world the dive lands in builds it.
    #[test]
    fn a_click_on_a_challenge_s_ring_picks_it() {
        let list = crate::challenge_list::games();
        let coast = list.iter().position(|e| e.id == "coast").unwrap();
        let at = list[coast].start.at;
        let v = View {
            lat: at[0],
            lon: at[1],
            height: 5.0,
        };
        let (w, h) = (1600.0, 900.0);
        let all: Built = &|_| true;
        let rings = challenge_rings(v, w, h, &list, all);
        assert_eq!(rings.len(), list.iter().filter(|e| e.on_earth()).count(), "the races alone lie on the earth: {rings:?}");
        assert_eq!(rings[0].0, coast);
        assert!((rings[0].1 - w / 2.0).abs() < 0.5 && (rings[0].2 - h / 2.0).abs() < 0.5);
        assert_eq!(
            challenge_at(v, w, h, &list, all, (w / 2.0 + 4.0, h / 2.0 - 4.0)),
            Some(coast)
        );
        // (two names that would lie on each other: the first alone; from far off none)
        let twice = [rings[0], rings[0]];
        let plates = |v: View, r: &[_]| challenge_plates(v, h, &list, r).iter().flatten().count();
        assert_eq!((plates(v, &twice), plates(View { height: 3000.0, ..v }, &twice)), (1, 0));
        let off = CHALLENGE_MARK as f64;
        assert_eq!(
            challenge_at(v, w, h, &list, all, (w / 2.0 + off, h / 2.0)),
            None
        );
        assert!(
            challenge_rings(v, w, h, &list, &|_| false).is_empty(),
            "no course built"
        );
        assert_eq!(
            challenge_at(v, w, h, &list, &|e| GlobeWorld::default().builds(e), (w / 2.0, h / 2.0)),
            None,
            "a side with no bricks, or one not read yet"
        );
        // The rings are the side's own: an area round the middle of the run holds all of it;
        // one round its start does not reach the finish, and the Busa's holds nothing of it.
        let area = |at: [f64; 2]| crate::world_store::tests::area_round("area", at);
        let side = |areas: &[crate::world_store::AreaFrame]| GlobeWorld { runs: crate::course_run::built_in(areas), ..default() };
        let (start, middle, busa) = (area(at), area([38.024, (at[1] + 14.020) / 2.0]), area([45.885, 10.842]));
        for (areas, ring) in [(vec![middle.clone()], true), (vec![busa.clone(), middle], true), (vec![start], false), (vec![busa], false), (vec![], false)] {
            assert_eq!(side(&areas).builds(&list[coast]), ring, "{areas:?}");
        }
    }

    /// Every mark is drawn on its place of the map, and a tap picks the ring it is drawn in,
    /// whatever the HUD's scale: on a touch screen it is not 1 (`touch_view::fit_hud`), and the
    /// names, the rings, the pin and the car's dot were drawn off their places, the farther
    /// from the top left corner the more, and slid over the map as it was dragged.
    #[test]
    fn the_marks_are_on_their_places_at_every_hud_scale() {
        use bevy::ecs::system::RunSystemOnce;
        // (the iPad Pro 11-inch, 1210 x 834 points, two pixels each)
        let size = Vec2::new(1210.0, 834.0);
        let (w, h) = (size.x as f64, size.y as f64);
        let list = crate::challenge_list::list();
        let coast = list.iter().find(|e| e.id == "coast").unwrap();
        let at = coast.start.at;
        // (the ring right of the middle and under it, the others round about)
        let view = View { lat: at[0] + 0.005, lon: at[1] - 0.012, height: 5.0 };
        let [town, area, pin, car] = [[0.008, 0.012], [-0.008, -0.012], [0.009, -0.01], [-0.001, 0.002]].map(|d| [view.lat + d[0], view.lon + d[1]]);
        let xyz = |p: [f64; 2]| s2cell::xyz_of_latlon(p[0], p[1]);
        let on_screen = |p: [f64; 2]| {
            let (x, y) = view.project(xyz(p), w, h).unwrap();
            Vec2::new(x as f32, y as f32)
        };
        for k in [1.0, crate::touch::hud_scale(true, size.y), 1.5] {
            let mut world = World::new();
            let mut globe = Globe::new(Some(view), false, Side::Local);
            (globe.open, globe.pin, globe.car) = (true, Some(xyz(pin)), Some(xyz(car)));
            world.insert_resource(globe);
            world.insert_resource(GlobeWorld {
                places: vec![Place { name: "Town".into(), kind: "town".into(), latlon: town, area: "area".into() }],
                areas: vec![Area { name: "area".into(), start: area }],
                runs: crate::challenge_list::place_of(coast).into_iter().collect(),
                ..default()
            });
            world.insert_resource(UiScale(k));
            let mut camera = Camera::default();
            camera.computed.target_info = Some(bevy::camera::RenderTargetInfo { physical_size: (2.0 * size).as_uvec2(), scale_factor: 2.0 });
            world.spawn((HudCamera, ViewId::FIRST, camera));
            let name = world.spawn((PlaceLabel(0), Node::default())).id();
            let ring = world.spawn((AreaMark(0), Node::default())).id();
            let gold = world.spawn((ChallengeMark(0), Node::default())).id();
            let plate = world.spawn((ChallengeLabel(0), Node::default())).id();
            let chosen = world.spawn((PinMark, Node::default())).id();
            let dot = world.spawn((CarMark, Node::default())).id();
            world.run_system_once(labels).unwrap();
            world.run_system_once(challenge_labels).unwrap();
            world.run_system_once(car_mark).unwrap();
            // Where a spot of a node is on the screen [points]: Bevy multiplies a node's figures by the HUD's scale.
            let drawn = |e: Entity, from_corner: Vec2| {
                let n = world.get::<Node>(e).unwrap();
                let (Val::Px(x), Val::Px(y)) = (n.left, n.top) else { panic!("not placed: {n:?}") };
                assert_eq!(n.display, Display::Flex);
                (Vec2::new(x, y) + from_corner) * k
            };
            for (what, is, place) in [
                ("a name's dot", drawn(name, Vec2::new(LABEL_PAD + 2.5, LABEL_HIGH as f32 / 2.0)), town),
                ("an area's ring", drawn(ring, Vec2::splat(MARK / 2.0)), area),
                ("a challenge's ring", drawn(gold, Vec2::splat(CHALLENGE_MARK / 2.0)), at),
                ("a challenge's name", drawn(plate, Vec2::new(-3.0 - CHALLENGE_MARK / 2.0, LABEL_HIGH as f32 / 2.0)), at),
                ("the pin", drawn(chosen, Vec2::splat(PIN / 2.0)), pin),
                ("the car's dot", drawn(dot, Vec2::splat(CAR_MARK / 2.0)), car),
            ] {
                let want = on_screen(place);
                assert!(is.distance(want) < 0.1, "{what} at {is}, its place at {want}, HUD scale {k}");
            }
            // A tap just inside the ring as it is drawn picks it, one just outside does not.
            world.init_resource::<Time<Real>>();
            world.init_resource::<ButtonInput<KeyCode>>();
            world.init_resource::<ButtonInput<MouseButton>>();
            world.init_resource::<AccumulatedMouseMotion>();
            world.init_resource::<AccumulatedMouseScroll>();
            world.init_resource::<Touches>();
            world.init_resource::<crate::globe_jump::Jump>();
            world.init_resource::<crate::notes::NoteMode>();
            world.init_resource::<Hands>();
            world.insert_resource(crate::wheel::WheelState::default());
            for (off, picked) in [(-0.3, true), (0.3, false)] {
                let tap = on_screen(at) + Vec2::new(CHALLENGE_MARK / 2.0 * k + off, 0.0);
                world.resource_mut::<Globe>().tap = Some(Tap::At(tap));
                world.run_system_once(control).unwrap();
                assert_eq!(world.resource::<Globe>().challenge.is_some(), picked, "{off} points off the ring's edge, HUD scale {k}");
            }
        }
    }

    #[test]
    fn the_middle_of_the_view_is_the_place_under_the_camera() {
        // The ray through the middle of the view meets the sphere under the camera; one
        // to its right meets it east of there, one above it north; from far away the
        // corners look past the earth.
        let v = View {
            lat: 45.885,
            lon: 10.842,
            height: 12.0,
        };
        let (w, h) = (1600.0, 900.0);
        let mid = v.pick(w / 2.0, h / 2.0, w, h).unwrap();
        assert!(g::angle(mid, v.middle()) < 1e-9);
        let [lat, lon] = s2cell::latlon_of_xyz(v.pick(w / 2.0 + 100.0, h / 2.0, w, h).unwrap());
        assert!(lon > v.lon && (lat - v.lat).abs() < 1e-3);
        let [lat, _] = s2cell::latlon_of_xyz(v.pick(w / 2.0, h / 2.0 - 100.0, w, h).unwrap());
        assert!(lat > v.lat);
        // 100 points are 100 times the kilometres a point covers.
        let east = v.pick(w / 2.0 + 100.0, h / 2.0, w, h).unwrap();
        let km = g::angle(east, v.middle()) * R;
        assert!((km - 100.0 * v.km_per_point(h)).abs() < 0.01 * km, "{km}");
        assert!(View::START.pick(0.0, 0.0, w, h).is_none());
        // A note's pixel, the same as latitude and longitude.
        let size = [w as u32, h as u32];
        let [lat, lon] = v.at([w / 2.0, h / 2.0], size).unwrap();
        assert!((lat - v.lat).abs() < 1e-6 && (lon - v.lon).abs() < 1e-6);
        assert!(View::START.at([0.0, 0.0], size).is_none());
        assert!(View::START.cap(w, h) < std::f64::consts::FRAC_PI_2);
        assert!((v.cap(w, h) * R - 100.0 * v.km_per_point(h) * (8.0f64.hypot(4.5))).abs() < 0.2);
    }

    /// A zoom step keeps the ground under the pointer there: at several places of the view and
    /// heights, near the earth's edge and near a pole too. Off the earth, or where the earth
    /// has shrunk from under the pointer, the place under the camera stays.
    #[test]
    fn a_zoom_keeps_the_ground_under_the_pointer() {
        let (w, h) = (1600.0, 900.0);
        let steps = [0.15f64, -0.15, 0.6, -0.6].map(f64::exp);
        let (mut held, mut edge, mut off, mut lost, mut pole) = (0, 0, 0, 0, 0);
        for (lat, lon) in [(38.04, 14.02), (45.9, 10.88), (-33.0, 179.9), (0.0, -179.9), (70.0, 25.0)] {
            for height in [1.6, 6.0, 40.0, 800.0, 6000.0, 20_000.0] {
                let v = View { lat, lon, height };
                // (the earth's edge in the view, from the middle [points])
                let rim = R / ((R + height).powi(2) - R * R).sqrt() / (FOV as f64 / 2.0).tan() * h / 2.0;
                let mut places = vec![(800.0, 450.0), (1100.0, 200.0), (30.0, 880.0), (1599.0, 1.0), (640.0, 700.0)];
                places.extend([(0.97, 0.0), (0.0, 0.97), (-0.68, -0.68), (1.03, 0.0)].map(|(x, y)| (800.0 + x * rim, 450.0 + y * rim)));
                for (x, y) in places.into_iter().filter(|p| (0.0..=w).contains(&p.0) && (0.0..=h).contains(&p.1)) {
                    for by in steps {
                        let to = v.zoomed(v.height * by, x, y, w, h);
                        assert_eq!(to.height, (height * by).clamp(HEIGHT[0], HEIGHT[1]));
                        let what = format!("{v:?} at {x:.0},{y:.0} by {by:.2} to {to:?}");
                        let same = View { height: to.height, ..v }.clamped();
                        match (v.pick(x, y, w, h), same.pick(x, y, w, h)) {
                            (Some(p), Some(_)) if to != same || (x, y) == (800.0, 450.0) => {
                                let q = to.pick(x, y, w, h).unwrap_or_else(|| panic!("{what}: no ground"));
                                // (in points on the screen, and on the ground a millionth of the height)
                                let (px, py) = to.project(p, w, h).unwrap_or_else(|| panic!("{what}: gone"));
                                assert!((px - x).hypot(py - y) < 1e-3, "{what}: at {px},{py}");
                                assert!(g::angle(p, q) * R < 1e-3 * height, "{what}: {} km off", g::angle(p, q) * R);
                                held += 1;
                                edge += ((x - 800.0).hypot(y - 450.0) > 0.9 * rim) as usize;
                            }
                            // (nearer a pole than it is to the camera's side, no view with
                            // north up has it there; past the pole, the camera would have
                            // to go over it)
                            (Some(p), Some(q)) => {
                                let side = dot(to_space(unit(q), 1.0), same.frame()[1]).abs();
                                let [plat, plon] = s2cell::latlon_of_xyz(p).map(f64::to_radians);
                                let past = (plon - lon.to_radians()).cos() < 0.0;
                                assert!(past || side > plat.cos(), "{what}: the middle stayed instead");
                                pole += 1;
                            }
                            (None, _) => {
                                assert!((to.lat - lat).abs() < 1e-9 && (to.lon - lon).abs() < 1e-9, "{what}");
                                off += 1;
                            }
                            (Some(_), None) => {
                                assert!((to.lat - lat).abs() < 1e-9 && (to.lon - lon).abs() < 1e-9, "{what}");
                                lost += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(held > 400 && edge > 20 && off > 10 && lost > 5 && pole < held / 20, "{held} {edge} {off} {lost} {pole}");
        // Closer and back again is where it was.
        let v = View { lat: 38.04, lon: 14.02, height: 40.0 };
        let back = v.zoomed(10.0, 1200.0, 300.0, w, h).zoomed(40.0, 1200.0, 300.0, w, h);
        assert!((back.lat - v.lat).abs() < 1e-9 && (back.lon - v.lon).abs() < 1e-9, "{back:?}");
        // Over a pole there may be no view with north up that has it there: the middle stays,
        // and never anything that is no place.
        for lat in [89.0, -89.4, 89.5] {
            for (x, y) in [(1200.0, 450.0), (800.0, 30.0), (100.0, 800.0)] {
                let to = View { lat, lon: 0.0, height: 900.0 }.zoomed(300.0, x, y, w, h);
                assert!(to.lat.is_finite() && to.lon.is_finite() && to.lat.abs() <= 89.5, "{to:?}");
            }
        }
    }

    /// The rows of the gamepad's map past their rest, and a bound wheel's buttons.
    #[test]
    fn a_controller_works_the_globe_by_its_functions() {
        use crate::controls::wheel_functions::Func;
        use crate::wheel::WheelInput;
        let still = WheelInput::default();
        let read = |pad: &Gamepad| Hands::read(Some(pad), &still);
        let mut pad = Gamepad::default();
        assert_eq!(read(&pad), Hands::default());
        pad.analog_mut().set(GamepadAxis::LeftStickX, 0.05);
        pad.analog_mut().set(GamepadButton::LeftTrigger2, 0.05);
        assert_eq!(read(&pad), Hands::default(), "a stick or a trigger at rest");
        pad.analog_mut().set(GamepadAxis::LeftStickX, -1.0);
        pad.analog_mut().set(GamepadButton::LeftTrigger2, 1.0);
        pad.digital_mut().press(GamepadButton::DPadUp);
        pad.digital_mut().press(GamepadButton::South);
        let want = Hands { turn: [-1.0, 1.0], closer: -1.0, drive: true, back: false };
        assert_eq!(read(&pad), want);
        pad.analog_mut().set(GamepadAxis::LeftStickX, 0.5);
        let half = read(&pad).turn[0];
        assert!((0.3..0.5).contains(&half), "half a push turns slower: {half}");
        let mut wheel = WheelInput::default();
        for f in [Func::GlobePanSouth, Func::GlobeIn, Func::Back] {
            wheel.held[f.idx()] = true;
            wheel.pressed[f.idx()] = true;
        }
        let want = Hands { turn: [0.0, -1.0], closer: 1.0, drive: false, back: true };
        assert_eq!(Hands::read(None, &wheel), want);
        // A wheel's d-pad, not bound.
        let mut w = crate::wheel::WheelState::default();
        let e = Entity::from_raw_u32(901).unwrap();
        w.connect(e, "W", None, None);
        let steer = crate::wheel::Source::Axis(GamepadAxis::LeftStickX);
        w.bind(e, Func::Steer, crate::wheel::Binding::new(steer, 0.0, 1.0, Func::Steer), 0.0);
        w.raw(e, crate::wheel::Source::Button(GamepadButton::DPadLeft), 1.0, 0.0);
        let want = Hands { turn: [-1.0, 0.0], ..Hands::default() };
        assert_eq!(Hands::read(None, &w.poll()), want);
    }

    #[test]
    fn what_is_shown_at_each_height() {
        let h = 900.0;
        let at = |height: f64| {
            levels_for(
                View {
                    lat: 45.0,
                    lon: 10.0,
                    height,
                },
                h,
            )
        };
        // From far away: no tile lines, lit cells at directory level.
        let (s, cells) = at(20_000.0);
        assert_eq!((s[1], s[2], s[3], cells), (0.0, 0.0, 0.0, 5));
        // Over the Busa at 12 km: every level's lines, lit cells are the tiles.
        let (s, cells) = at(12.0);
        assert!(s.iter().all(|&x| x == 1.0), "{s:?}");
        assert_eq!(cells, 13);
        // In between the levels come in one after the other.
        let (s, cells) = at(600.0);
        assert!(s[0] == 1.0 && s[1] > 0.0 && s[3] == 0.0, "{s:?}");
        assert!((9..=11).contains(&cells));
    }

    #[test]
    fn lit_cells_share_out_cloud_and_disk() {
        // (104 tiles of one level-9 cell, round the Busa)
        let cloud: BTreeSet<Cell> = Cell::of_latlon(45.885, 10.842, 9).children(4).take(104).collect();
        let disk: BTreeSet<Cell> = cloud.iter().copied().take(26).collect();
        let tiles = GlobeTiles {
            cloud,
            disk,
            ..default()
        };
        let middle = s2cell::xyz_of_latlon(45.885, 10.842);
        // At tile level each cell is all or nothing; at far level one cell, a quarter on
        // disk; a view on the other side of the earth has none.
        let near = lit_cells(&tiles, 13, middle, 0.01);
        assert_eq!(near.len(), 104);
        assert_eq!(near.iter().filter(|x| x.1 == 1.0).count(), 26);
        assert!(near.iter().all(|x| x.1 == 0.0 || x.1 == 1.0));
        let far = lit_cells(&tiles, 9, middle, 0.5);
        assert_eq!(far.len(), 1);
        assert_eq!(far[0].1, 0.25);
        assert!(lit_cells(&tiles, 9, [-middle[0], -middle[1], -middle[2]], 0.5).is_empty());
    }

    #[test]
    fn a_place_is_where_the_ray_through_it_points() {
        // A point of the view picked and put back is the same point, near and far; a
        // place on the other side of the earth is nowhere.
        let (w, h) = (1600.0, 900.0);
        for v in [
            View::START,
            View {
                lat: 45.885,
                lon: 10.842,
                height: 12.0,
            },
            View {
                lat: -70.0,
                lon: 170.0,
                height: 900.0,
            },
        ] {
            for (x, y) in [
                (800.0, 450.0),
                (700.0, 300.0),
                (1000.0, 520.0),
                (640.0, 640.0),
            ] {
                let p = v.pick(x, y, w, h).unwrap();
                let (px, py) = v.project(p, w, h).unwrap();
                assert!(
                    (px - x).abs() < 1e-3 && (py - y).abs() < 1e-3,
                    "{v:?}: {x}, {y} came back as {px}, {py}"
                );
            }
            let m = v.middle();
            assert!(v.project([-m[0], -m[1], -m[2]], w, h).is_none());
        }
        // From far away a place just past the earth's edge is hidden, though in front of
        // the camera; one just short of it is seen (along the meridian, where a degree of
        // latitude is a degree of arc).
        let edge = (R / (R + View::START.height)).acos().to_degrees();
        let at = |arc: f64| s2cell::xyz_of_latlon(View::START.lat - arc, View::START.lon);
        assert!(View::START.project(at(edge + 2.0), w, h).is_none());
        assert!(View::START.project(at(edge - 2.0), w, h).is_some());
    }

    #[test]
    fn places_are_named_by_kind_and_kept_apart() {
        let place = |name: &str, kind: &str, lat: f64, lon: f64| Place {
            name: name.into(),
            kind: kind.into(),
            latlon: [lat, lon],
            area: "busa".into(),
        };
        let places = vec![
            place("Hamlet", "hamlet", 45.895, 10.80),
            place("Village", "village", 45.90, 10.86),
            place("Town", "town", 45.885, 10.842),
            // (on the town: its name would lie over the town's)
            place("Under", "town", 45.8851, 10.8421),
            place("Far away", "town", -30.0, 150.0),
        ];
        let (w, h) = (1600.0, 900.0);
        let at = |height: f64| {
            let v = View {
                lat: 45.885,
                lon: 10.842,
                height,
            };
            labels_for(v, w, h, &places, &[], &[], LABELS)
                .into_iter()
                .map(|(i, _, _, _)| places[i].name.as_str())
                .collect::<Vec<_>>()
        };
        // From far: none. Coming down: the town, then the village, then the hamlet; the
        // town first in the list at every height, the name under it never.
        assert!(at(2000.0).is_empty());
        assert_eq!(at(300.0), ["Town"]);
        assert_eq!(at(50.0), ["Town", "Village"]);
        assert_eq!(at(12.0), ["Town", "Village", "Hamlet"]);
        // The town's dot is in the middle of the view; one name at most when asked.
        let v = View {
            lat: 45.885,
            lon: 10.842,
            height: 12.0,
        };
        let l = labels_for(v, w, h, &places, &[], &[], 1);
        assert_eq!(l.len(), 1);
        assert!((l[0].1 - 800.0).abs() < 1e-6 && (l[0].2 - 450.0).abs() < 1e-6);
        assert_eq!(l[0].3, LABEL_GAP);
        // An area's ring on the name's text: the text starts 3 points after the ring. One
        // above the name, or left of its dot, changes nothing.
        let l = labels_for(v, w, h, &places, &[(820.0, 455.0)], &[], 1);
        assert!(
            (800.0 + 2.5 + l[0].3 - (820.0 + 8.0 + 3.0)).abs() < 1e-9,
            "{}",
            l[0].3
        );
        for off in [(820.0, 420.0), (780.0, 450.0)] {
            assert_eq!(labels_for(v, w, h, &places, &[off], &[], 1)[0].3, LABEL_GAP);
        }
        // A challenge's name where the town's would be: the town is not named.
        assert!(labels_for(v, w, h, &places, &[], &[[790.0, 900.0, 440.0, 458.0]], 1).iter().all(|l| places[l.0].name != "Town"));
    }

    #[test]
    fn an_area_names_its_five_most_important_places() {
        let place = |name: &str, kind: &str, area: &str| Place {
            name: name.into(),
            kind: kind.into(),
            latlon: [45.9, 10.8],
            area: area.into(),
        };
        // The Busa's kinds, in the bake's order: two towns among hamlets and villages,
        // three places with entry signs; and another area with two places.
        let places = vec![
            place("Torbole", "city_limit", "busa"),
            place("Alboletta", "hamlet", "busa"),
            place("Riva del Garda", "town", "busa"),
            place("Varone", "village", "busa"),
            place("S. Giorgio", "city_limit", "busa"),
            place("Nago", "city_limit", "busa"),
            place("Arco", "town", "busa"),
            place("Bolognano", "village", "busa"),
            place("Castel di Tusa", "village", "tusa"),
            place("Milianni", "hamlet", "tusa"),
        ];
        let names: Vec<String> = important(places, NAMED)
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(
            names,
            [
                "Riva del Garda",
                "Arco",
                "Torbole",
                "S. Giorgio",
                "Nago",
                "Castel di Tusa",
                "Milianni"
            ]
        );
    }

    #[test]
    fn the_dive_comes_down_at_its_rate_and_slides_over_its_target() {
        // From 14 km over Riva to the dive's end over a place 500 m north-east: the height
        // shrinks 9 times a second until it is there, never past it; the camera is within
        // 2 m of the target after 2 s.
        let target = [45.8885, 10.8465];
        let mut v = View {
            lat: 45.885,
            lon: 10.842,
            height: 14.0,
        };
        let (mut t, mut reached): (f64, Option<f64>) = (0.0, None);
        let off = |v: View| {
            g::angle(v.middle(), s2cell::xyz_of_latlon(target[0], target[1])) * R * 1000.0
        };
        assert!(off(v) > 400.0);
        while t < 2.0 {
            let next = dive_step(v, target, 1.0 / 60.0);
            assert!(next.height <= v.height && next.height >= DIVE_TO);
            assert!(off(next) <= off(v));
            if next.height == DIVE_TO && reached.is_none() {
                reached = Some(t);
            }
            v = next;
            t += 1.0 / 60.0;
        }
        // ln(14 / 1.2) / 2.2 = 1.12 s.
        assert!((reached.unwrap() - 1.12).abs() < 0.03, "{reached:?}");
        assert!(off(v) < 2.0, "{} m off after 2 s", off(v));
        // From below the end's height it comes up to it; across the 180th meridian it
        // slides the short way.
        let low = dive_step(
            View {
                lat: 0.0,
                lon: 0.0,
                height: 0.5,
            },
            [0.0, 0.0],
            5.0,
        );
        assert_eq!(low.height, DIVE_TO);
        let over = dive_step(
            View {
                lat: 0.0,
                lon: 179.0,
                height: 5.0,
            },
            [0.0, -179.0],
            0.1,
        );
        assert!(over.lon > 179.0 || over.lon < -179.0, "{}", over.lon);
    }

    #[test]
    fn a_tile_is_driven_to_when_it_is_here_or_can_be_fetched() {
        let here = Cell::of_latlon(45.885, 10.842, TILE);
        let there = Cell::of_latlon(45.95, 10.90, TILE);
        let mut tiles = GlobeTiles {
            cloud: [here, there].into_iter().collect(),
            disk: [here].into_iter().collect(),
            ..default()
        };
        let at =
            |t: &GlobeTiles, lat: f64, lon: f64| can_drive_to(t, s2cell::xyz_of_latlon(lat, lon));
        // From a folder: only what is in it. From a download: every tile listed.
        assert_eq!(at(&tiles, 45.885, 10.842), Ok(()));
        assert!(at(&tiles, 45.95, 10.90)
            .unwrap_err()
            .contains("not in this folder"));
        assert!(at(&tiles, 41.9, 12.5).unwrap_err().contains("no tile"));
        tiles.fetches = true;
        assert_eq!(at(&tiles, 45.95, 10.90), Ok(()));
        assert!(at(&tiles, 41.9, 12.5).unwrap_err().contains("no tile"));
    }

    #[test]
    fn a_folder_without_bricks_lights_nothing() {
        let dir = std::env::temp_dir().join(format!("m7-globe-load-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (t, w, l, said) = load_world(&crate::globe_world::Folder(dir.clone()));
        std::fs::remove_dir_all(&dir).ok();
        assert!(t.cloud.is_empty() && t.disk.is_empty());
        assert!(w.places.is_empty() && w.areas.is_empty());
        assert!(said.contains("nothing could be read") && l.unread.len() == 1, "{said}");
    }

    /// The world read of `reader`, as `receive` hands it to the globe.
    fn shown(w: &mut World, reader: Result<Arc<dyn Reader>, String>) {
        use bevy::ecs::system::RunSystemOnce;
        w.run_system_once_with(
            |In(reader): In<Result<Arc<dyn Reader>, String>>,
             mut globe: ResMut<Globe>,
             mut source: ResMut<Source>,
             mut tiles: ResMut<GlobeTiles>,
             mut world: ResMut<GlobeWorld>| {
                globe.show(reader, &mut source, &mut tiles, &mut world);
            },
            reader,
        )
        .unwrap();
        let t0 = std::time::Instant::now();
        while !w.resource::<Globe>().loaded {
            assert!(t0.elapsed().as_secs() < 60, "the bricks were not read");
            w.run_system_once(receive).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn globe_world_of(side: Side) -> World {
        let mut w = World::new();
        w.insert_resource(Globe::new(Some(View::START), false, side));
        w.init_resource::<Source>();
        w.init_resource::<GlobeTiles>();
        w.init_resource::<GlobeWorld>();
        w
    }

    fn reader(source: crate::world_fetch::Source, cache: &std::path::Path) -> Arc<dyn Reader> {
        let f = crate::world_fetch::Fetcher::new(source, cache.to_path_buf(), u64::MAX);
        Arc::new(crate::globe_world::Fetched(Arc::new(f)))
    }

    /// The globe's camera sees nothing of the world: the ground, the sea and everything else
    /// spawned as a mesh, the painted skies and what the views draw are on other layers, the
    /// globe open or closed, on either side.
    #[test]
    fn the_globe_s_camera_sees_nothing_of_the_world() {
        use crate::views::{eye_layer, picture_layer, ViewsPlugin, FLAT_LAYER, MAX};
        let mut app = App::new();
        app.add_plugins(ViewsPlugin);
        let ground = app.world_mut().spawn(Mesh3d::default()).id();
        let globe = RenderLayers::layer(LAYER);
        let of_ground = app.world().get::<RenderLayers>(ground).unwrap();
        assert!(of_ground.intersects(&RenderLayers::layer(FLAT_LAYER)), "a mesh as the world's are spawned");
        assert!(!of_ground.intersects(&globe));
        for v in (0..MAX).map(ViewId) {
            assert!(!RenderLayers::from_layers(&[0, FLAT_LAYER, eye_layer(v), picture_layer(v)]).intersects(&globe));
        }
    }

    /// Two folders of bricks (the second stands in for the online ones) hold an area of the
    /// same name, the second's ground 20 m higher: the car stands on the ground of the
    /// side it was driven to from, and the world left open goes on reading its own folder.
    #[test]
    fn a_jump_lands_on_the_ground_of_the_side_shown() {
        use crate::globe_jump::{start, tests::{apart, standing}};
        use crate::landing::ROAD_REACH;
        use crate::world_folders::{town_at, write_areas};
        let base = crate::world_bricks::tests::scratch("sides");
        let at = [37.98, 14.23];
        let roots = [("local", 100), ("online", 120)].map(|(name, up)| {
            let root = base.join(name);
            write_areas([town_at(at, "South Town", up)], &root);
            root
        });
        let mut w = globe_world_of(Side::Local);
        let mut sim = crate::sim::Sim::new();
        let mut heights = Vec::new();
        let mut opened = Vec::new();
        for k in [0, 1, 0] {
            shown(&mut w, Ok(reader(crate::world_fetch::Source::Folder(roots[k].clone()), &base)));
            assert_eq!(w.resource::<Globe>().said, None);
            assert!(w.resource::<GlobeTiles>().disk.contains(&Cell::of_latlon(at[0], at[1], TILE)));
            let home = w.resource::<Source>().reader.as_ref().unwrap().home().unwrap();
            assert_eq!(home, roots[k]);
            start(&mut sim, &home, at).unwrap();
            assert!(apart(standing(&mut sim).unwrap(), at) < ROAD_REACH);
            let open = sim.world.clone().unwrap();
            assert_eq!(open.root, roots[k]);
            heights.push(sim.cars[0].car.cg_position().y);
            opened.push(open);
        }
        assert_eq!(opened[0].area, opened[1].area, "the same name in both");
        let higher = heights[1] - heights[0];
        assert!((higher - 20.0).abs() < 0.05, "{heights:?}");
        assert!((heights[2] - heights[0]).abs() < 0.05, "{heights:?}: the first side's again");
        // The world of the second side, still held, reads on from its own folder.
        let p = opened[1].frame.local_of(s2cell::xyz_of_latlon(at[0], at[1]));
        let far = [p[0] + 300.0, p[1]];
        let ground = |w: &crate::world_store::World| {
            let t0 = std::time::Instant::now();
            while !w.ready_near(far) {
                assert!(t0.elapsed().as_secs() < 60, "the ground was not read");
                w.pump(far, &mut w.layout());
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            m7_physics::terrain::Terrain::height(&*w.terrain, far[0], far[1])
        };
        let (a, b) = (ground(&opened[2]), ground(&opened[1]));
        assert!((b - a - 20.0).abs() < 0.05, "{a} and {b}");

        // Esc in the dive, the ground still being read: the car lands all the same; driven
        // off meanwhile, it is left where it is.
        use bevy::ecs::system::RunSystemOnce;
        w.init_resource::<Time<Real>>();
        for driven_off in [false, true] {
            let mut jump = crate::globe_jump::Jump::default();
            crate::globe_jump::ask(&mut sim, &mut jump, &roots[0], at, None, 0.0).unwrap();
            standing(&mut sim).unwrap();
            if driven_off {
                let c = sim.ground_place();
                sim.teleport_level(0, [c[0] + 40.0, c[1]], 0.0, f64::INFINITY);
            }
            let before = sim.ground_place();
            w.resource_mut::<Globe>().shot = Some(Shot::Dive { still: 0.0 });
            w.resource_mut::<Globe>().close();
            w.insert_resource(jump);
            w.insert_resource(crate::SimRes(sim));
            let t0 = std::time::Instant::now();
            while w.resource::<crate::globe_jump::Jump>().pending() {
                assert!(t0.elapsed().as_secs() < 60, "the jump did not end");
                w.run_system_once(crate::globe_jump::land).unwrap();
            }
            assert_eq!(w.resource::<crate::globe_jump::Jump>().landed.is_none(), driven_off);
            sim = w.remove_resource::<crate::SimRes>().unwrap().0;
            assert_eq!(sim.ground_place() == before, driven_off);
        }

        // To a start box: the car faces the run's way from the first, as when it has landed.
        let mut jump = crate::globe_jump::Jump::default();
        crate::globe_jump::ask(&mut sim, &mut jump, &roots[0], at, Some(90.0), 0.0).unwrap();
        let first = sim.cars[0].start_at.clone().unwrap();
        assert!(!first.1.contains(",0.000,free"), "{first:?}");
        standing(&mut sim).unwrap();
        w.insert_resource(jump);
        w.insert_resource(crate::SimRes(sim));
        let t0 = std::time::Instant::now();
        while w.resource::<crate::globe_jump::Jump>().pending() {
            assert!(t0.elapsed().as_secs() < 60, "the jump did not end");
            w.run_system_once(crate::globe_jump::land).unwrap();
        }
        assert_eq!(w.resource::<crate::SimRes>().0.cars[0].start_at.as_ref(), Some(&first));
        std::fs::remove_dir_all(base).ok();
    }

    /// The place chosen, on the globe itself: Esc while its ground is read calls the jump off
    /// and leaves no word of it, a side without bricks forgets Enter; then Enter once more, and
    /// the car is put down on ground drawn before the dive begins.
    #[test]
    fn enter_waits_esc_calls_it_off_and_the_dive_follows() {
        use crate::globe_ahead::Ahead;
        use crate::globe_jump::{tests::{apart, sim_in, standing, two_areas}, Jump};
        use crate::landing::ROAD_REACH;
        use bevy::ecs::system::RunSystemOnce;
        let base = crate::world_bricks::tests::scratch("enter-waits");
        let (root, [_, north]) = two_areas(&base);
        let local = || Ok(reader(crate::world_fetch::Source::Folder(root.clone()), &base));
        let mut w = globe_world_of(Side::Local);
        shown(&mut w, local());
        let mut sim = sim_in(&root);
        sim.set_start(0, "South Town").unwrap();
        standing(&mut sim).unwrap();
        let before = sim.ground_place();
        w.insert_resource(crate::SimRes(sim));
        w.init_resource::<Jump>();
        w.init_resource::<Ahead>();
        w.init_resource::<crate::notes::NoteMode>();
        w.init_resource::<Time<Real>>();
        w.init_resource::<ButtonInput<KeyCode>>();
        let said = |w: &World| w.resource::<Globe>().said.clone();
        let going = |w: &World| w.resource::<Ahead>().going();
        let step = |w: &mut World| w.run_system_once(drive_there).unwrap();

        w.resource_mut::<Globe>().go = true;
        w.resource_mut::<Globe>().aim = true;
        step(&mut w);
        assert_eq!(said(&w).as_deref(), Some("no ground under the crosshair"));
        w.resource_mut::<Globe>().pin = Some(s2cell::xyz_of_latlon(north[0], north[1]));
        w.resource_mut::<Globe>().said = None;
        step(&mut w);
        assert!(said(&w).is_none() && !going(&w), "chosen, and Enter not pressed");
        w.resource_mut::<Globe>().go = true;
        step(&mut w);
        assert!(going(&w) && said(&w).is_some_and(|s| s.starts_with("reading the ground")));
        // Esc, and the globe open again.
        w.resource_mut::<Globe>().close();
        step(&mut w);
        assert!(!going(&w) && said(&w).is_none());
        w.resource_mut::<Globe>().open = true;
        step(&mut w);
        assert!(!going(&w) && said(&w).is_none());
        // Another side, without bricks.
        w.resource_mut::<Globe>().go = true;
        step(&mut w);
        assert!(going(&w));
        shown(&mut w, Err("no bricks on this machine".into()));
        step(&mut w);
        assert!(!going(&w) && w.resource::<Globe>().shot.is_none());
        assert_eq!(w.resource::<crate::SimRes>().0.ground_place(), before, "the car moved");
        // Enter, and the dive.
        shown(&mut w, local());
        w.resource_mut::<Globe>().go = true;
        let t0 = std::time::Instant::now();
        let mut shots = Vec::new();
        while !matches!(w.resource::<Globe>().shot, Some(Shot::Dive { .. })) {
            assert!(t0.elapsed().as_secs() < 120, "no dive: {:?}", said(&w));
            step(&mut w);
            w.run_system_once(crate::globe_jump::land).unwrap();
            w.run_system_once(shot).unwrap();
            shots.push(w.resource::<Globe>().shot.is_some());
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!shots[0] && said(&w).is_none());
        let at = w.resource::<Jump>().landed.expect("landed before the dive");
        assert!(apart(at, north) < ROAD_REACH);
        std::fs::remove_dir_all(&base).ok();
    }

    /// A side with no bricks, and one whose address does not answer, show nothing and say so;
    /// the side before comes back whole.
    #[test]
    fn a_side_that_cannot_be_read_says_so() {
        let base = std::env::temp_dir().join(format!("m7-globe-sides-{}", std::process::id()));
        let mut w = globe_world_of(Side::Local);
        shown(&mut w, Err("no bricks on this machine".into()));
        assert_eq!(w.resource::<Globe>().said.as_deref(), Some("no bricks on this machine"));
        assert!(w.resource::<GlobeTiles>().cloud.is_empty() && w.resource::<Source>().reader.is_none());
        // (a port nothing listens on: bound, and let go again)
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        w.resource_mut::<Globe>().side = Side::Online;
        shown(&mut w, Ok(reader(crate::world_fetch::Source::Http(format!("http://127.0.0.1:{port}/{}", m7_scene::bricks::FOLDER)), &base)));
        assert_eq!(w.resource::<Globe>().said.as_deref(), Some("the online bricks could not be read"));
        assert!(w.resource::<GlobeTiles>().cloud.is_empty());
        std::fs::remove_dir_all(base).ok();
    }

    /// The globe's own key closes it, not G alone; nor while notes are taken.
    #[test]
    fn its_key_closes_it() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = globe_world_of(Side::Local);
        w.init_resource::<Ask>();
        w.init_resource::<ButtonInput<KeyCode>>();
        w.insert_resource(crate::wheel::WheelState::default());
        w.init_resource::<crate::notes::NoteMode>();
        w.insert_resource(crate::SimRes(crate::sim::Sim::new()));
        w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyG);
        w.run_system_once(toggle).unwrap();
        assert!(w.resource::<Globe>().open, "G alone");
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        w.resource_mut::<ButtonInput<KeyCode>>().press(crate::controls::keymap::cmd_keys()[0]);
        w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyG);
        w.run_system_once(toggle).unwrap();
        assert!(!w.resource::<Globe>().open);
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        w.insert_resource(Ask(true));
        w.run_system_once(toggle).unwrap();
        assert!(w.resource::<Globe>().open && *w.resource::<Ask>() == Ask(false));
    }

    /// Asked for, the globe opens over the car, near, with nothing chosen: in the world at the
    /// car's own place, wherever it was left; on the lot at the platform's place, as far from
    /// its middle as the car is. The copy key takes the car's place, and the chosen one once
    /// there is one, and says which.
    #[test]
    fn it_opens_over_the_car_and_copies_its_place() {
        use crate::globe_jump::tests::{apart, sim_in, standing, two_areas};
        use bevy::ecs::system::RunSystemOnce;
        let base = crate::world_bricks::tests::scratch("over-the-car");
        let (root, [south, _]) = two_areas(&base);
        let mut w = globe_world_of(Side::Local);
        w.init_resource::<Ask>();
        w.init_resource::<ButtonInput<KeyCode>>();
        w.init_resource::<Time<Real>>();
        w.insert_resource(crate::wheel::WheelState::default());
        w.init_resource::<crate::notes::NoteMode>();
        let mut sim = sim_in(&root);
        sim.set_start(0, "South Town").unwrap();
        let car = standing(&mut sim).unwrap();
        assert!(apart(car, south) < 1000.0);
        w.insert_resource(crate::SimRes(sim));
        let open = |w: &mut World| {
            w.resource_mut::<Globe>().close();
            w.insert_resource(Ask(true));
            w.run_system_once(toggle).unwrap();
            let g = w.resource::<Globe>();
            assert!(g.open && g.pin.is_none() && g.challenge.is_none());
            assert_eq!(g.view.height, CAR_HEIGHT);
            let (x, y) = g.view.project(g.car.unwrap(), 1600.0, 900.0).unwrap();
            assert!((x - 800.0).hypot(y - 450.0) < 0.01, "the car is not in the middle: {x}, {y}");
            [g.view.lat, g.view.lon]
        };
        // (as it was left: elsewhere, a place chosen)
        w.resource_mut::<Globe>().pin = Some(View::START.middle());
        w.resource_mut::<Globe>().challenge = Some("coast".into());
        w.resource_mut::<Globe>().jump_at_start = true;
        assert!(apart(open(&mut w), car) < 1.0);
        assert!(!w.resource::<Globe>().jump_at_start, "a jump to the car itself");

        // The copy key; C alone does nothing. (No clipboard here: a test leaves the player's
        // alone, and the line says it was not copied.)
        let copied = |w: &mut World, keys: &[KeyCode]| {
            w.resource_mut::<Globe>().copied = None;
            w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
            for &k in keys {
                w.resource_mut::<ButtonInput<KeyCode>>().press(k);
            }
            w.run_system_once(copy_place).unwrap();
            w.resource::<Globe>().copied.clone().map(|c| c.0)
        };
        let chord = [crate::controls::keymap::cmd_keys()[0], KeyCode::KeyC];
        assert_eq!(copied(&mut w, &chord[1..]), None);
        let said = copied(&mut w, &chord).unwrap();
        let (text, which) = to_copy(w.resource::<Globe>()).unwrap();
        assert!(said.starts_with("could not copy") && said.contains(&text), "{said}");
        assert_eq!(which, "the car's place");
        let back: Vec<f64> = text.split(", ").map(|x| x.parse().unwrap()).collect();
        assert!(apart([back[0], back[1]], car) < 1.0, "{text}");
        w.resource_mut::<Globe>().pin = Some(s2cell::xyz_of_latlon(-38.026285, 14.0270634));
        let of = |w: &World| to_copy(w.resource::<Globe>());
        assert_eq!(of(&w), Some(("-38.026285, 14.027063".into(), "the place chosen")));
        assert!(copied(&mut w, &chord).unwrap().contains("-38.026285, 14.027063 (the place chosen)"));
        assert_eq!(copy_words(true, "1.000000, 2.000000", "the car's place"), "copied: 1.000000, 2.000000 (the car's place)");
        // The line goes after its time.
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        w.run_system_once(copy_place).unwrap();
        assert!(w.resource::<Globe>().copied.is_some());
        w.resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_secs_f64(COPIED_S + 0.1));
        w.run_system_once(copy_place).unwrap();
        assert!(w.resource::<Globe>().copied.is_none());

        // The lot built in, where a set has the lot: the car as far from its middle as it is
        // in the set's own world. (In the run it is the first set that says it: the other
        // tests open sets too.)
        let mut sim = crate::sim::Sim::new();
        let p = sim.ground_place();
        for root in [crate::lot_brick::here(), crate::lot_brick::elsewhere()] {
            let (frame, q) = (crate::lot_brick::open(root).frame, crate::lot_brick::placement(root).to_frame(p));
            let at = car_place(&sim, None, || crate::about::of(root).lot).unwrap();
            assert!(apart(s2cell::latlon_of_xyz(at), s2cell::latlon_of_xyz(frame.xyz(q[0], q[1]))) < 0.01);
        }
        w.resource_mut::<crate::SimRes>().0 = crate::sim::Sim::new();
        let at = open(&mut w);
        assert!(apart(at, crate::about::lot().unwrap()) < 0.5 * crate::lot_brick::DECK_SIZE[0]);
        sim.teleport_level(0, [p[0] + 100.0, p[1]], 0.0, 0.0);
        w.resource_mut::<crate::SimRes>().0 = sim;
        let moved = apart(open(&mut w), at);
        assert!((moved - 100.0).abs() < 1.0, "{moved} m");
        // (no set, no place: it opens where it was left, with no mark)
        assert_eq!(car_place(&w.resource::<crate::SimRes>().0, None, || None), None);
        std::fs::remove_dir_all(&base).ok();
    }

    /// A click belongs to the globe or to a card, never to both: the globe open, the cards and
    /// the drawer are not drawn and hear no pointer, touch or key, so a click where one was is
    /// the globe's; notes taken on it have the click; the globe closed, the cards are back.
    #[test]
    fn a_click_is_the_globe_s_or_a_card_s() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy_egui::{EguiContextSettings, PrimaryEguiContext};
        let mut w = globe_world_of(Side::Local);
        w.insert_resource(crate::UiFlags { help: true, paused: false, autodrive: false, frozen: false, waiting: false });
        w.init_resource::<crate::notes::NoteMode>();
        w.init_resource::<crate::globe_jump::Jump>();
        w.init_resource::<ButtonInput<MouseButton>>();
        w.init_resource::<AccumulatedMouseMotion>();
        w.init_resource::<Touches>();
        let at = Vec2::new(800.0, 450.0);
        let mut window = Window::default();
        window.set_cursor_position(Some(at));
        w.spawn((window, bevy::window::PrimaryWindow));
        let cards = w.spawn((Camera::default(), EguiContextSettings::default(), PrimaryEguiContext)).id();
        // (whether the cards are drawn, whether they hear the pointer, touches and keys, and
        // what a click does on the globe; `taps` is one system, for what it keeps of a press)
        let taps = w.register_system(taps);
        let click = |w: &mut World| {
            w.run_system_once(apply_open).unwrap();
            for down in [true, false] {
                let mut b = w.resource_mut::<ButtonInput<MouseButton>>();
                b.clear();
                if down { b.press(MouseButton::Left) } else { b.release(MouseButton::Left) }
                w.run_system(taps).unwrap();
            }
            let i = &w.get::<EguiContextSettings>(cards).unwrap().input_system_settings;
            let hears = [
                i.run_write_window_pointer_moved_messages,
                i.run_write_pointer_button_messages,
                i.run_write_window_touch_messages_system,
                i.run_write_keyboard_input_messages_system,
            ];
            assert!(hears.iter().all(|h| *h == hears[0]), "{hears:?}");
            (w.get::<Camera>(cards).unwrap().is_active, hears[0], w.resource::<Globe>().tap)
        };
        assert_eq!(click(&mut w), (false, false, Some(Tap::At(at))));
        w.resource_mut::<crate::notes::NoteMode>().phase = crate::notes::Phase::Active;
        assert_eq!(click(&mut w), (true, true, None), "the notes'");
        w.resource_mut::<crate::notes::NoteMode>().phase = Default::default();
        assert_eq!(click(&mut w), (false, false, Some(Tap::At(at))));
        w.resource_mut::<Globe>().close();
        assert_eq!(click(&mut w), (true, true, None), "the card's");
    }

    /// One finger drags the ground, two zoom as they close or spread, and one lifted where it
    /// came down is a tap.
    #[test]
    fn fingers_drag_zoom_and_tap() {
        use bevy::input::touch::{touch_screen_input_system, TouchInput, TouchPhase};
        let mut app = App::new();
        app.add_message::<TouchInput>().init_resource::<Touches>().add_systems(Update, touch_screen_input_system);
        let mut pinched = false;
        let mut frame = |events: &[(u64, TouchPhase, f32, f32)]| {
            for &(id, phase, x, y) in events {
                app.world_mut().write_message(TouchInput { phase, position: Vec2::new(x, y), window: Entity::PLACEHOLDER, force: None, id });
            }
            app.update();
            let t = app.world().resource::<Touches>();
            (fingers(t), touched(t, &mut pinched))
        };
        use TouchPhase::*;
        assert_eq!(frame(&[(1, Started, 100.0, 100.0)]), ((Vec2::ZERO, None), None));
        assert_eq!(frame(&[(1, Ended, 100.0, 100.0)]), ((Vec2::ZERO, None), Some(Vec2::new(100.0, 100.0))));
        frame(&[(1, Started, 100.0, 100.0)]);
        assert_eq!(frame(&[(1, Moved, 130.0, 90.0)]).0, (Vec2::new(30.0, -10.0), None));
        assert_eq!(frame(&[(1, Ended, 130.0, 90.0)]).1, None, "a drag is no tap");
        frame(&[(1, Started, 100.0, 100.0), (2, Started, 200.0, 100.0)]);
        let ((by, height), _) = frame(&[(1, Moved, 50.0, 100.0), (2, Moved, 250.0, 100.0)]);
        assert_eq!((by, height), (Vec2::ZERO, Some((0.5, Vec2::new(150.0, 100.0)))), "spread to twice as far: half the height, about their middle");
        assert_eq!(frame(&[(1, Ended, 50.0, 100.0)]).1, None, "the other is still down");
        assert_eq!(frame(&[(2, Ended, 250.0, 100.0)]).1, None);
        // (zoomed round a finger that stays where it is)
        frame(&[(1, Started, 100.0, 100.0), (2, Started, 200.0, 100.0)]);
        frame(&[(2, Moved, 250.0, 100.0)]);
        frame(&[(2, Ended, 250.0, 100.0)]);
        assert_eq!(frame(&[(1, Ended, 100.0, 100.0)]).1, None, "the end of a zoom is no tap");
        frame(&[(1, Started, 100.0, 100.0)]);
        assert!(frame(&[(1, Ended, 100.0, 100.0)]).1.is_some(), "the next touch is");
    }

    /// Space and the plate read the other side; not during a jump's shot or notes. A side
    /// still being read when the globe is switched again does not show then, and is read once
    /// however often the globe is switched.
    #[test]
    fn space_and_the_plate_switch_sides() {
        use bevy::ecs::system::RunSystemOnce;
        use crate::globe_world::Folder;
        /// A folder of bricks that is read only once it is let go.
        struct Slow(Folder, Arc<Mutex<()>>, Arc<std::sync::atomic::AtomicUsize>);
        impl Reader for Slow {
            fn fetches(&self) -> bool {
                // (asked for once in a reading)
                self.2.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                drop(self.1.lock());
                false
            }
            fn home(&self) -> Option<std::path::PathBuf> {
                self.0.home()
            }
            fn name(&self) -> String {
                "slow".into()
            }
        }
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let base = crate::world_bricks::tests::scratch("switch");
        crate::world_folders::write_areas([crate::world_folders::town_at([37.98, 14.23], "South Town", 100)], &base);
        let mut w = globe_world_of(Side::Local);
        w.init_resource::<ButtonInput<KeyCode>>();
        w.init_resource::<crate::globe_jump::Jump>();
        w.init_resource::<crate::notes::NoteMode>();
        w.init_resource::<Left>();
        let readings = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (slow, folder, count) = (gate.clone(), base.clone(), readings.clone());
        w.insert_resource(Sides(Box::new(move |side| match side {
            Side::Local => Err("no bricks on this machine".into()),
            Side::Online => Ok(Arc::new(Slow(Folder(folder.clone()), slow.clone(), count.clone()))),
        })));
        w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
        w.resource_mut::<Globe>().shot = Some(Shot::Dive { still: 0.0 });
        w.run_system_once(switch_side).unwrap();
        assert_eq!(w.resource::<Globe>().side, Side::Local, "a jump's shot runs");
        w.resource_mut::<Globe>().shot = None;
        w.resource_mut::<crate::notes::NoteMode>().phase = crate::notes::Phase::Active;
        w.run_system_once(switch_side).unwrap();
        assert_eq!(w.resource::<Globe>().side, Side::Local, "notes are taken");
        w.resource_mut::<crate::notes::NoteMode>().phase = Default::default();
        w.run_system_once(switch_side).unwrap();
        assert!(w.resource::<Globe>().side == Side::Online && !w.resource::<Globe>().loaded);
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        w.run_system_once(switch_side).unwrap();
        assert_eq!(w.resource::<Globe>().side, Side::Online, "nothing asked");
        // Back by the plate while the online side is still being read.
        w.resource_mut::<Globe>().tap = Some(Tap::On(Plate::Source));
        w.run_system_once(switch_side).unwrap();
        drop(held);
        std::thread::sleep(std::time::Duration::from_millis(200));
        w.run_system_once(receive).unwrap();
        let globe = w.resource::<Globe>();
        assert!(globe.side == Side::Local && globe.loaded);
        assert_eq!(globe.said.as_deref(), Some("no bricks on this machine"));
        assert!(w.resource::<GlobeTiles>().cloud.is_empty(), "the other side's reading does not show here");
        // To the online side again: the same reading, taken in now; and from then on kept.
        for round in 0..3 {
            w.run_system_once(switch_side).unwrap();
            assert_eq!(w.resource::<Globe>().side, Side::Online);
            let t0 = std::time::Instant::now();
            while !w.resource::<Globe>().loaded {
                assert!(round == 0 && t0.elapsed().as_secs() < 60, "round {round}: read again");
                w.run_system_once(receive).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(!w.resource::<GlobeTiles>().cloud.is_empty() && w.resource::<Globe>().said.is_none());
            w.run_system_once(switch_side).unwrap();
            assert!(w.resource::<GlobeTiles>().cloud.is_empty() && w.resource::<Globe>().side == Side::Local);
        }
        assert_eq!(readings.load(std::sync::atomic::Ordering::Relaxed), 1);
        std::fs::remove_dir_all(base).ok();
    }

    /// A run on this machine's bricks, or with none, asks no host for anything: the scenes
    /// looked up and gone through, the world opened where there is one, the globe opened and
    /// read, a zip and a folder read. The first address asked for is the online bricks' index,
    /// once the switch is set to online; there is no other place a host is asked
    /// (`world_fetch`'s `call`, refused in the tests). In a process of its own: the list of
    /// the hosts asked is the process's.
    #[test]
    fn no_host_is_asked_before_the_switch_is_set_to_online() {
        use bevy::ecs::system::RunSystemOnce;
        const ALONE: &str = "M7_TEST_NO_HOST";
        if std::env::var_os(ALONE).is_none() {
            let mut run = std::process::Command::new(std::env::current_exe().unwrap());
            let this = "--exact globe::tests::no_host_is_asked_before_the_switch_is_set_to_online --nocapture";
            run.args(this.split(' '));
            run.env(ALONE, "1").env_remove("M7_GLOBE_SOURCE");
            if std::env::var("M7_WORLD").is_ok_and(|w| w.starts_with("http")) {
                run.env_remove("M7_WORLD");
            }
            let out = run.output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&out.stderr));
            return;
        }
        use crate::scene::SceneId;
        use crate::world_fetch::asked::hosts;
        assert_eq!(crate::world_fetch::own_side(), Side::Local, "M7_WORLD is a folder or a zip, or not set");
        let mut sim = crate::sim::Sim::new();
        for id in SceneId::ALL {
            if id.available() {
                sim.set_scene(id).unwrap();
            }
            sim.start_names();
            for _ in 0..30 {
                sim.advance(1.0 / 60.0, &Default::default());
            }
        }
        // Go to the coast run and the next-scene key, from the lot.
        let list = crate::challenge_list::list();
        let coast = list.iter().find(|e| e.on_earth()).expect("the coast run");
        for key in [false, true] {
            sim.set_scene(SceneId::Lot).unwrap();
            let mut runs = crate::course_run::Runs::for_tests();
            let said = if key {
                crate::input::next_scene(&mut sim, &runs, &mut Default::default()).map(|_| ())
            } else {
                crate::course_run::go(&mut runs, &mut sim, coast)
            };
            let want = if said.is_ok() { SceneId::World } else { SceneId::Lot };
            assert_eq!(sim.scene, want, "refused with nothing changed, or there: {said:?}");
            println!("{}: {said:?}, in {}", if key { "G" } else { "Go" }, sim.scene.label());
        }
        let mut w = globe_world_of(start_side());
        w.init_resource::<ButtonInput<KeyCode>>();
        w.init_resource::<crate::globe_jump::Jump>();
        w.init_resource::<crate::notes::NoteMode>();
        w.init_resource::<Left>();
        w.insert_resource(Sides(Box::new(crate::globe_world::reader_of)));
        w.run_system_once(first_read).unwrap();
        let wait = |w: &mut World| {
            let t0 = std::time::Instant::now();
            while !w.resource::<Globe>().loaded {
                assert!(t0.elapsed().as_secs() < 120, "the globe's reading");
                w.run_system_once(receive).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        wait(&mut w);
        assert_eq!(hosts(), Vec::<String>::new(), "a host asked in a local run");
        // The switch.
        w.resource_mut::<Globe>().tap = Some(Tap::On(Plate::Source));
        w.run_system_once(switch_side).unwrap();
        assert_eq!(w.resource::<Globe>().side, Side::Online);
        wait(&mut w);
        let asked = hosts();
        let index = format!("/{}/{}/{}", m7_scene::bricks::FOLDER, m7_open_format::FOLDER, m7_scene::object::INDEX);
        assert!(asked.first().is_some_and(|a| a.starts_with("https://") && a.ends_with(&index)), "{asked:?}");
        assert!(w.resource::<Globe>().said.is_some(), "the globe says they could not be read");
    }
}

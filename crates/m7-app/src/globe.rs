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
//! triangle is computed here), the lit tiles, the coast and the shores, the grid. All but
//! the sea are blended layers drawn in that order whatever their depth; the sea's depth
//! hides the far side of each.
//!
//! What exists comes from the world itself (`globe_world`: its directories, followed
//! down to the tiles), read in the background from this run's source: a baked folder, or
//! the bucket with its cache (`world_fetch`). The tiles listed, those on this disk, the
//! places' names and where each area starts. Close in, the places are named; a ring marks an area's start.
//! Without such a folder the list is a stand-in: the cells the world areas' windows cover
//! (`cloud_stand_in`).
//!
//! Close in, the tiles on this disk show the map: pictures of the world from straight
//! above, baked from its own objects (`globe_top`, `m7_scene::topview`).
//!
//! A click chooses a place (a pin); Enter drives there, in one camera move from the globe
//! down to the back of the car (`shot`, `globe_shot`): the world scene becomes the
//! scene and the car goes onto the nearest road (`globe_jump`). A tile that is not on this
//! disk is fetched first, when the source is a download.
//!
//! For now it opens with `--globe` only.

use crate::camera::HudCamera;
use crate::globe_shot::{DIVE_RATE, DIVE_TO, SLIDE_RATE};
use crate::globe_top::Tops;
use crate::globe_world::{Area, Listing, Place, Reader};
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

/// The earth's land and water (`cargo run -p m7-scene --example globe_pack`).
const EARTH: &[u8] = include_bytes!("../../m7-scene/globe/earth.m7globe");

/// The sphere's radius [km]: the earth's mean radius (IUGG: 6371.0088 km). One unit of
/// the globe's space is a kilometre.
const R: f64 = 6371.0;
/// The sea's sphere lies this far under the rest [km]: more than the land's flat
/// triangles dip (0.97 km for `globe::MAX_EDGE`) and its own facets only go lower.
const SEA_UNDER: f64 = 3.0;
/// The render layer of everything on the globe (the minimap's marker has 1).
const LAYER: usize = 2;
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
    /// The checksum each listed tile's object is named by (none in the stand-in).
    pub sums: std::collections::BTreeMap<Cell, u64>,
    /// Whether a tile that is not on this disk can be fetched (the source is a download).
    pub fetches: bool,
}

/// The tile level (the world scene's felt tiles).
pub const TILE: u8 = 13;

/// The stand-in for the cloud's list until the world's directory objects exist: the
/// tiles each world area's lidar window touches (`data/<area>/window.json`, a square of
/// UTM metres), found from points 100 m apart over it and 10 m apart along its edge.
pub fn cloud_stand_in() -> BTreeSet<Cell> {
    const WINDOWS: [&str; 1] = [include_str!("../../../data/busa/window.json")];
    let mut out = BTreeSet::new();
    for w in WINDOWS {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(w) else {
            continue;
        };
        let b: Vec<f64> = v["bbox"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_f64()).collect())
            .unwrap_or_default();
        // (the frame is ETRS89 / UTM: EPSG:258 and the zone)
        let zone = v["crs"]
            .as_str()
            .and_then(|c| c.strip_prefix("EPSG:258"))
            .and_then(|z| z.parse::<u32>().ok());
        let (Some(zone), &[e0, n0, e1, n1]) = (zone, &b[..]) else {
            continue;
        };
        let mut see = |e: f64, n: f64| {
            let [lat, lon] = m7_scene::geo::utm_to_latlon(e, n, zone);
            out.insert(Cell::of_latlon(lat, lon, TILE));
        };
        let steps = |a: f64, b: f64, d: f64| {
            let n = ((b - a) / d).ceil().max(1.0) as usize;
            (0..=n).map(move |i| a + (b - a) * i as f64 / n as f64)
        };
        for e in steps(e0, e1, 100.0) {
            for n in steps(n0, n1, 100.0) {
                see(e, n);
            }
        }
        for e in steps(e0, e1, 10.0) {
            see(e, n0);
            see(e, n1);
        }
        for n in steps(n0, n1, 10.0) {
            see(e0, n);
            see(e1, n);
        }
    }
    out
}

/// The tiles whose files are in a folder laid out as the world's bucket and the game's
/// cache are (`f1/13/<token>.<checksum>.m7t`), by their names: for a folder with tiles but
/// no directory (`m7-bake --cut-world` writes such a one), where nothing lists them.
pub fn tiles_in_folder(dir: &std::path::Path) -> BTreeSet<Cell> {
    let mut out = BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(dir.join("f1").join(TILE.to_string())) else {
        return out;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.ends_with(".m7t") {
            continue;
        }
        let token = name.split('.').next().unwrap_or("");
        if let Some(c) = Cell::from_token(token).filter(|c| c.level == TILE) {
            out.insert(c);
        }
    }
    out
}

/// The places and areas the globe knows (from the world's directories).
#[derive(Resource, Default, Clone)]
pub struct GlobeWorld {
    pub places: Vec<Place>,
    pub areas: Vec<Area>,
}

/// What exists, read through `reader`. With a directory: what the directories reach
/// (`globe_world::list`): every tile listed is in the cloud's colour, those on this disk in
/// the disk's. Without one: the stand-in, and the tiles' files of the folder by their
/// names. Also returned: the listing (for the pictures), and what was found in words.
pub fn load_world(reader: &dyn Reader) -> (GlobeTiles, GlobeWorld, Listing, String) {
    let l = crate::globe_world::list(reader);
    let unread = match l.unread.len() {
        0 => String::new(),
        n => format!(
            "; {n} not read (what is under them is not known), the first: {}",
            l.unread[0]
        ),
    };
    if !l.dirs.is_empty() {
        let said = format!(
            "{}: {} directories, {} tiles listed, {} of them on this disk, {} pictures from above, {} places, {} areas{unread}",
            reader.name(),
            l.dirs.len(),
            l.tiles.len(),
            l.on_disk.len(),
            l.pictures.len(),
            l.places.len(),
            l.areas.len(),
        );
        let tiles = GlobeTiles {
            cloud: l.tiles.keys().copied().collect(),
            disk: l.on_disk.clone(),
            sums: l.tiles.clone(),
            fetches: l.fetches,
        };
        let world = GlobeWorld {
            places: important(l.places.clone(), NAMED),
            areas: l.areas.clone(),
        };
        return (tiles, world, l, said);
    }
    let disk = reader
        .home()
        .map(|f| tiles_in_folder(&f))
        .unwrap_or_default();
    let mut cloud = cloud_stand_in();
    // (a tile on disk exists, whatever the list says)
    cloud.extend(disk.iter().copied());
    let said = format!(
        "{}: no directory; the stand-in's {} tiles, {} tiles' files there{unread}",
        reader.name(),
        cloud.len(),
        disk.len()
    );
    let tiles = GlobeTiles {
        cloud,
        disk,
        ..default()
    };
    (tiles, GlobeWorld::default(), l, said)
}

/// What the background reading of the world hands the globe when it is done.
type Loaded = (GlobeTiles, GlobeWorld, Listing, String);

/// The reading of the world under way (`receive` takes what it hands over), and the
/// reader, kept for the pictures and for asking what is on this disk.
#[derive(Resource)]
struct Source {
    reader: Arc<dyn Reader>,
    loading: Mutex<Option<std::sync::mpsc::Receiver<Loaded>>>,
}

/// The world as read in the background, taken in: the tiles, the places, the pictures.
fn receive(
    source: Res<Source>,
    mut globe: ResMut<Globe>,
    mut tiles: ResMut<GlobeTiles>,
    mut world: ResMut<GlobeWorld>,
    mut tops: ResMut<Tops>,
) {
    let mut loading = source.loading.lock().unwrap();
    let Some(got) = loading.as_ref().and_then(|r| r.try_recv().ok()) else {
        return;
    };
    *loading = None;
    let (t, w, listing, said) = got;
    info!("globe: {said}");
    *tiles = t;
    *world = w;
    *tops = Tops::new(source.reader.clone(), &listing);
    globe.loaded = true;
    globe.drawn = None;
    if crate::world_fetch::out_of_date() {
        globe.said = Some("no answer from the network: the world shown may be out of date".into());
    }
}

/// Which listed tiles are on this disk, asked again once a second while the globe is open:
/// a drive or a jump fetches tiles into the cache.
fn on_disk_now(
    source: Res<Source>,
    mut globe: ResMut<Globe>,
    mut tiles: ResMut<GlobeTiles>,
    time: Res<Time<Real>>,
    mut next: Local<f64>,
) {
    let now = time.elapsed_secs_f64();
    if !globe.open || !globe.loaded || now < *next || tiles.sums.is_empty() {
        return;
    }
    *next = now + 1.0;
    let disk: BTreeSet<Cell> = tiles
        .sums
        .iter()
        .filter(|(c, s)| source.reader.has(&crate::globe_world::tile_name(**c, **s)))
        .map(|(c, _)| *c)
        .collect();
    if disk != tiles.disk {
        tiles.disk = disk;
        globe.drawn = None;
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
    /// The globe's camera dives onto the place; `still`: seconds its height has been at
    /// the dive's end, waiting for the car's place or for the ground to be drawn.
    Dive { still: f64 },
    /// The game's camera comes down from above the car to where the player's camera is,
    /// the globe fading out over it; `t`: seconds so far, `rate0`: the rate the dive
    /// arrived with (0 after a wait).
    Descent { t: f64, rate0: f64 },
}

/// The dive waits this long at most for the ground to be drawn, then goes on [s].
const DRAW_WAIT: f64 = 6.0;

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
    /// `--globe ...,jump`: the place under the camera is to be driven to at once.
    jump_at_start: bool,
    /// The camera move of the jump under way.
    pub shot: Option<Shot>,
    /// Whether the world has been read (`receive`): before, nothing is known to exist.
    pub loaded: bool,
}

pub struct GlobePlugin {
    /// `--globe [LAT,LON,KM]`: open at the start, there.
    pub open: Option<View>,
    /// `--globe LAT,LON,KM,jump`: and driven to at once.
    pub jump: bool,
}

impl Plugin for GlobePlugin {
    fn build(&self, app: &mut App) {
        // The world is read on a thread of its own (of a download it is some seconds of
        // requests); until it is done the globe shows the earth alone.
        let reader: Arc<dyn Reader> = Arc::new(crate::globe_world::Run);
        let (give, loading) = std::sync::mpsc::channel::<Loaded>();
        let for_thread = reader.clone();
        std::thread::spawn(move || {
            let _ = give.send(load_world(&*for_thread));
        });
        app.insert_resource(GlobeTiles::default())
            .insert_resource(GlobeWorld::default())
            .insert_resource(Tops::default())
            .insert_resource(Source {
                reader,
                loading: Mutex::new(Some(loading)),
            })
            .insert_resource(Globe {
                open: self.open.is_some(),
                view: self.open.unwrap_or(View::START).clamped(),
                drawn: None,
                applied: None,
                was_frozen: false,
                pin: None,
                said: None,
                jump_at_start: self.jump,
                shot: None,
                loaded: false,
            })
            .init_resource::<crate::globe_jump::Jump>()
            .add_systems(Startup, setup)
            // After the game's input: it reads Esc as "quit" unless the game holds still,
            // so the Esc that closes the globe must not let the game go in the same frame
            // before the input has looked.
            .add_systems(
                Update,
                (
                    receive,
                    on_disk_now,
                    apply_open,
                    fit_image,
                    control,
                    drive_there,
                    shot,
                    place_camera,
                    overlay,
                    labels,
                    readout,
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
/// A place's name on the globe (one of a fixed number, used again as the view moves): the
/// node, and the text in it.
#[derive(Component)]
struct PlaceLabel(usize);
#[derive(Component)]
struct PlaceName(usize);
/// The ring at an area's start.
#[derive(Component)]
struct AreaMark(usize);
/// The pin on the place chosen.
#[derive(Component)]
struct PinMark;
const PIN: f32 = 14.0;
const PIN_INK: [f32; 3] = [0.78, 0.08, 0.20];
/// A press and release of the mouse that moved less than this is a click [points].
const CLICK_SLACK: f32 = 4.0;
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

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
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
                                font_size: LABEL_SIZE.into(),
                                ..default()
                            },
                            TextColor(ink),
                        ));
                    });
                }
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
            });
        });

    let earth = match g::Globe::read(EARTH) {
        Ok(e) => e,
        Err(e) => {
            warn!("{e}");
            g::Globe::default()
        }
    };
    let mut part = |mesh: Mesh, material: StandardMaterial| {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(material)),
            Transform::default(),
            RenderLayers::layer(LAYER),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    };
    let rgb = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]);
    // The sea: the one opaque part.
    part(
        Sphere::new((R - SEA_UNDER) as f32).mesh().uv(180, 90),
        StandardMaterial {
            base_color: rgb(SEA),
            unlit: true,
            fog_enabled: false,
            ..default()
        },
    );
    part(fill_mesh(&earth.land), layer(rgb(LAND), -6.0));
    part(fill_mesh(&earth.water), layer(rgb(SEA), -5.0));
    part(fill_mesh(&earth.islands), layer(rgb(LAND), -4.0));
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
    part(
        line_mesh(
            coast
                .iter()
                .map(|l| (&l[..], linear(COAST)))
                .chain(shore.iter().map(|l| (&l[..], linear(SHORE)))),
        ),
        layer(Color::WHITE, 0.0),
    );
    commands.insert_resource(OverlayLook {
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
    keys: Res<ButtonInput<KeyCode>>,
    mut flags: ResMut<crate::UiFlags>,
    mut cams: Query<&mut Camera, With<GlobeCamera>>,
    mut panels: Query<&mut Camera, (With<bevy_egui::PrimaryEguiContext>, Without<GlobeCamera>)>,
    mut root: Query<(&mut Node, &mut ImageNode), With<GlobeRoot>>,
    mut chrome: Query<&mut Visibility, With<Chrome>>,
) {
    if globe.open && keys.just_pressed(KeyCode::Escape) {
        globe.open = false;
        globe.shot = None;
    }
    if globe.applied == Some(globe.open) {
        return;
    }
    let open = globe.open;
    if open {
        globe.was_frozen = flags.frozen;
        flags.frozen = true;
        globe.drawn = None;
    } else if globe.applied.is_some() {
        flags.frozen = globe.was_frozen;
    }
    for mut c in &mut cams {
        c.is_active = open;
    }
    // (the drawer's tab and the panels are not part of the globe)
    for mut c in &mut panels {
        c.is_active = !open;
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
    hud: Query<&Camera, With<HudCamera>>,
    mut cam: Query<&mut Camera, (With<GlobeCamera>, Without<HudCamera>)>,
    mut images: ResMut<Assets<Image>>,
) {
    if !globe.open {
        return;
    }
    let Some(want) = hud.single().ok().and_then(|c| c.physical_target_size()) else {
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

/// The view's size in points (the HUD's).
fn view_points(hud: &Query<&Camera, With<HudCamera>>) -> Option<Vec2> {
    hud.single().ok().and_then(|c| c.logical_viewport_size())
}

/// Turning and zooming: drag with the mouse (the ground follows the pointer), the wheel
/// (or two fingers on a trackpad) zooms; the arrow keys turn, Page Up and Page Down zoom;
/// Home goes to an area's start. A click chooses a place (`drive_there`).
/// Not in a screenshot run, whose window may be under the pointer.
#[allow(clippy::too_many_arguments)]
fn control(
    mut globe: ResMut<Globe>,
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    hud: Query<&Camera, With<HudCamera>>,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
    world: Res<GlobeWorld>,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    jump: Res<crate::globe_jump::Jump>,
    mut next_area: Local<usize>,
    mut dragged: Local<Option<f32>>,
) {
    // (during a jump's shot the camera is the shot's)
    if !globe.open || offscreen.is_some() || globe.shot.is_some() {
        return;
    }
    let Some(size) = view_points(&hud) else {
        return;
    };
    // A click (a press and release that did not drag) chooses the place under it.
    if buttons.just_pressed(MouseButton::Left) {
        *dragged = Some(0.0);
    }
    if let Some(d) = dragged.as_mut() {
        *d += motion.delta.length();
    }
    if buttons.just_released(MouseButton::Left) {
        let still = dragged.take().is_some_and(|d| d < CLICK_SLACK);
        let at = window.single().ok().and_then(|w| w.cursor_position());
        if let (true, Some(c), false) = (still, at, jump.pending()) {
            let (w, h) = (size.x as f64, size.y as f64);
            globe.pin = globe.view.pick(c.x as f64, c.y as f64, w, h);
            globe.said = None;
        }
    }
    // Home: over the start of an area, the next one at each press.
    if keys.just_pressed(KeyCode::Home) && !world.areas.is_empty() {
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
    let key = |k: KeyCode| keys.pressed(k) as i32 as f64;
    let pace = 500.0 * time.delta_secs_f64();
    dx += pace * (key(KeyCode::ArrowRight) - key(KeyCode::ArrowLeft));
    dy += pace * (key(KeyCode::ArrowUp) - key(KeyCode::ArrowDown));
    v.lon += dx * deg / v.lat.to_radians().cos().max(0.05);
    v.lat += dy * deg;
    let mut zoom = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y as f64,
        MouseScrollUnit::Pixel => scroll.delta.y as f64 / 40.0,
    };
    zoom += 6.0 * time.delta_secs_f64() * (key(KeyCode::PageUp) - key(KeyCode::PageDown));
    v.height *= (-0.15 * zoom).exp();
    let v = v.clamped();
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

/// Enter: drive to the place chosen (`globe_jump::ask`; the globe closes when the car is
/// on its road). With `--globe ...,jump`: the place under the camera, at the first frame.
fn drive_there(
    mut globe: ResMut<Globe>,
    keys: Res<ButtonInput<KeyCode>>,
    tiles: Res<GlobeTiles>,
    mut sim: ResMut<crate::SimRes>,
    mut jump: ResMut<crate::globe_jump::Jump>,
    time: Res<Time<Real>>,
) {
    // (a jump asked for at the start waits until the world has been read)
    if !globe.open || jump.pending() || (globe.jump_at_start && !globe.loaded) {
        return;
    }
    if std::mem::take(&mut globe.jump_at_start) {
        globe.pin = Some(globe.view.middle());
    } else if !(keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter)) {
        return;
    }
    let Some(p) = globe.pin else {
        globe.said = Some("click a place first".into());
        return;
    };
    let done = can_drive_to(&tiles, p)
        .map_err(String::from)
        .and_then(|()| {
            let latlon = s2cell::latlon_of_xyz(p);
            crate::globe_jump::ask(&mut sim.0, &mut jump, latlon, time.elapsed_secs_f64())
        });
    match done {
        // (the globe stays open, and the game still, until the shot has come down to the
        // car: `shot`)
        Ok(()) => {
            let on_disk = tiles.disk.contains(&Cell::of_xyz(p, TILE));
            globe.said = Some(
                match on_disk {
                    true => "reading the ground there...",
                    false => "fetching the ground there...",
                }
                .into(),
            );
            globe.shot = Some(Shot::Dive { still: 0.0 });
        }
        Err(e) => {
            warn!("globe: {e}");
            globe.said = Some(e);
        }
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
        Shot::Dive { still } => {
            // Over the car's place once it is known, over the place chosen until then.
            let Some(target) = jump.landed.or(globe.pin.map(s2cell::latlon_of_xyz)) else {
                globe.shot = None;
                return;
            };
            if !jump.pending() && jump.landed.is_none() {
                // (the jump was given up: `globe_jump::land` has said why)
                globe.shot = None;
                return;
            }
            let mut v = dive_step(globe.view, target, dt);
            let to = s2cell::xyz_of_latlon(target[0], target[1]);
            let there = v.height == DIVE_TO && g::angle(v.middle(), to) * R * 1000.0 < 2.0;
            // The game holds still, so nobody else asks the store for the car's ground.
            if let (Some(_), Some(w)) = (jump.landed, sim.0.world.clone()) {
                let p = sim.0.car.cg_position();
                w.pump([p.x, p.z], &mut sim.0.layout);
            }
            let drawn =
                jump.landed.is_some() && (crate::world_view::settled() || still > DRAW_WAIT);
            if there && drawn {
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
            let t = (t + dt).min(descent_hold().unwrap_or(f64::INFINITY));
            if t >= crate::globe_shot::DESCENT {
                globe.shot = None;
                globe.open = false;
                globe.pin = None;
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

/// A cell's patch for its picture: the patch's corners take the picture's 0 to 1.
fn picture_mesh(c: Cell) -> Mesh {
    const N: usize = 4;
    let (pts, tris) = g::st_patch(c.face, c.st_bounds(), N);
    let uv: Vec<[f32; 2]> = (0..=N)
        .flat_map(|j| (0..=N).map(move |i| [i as f32 / N as f32, j as f32 / N as f32]))
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        pts.iter().map(|&d| vertex(d, R)).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        pts.iter().map(|&d| vertex(d, 1.0)).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(tris))
}

/// With a picture under it, a cell keeps its colour (the disk's or the cloud's) as an edge
/// of this width only [points]: the picture says the rest.
const PICTURED_EDGE: f64 = 1.5;

/// The share of a cell's area inside that edge, for a cell `wide` points across (never
/// under a half).
fn inside_edge(wide: f64) -> f64 {
    (1.0 - 2.0 * PICTURED_EDGE / wide.max(1.0)).max(0.7).powi(2)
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
    hud: Query<&Camera, With<HudCamera>>,
    old: Query<Entity, With<Overlay>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut tops: ResMut<Tops>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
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

    // The map: the pictures of the cells in view, of the level that suits the zoom (read
    // in the background, of a download fetched: each appears when it is there).
    tops.begin();
    let picture_level = crate::globe_top::level_for(|l| cell_km(l) / v.km_per_point(h));
    if let Some(level) = picture_level {
        let cells: Vec<Cell> = tops.cells(level).collect();
        for c in cells.into_iter().filter(|c| near_cap(*c, middle, cap)) {
            let shown = tops.get(
                c,
                &mut images,
                &mut meshes,
                &mut materials,
                picture_mesh,
                |image| StandardMaterial {
                    base_color_texture: Some(image),
                    ..layer(Color::WHITE, -3.5)
                },
            );
            match shown {
                Ok(Some(s)) => {
                    commands.spawn((
                        Overlay,
                        Mesh3d(s.mesh.clone()),
                        MeshMaterial3d(s.material.clone()),
                        Transform::default(),
                        RenderLayers::layer(LAYER),
                        bevy::light::NotShadowCaster,
                        bevy::light::NotShadowReceiver,
                    ));
                }
                Ok(None) => {}
                // (being read: this again next frame)
                Err(()) => globe.drawn = None,
            }
        }
    }

    // The lit cells. A tile is in the cloud's colour or the disk's. A coarser cell holding
    // tiles of both is the cloud's colour with a square of the disk's in its middle, as
    // much of the cell's area as the share of its tiles that are on disk. Over a picture
    // a cell's colour is an edge round it only: the picture says the rest.
    let (mut pos, mut nor, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (cloud, disk) = (linear(CLOUD), linear(DISK));
    for (c, on_disk) in lit_cells(&tiles, cell_level, middle, cap) {
        // (a piece of a cell no longer than a degree, as the lines')
        let n = (cell_km(c.level) / R).to_degrees().ceil().max(1.0) as usize;
        let pictured = picture_level.is_some_and(|l| c.level >= l && tops.has(c.parent(l)));
        // (all of one state: its colour as an edge; of both, a coarser cell: the cloud's
        // as a frame, the middle left to the picture)
        let whole = on_disk >= 1.0 || on_disk <= 0.0;
        let (square, frame) = match (pictured, whole) {
            (true, true) => (Vec::new(), Vec::new()),
            (true, false) => (Vec::new(), g::cell_inset(c, n, on_disk as f64).1),
            (false, _) => g::cell_inset(c, n, on_disk as f64),
        };
        let edge = match (pictured, whole) {
            (true, true) => {
                let wide = cell_km(c.level) / v.km_per_point(h);
                g::cell_inset(c, n, inside_edge(wide)).1
            }
            _ => Vec::new(),
        };
        let edge_colour = if on_disk >= 1.0 { disk } else { cloud };
        for (parts, colour) in [(frame, cloud), (square, disk), (edge, edge_colour)] {
            for (p, t) in parts {
                let base = pos.len() as u32;
                pos.extend(p.iter().map(|&d| vertex(d, R)));
                nor.extend(p.iter().map(|&d| vertex(d, 1.0)));
                col.extend(std::iter::repeat_n(colour, p.len()));
                idx.extend(t.iter().map(|i| i + base));
            }
        }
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
        let c = linear([GRID[0], GRID[1], GRID[2], alpha]);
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

/// The places named in a view `w` by `h` points, and where: (the place's index, x, y of
/// its dot, the gap between the dot and the text). The more important kinds first, each
/// in the list's order; a name that would lie over one already taken, or not wholly in
/// the view, is left out; `max` at most. `marks`: the middles of the areas' rings in the
/// view: a name whose text would cross a ring starts after it (a wider gap).
fn labels_for(
    view: View,
    w: f64,
    h: f64,
    places: &[Place],
    marks: &[(f64, f64)],
    max: usize,
) -> Vec<(usize, f64, f64, f64)> {
    let km = view.km_per_point(h);
    let mut order: Vec<usize> = (0..places.len())
        .filter(|&i| km < NAMED_UNDER[place_rank(&places[i].kind)])
        .collect();
    order.sort_by_key(|&i| (place_rank(&places[i].kind), i));
    let mut taken: Vec<[f64; 4]> = Vec::new();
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
        let over = |t: &[f64; 4]| r[0] < t[1] && t[0] < r[1] && r[2] < t[3] && t[2] < r[3];
        if taken.iter().any(over) {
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
    hud: Query<&Camera, With<HudCamera>>,
    mut names: Query<(&PlaceLabel, &mut Node), Without<AreaMark>>,
    mut texts: Query<(&PlaceName, &mut Text)>,
    mut marks: Query<(&AreaMark, &mut Node), Without<PlaceLabel>>,
    mut pin: Query<&mut Node, (With<PinMark>, Without<PlaceLabel>, Without<AreaMark>)>,
    mut done: Local<Option<(View, [u32; 2])>>,
) {
    if !globe.open {
        return;
    }
    let Some(size) = view_points(&hud) else {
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
    let key = (globe.view, [size.x as u32, size.y as u32]);
    if *done == Some(key) && !world.is_changed() {
        return;
    }
    *done = Some(key);
    let rings: Vec<Option<(f64, f64)>> = world
        .areas
        .iter()
        .map(|a| {
            let at = s2cell::xyz_of_latlon(a.start[0], a.start[1]);
            globe.view.project(at, w, h)
        })
        .collect();
    let seen: Vec<(f64, f64)> = rings.iter().flatten().copied().collect();
    let shown = labels_for(globe.view, w, h, &world.places, &seen, LABELS);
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
            let s = crate::hud::ascii(&world.places[i].name);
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
        "no tile here"
    };
    // (no degree sign: the HUD's font has none)
    format!(
        "{} {:.4}  {} {:.4}    tile {}    {state}",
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
    hud: Query<&Camera, With<HudCamera>>,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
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
        (Some(said), _) => line = format!("{line}\n{said}"),
        (None, Some(p)) => {
            let what = match can_drive_to(&tiles, p) {
                Ok(()) => "Enter: drive there",
                Err(why) => why,
            };
            line = format!("{line}\nchosen: {}    {what}", describe(&tiles, p));
        }
        (None, None) => {}
    }
    if text.0 != line {
        text.0 = line;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_busa_stands_in_for_the_cloud() {
        // The Busa's window: 104 tiles (the world scene's design, 4.2), all of level 13,
        // the start's among them.
        let cloud = cloud_stand_in();
        assert_eq!(cloud.len(), 104);
        assert!(cloud.iter().all(|c| c.level == TILE && c.face == 2));
        assert!(cloud.contains(&Cell::of_latlon(45.885, 10.842, TILE)));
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
        assert!(View::START.cap(w, h) < std::f64::consts::FRAC_PI_2);
        assert!((v.cap(w, h) * R - 100.0 * v.km_per_point(h) * (8.0f64.hypot(4.5))).abs() < 0.2);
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
        let cloud = cloud_stand_in();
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
            labels_for(v, w, h, &places, &[], LABELS)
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
        let l = labels_for(v, w, h, &places, &[], 1);
        assert_eq!(l.len(), 1);
        assert!((l[0].1 - 800.0).abs() < 1e-6 && (l[0].2 - 450.0).abs() < 1e-6);
        assert_eq!(l[0].3, LABEL_GAP);
        // An area's ring on the name's text: the text starts 3 points after the ring. One
        // above the name, or left of its dot, changes nothing.
        let l = labels_for(v, w, h, &places, &[(820.0, 455.0)], 1);
        assert!(
            (800.0 + 2.5 + l[0].3 - (820.0 + 8.0 + 3.0)).abs() < 1e-9,
            "{}",
            l[0].3
        );
        for off in [(820.0, 420.0), (780.0, 450.0)] {
            assert_eq!(labels_for(v, w, h, &places, &[off], 1)[0].3, LABEL_GAP);
        }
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
    fn a_pictured_cell_keeps_a_thin_edge() {
        // 1.5 points each side whatever the zoom: of a tile 108 points wide (14 km up) and
        // one 380 wide (4 km up); a cell too small for that keeps half its area clear.
        let edge = |wide: f64| wide * (1.0 - inside_edge(wide).sqrt()) / 2.0;
        assert!((edge(108.0) - PICTURED_EDGE).abs() < 1e-9);
        assert!((edge(380.0) - PICTURED_EDGE).abs() < 1e-9);
        assert!((inside_edge(4.0) - 0.49).abs() < 1e-9);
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
    fn a_folder_without_a_directory_gets_the_stand_in() {
        let dir = std::env::temp_dir().join(format!("m7-globe-load-{}", std::process::id()));
        let tiles = dir.join("f1").join("13");
        std::fs::create_dir_all(&tiles).unwrap();
        // A tile's file outside the stand-in: on disk, and so existing.
        let out = Cell::of_latlon(46.5, 11.3, TILE);
        std::fs::write(
            tiles.join(format!("{}.0000000000000001.m7t", out.token())),
            b"",
        )
        .unwrap();
        let (t, w, _, said) = load_world(&crate::globe_world::Folder(dir.clone()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!((t.cloud.len(), t.disk.len()), (105, 1));
        assert!(t.cloud.contains(&out) && t.disk.contains(&out));
        assert!(w.places.is_empty() && w.areas.is_empty());
        assert!(said.contains("no directory"), "{said}");
    }

    #[test]
    fn tiles_on_disk_are_named_by_their_cells() {
        let dir = std::env::temp_dir().join(format!("m7-globe-test-{}", std::process::id()));
        let tiles = dir.join("f1").join("13");
        std::fs::create_dir_all(&tiles).unwrap();
        let a = Cell::of_latlon(45.885, 10.842, 13);
        let b = Cell::of_latlon(45.9, 10.86, 13);
        for name in [
            format!("{}.0123456789abcdef.m7t", a.token()),
            format!("{}.fedcba9876543210.m7t", b.token()),
            // not tiles: another level's cell, another kind of file, no token
            format!("{}.0123456789abcdef.m7t", a.parent(11).token()),
            format!("{}.0123456789abcdef.low.m7m", a.token()),
            "notes.txt".to_string(),
        ] {
            std::fs::write(tiles.join(name), b"").unwrap();
        }
        let found = tiles_in_folder(&dir);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(found, [a, b].into_iter().collect());
        assert!(tiles_in_folder(&dir.join("nowhere")).is_empty());
    }
}

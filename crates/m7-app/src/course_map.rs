//! The course map: the real scene seen from a camera that flies free, with the timed run's
//! course drawn over it and notes pinned on it by a click, to mark the places along a course
//! without driving to them. The scene is the driving scene, drawn as it is driven.
//!
//! - **Open** (`Function::CourseMap`, `--course-map`): the game holds still
//!   (`UiFlags::frozen`, as under the globe), the map holds the view place (`view_place`), so
//!   the ground, the picture and the render origin follow its camera, and the HUD is away.
//!   Closed, everything is as it was.
//! - **The camera** (`Eye`): a place in the world and a free orientation, put on the first
//!   view's camera after the game's own system. It flies level at a speed that follows its
//!   height over the ground (`speed`), and jumps to views of the course's lines (`Aim`).
//! - **The course** is the open ground's (`road_course::here`), drawn by `draw`.
//! - **Notes**: a click casts the note mode's ray (`notes::ground`) onto the ground in memory
//!   and opens a text box; every note kept writes the visit's set again (`text`) into the notes
//!   folder and takes a picture with the pins.
//!
//! `M7_COURSE_MAP_NOTES="KM,text;KM,text"` with `--course-map` drops those notes as clicks
//! would, one after the other, each once the ground under it is read; an offscreen run ends
//! when they are written (`notes::busy`).

pub mod draw;
pub mod text;

use crate::camera::{CamState, HudCamera, MainCamera, OffscreenTarget};
use crate::controls::{bindings, Function};
use crate::notes::{self, Pin, View};
use crate::road_course::{Path, Resolved};
use crate::views::ViewId;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::math::{DQuat, DVec3};
use bevy::pbr::DistanceFog;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Who the map is to the view place.
const WHO: &str = "course map";
/// The vertical angle of view [deg]: that of `--shots`' look camera, so that a note's shots
/// line draws the same picture.
const FOV: f64 = 62.0;
/// The height of a jump's camera over the course, and how far behind the point it stands [m]
/// (a choice: a stretch of about 200 m of road in view).
const HEIGHT: f64 = 120.0;
/// The heights a jump may have [m].
const HEIGHTS: [f64; 2] = [2.0, 20_000.0];
/// The camera's least height over ground that is in memory [m].
const CLEAR: f64 = 1.0;
/// Turning, and pitching and rolling, by the keys [deg/s].
const TURN: f64 = 60.0;
const TILT: f64 = 45.0;
/// The turn for a drag of one of the mouse's counts [deg].
const DRAG: f64 = 0.15;
/// What a notch of the wheel makes of the speed, and the factor's bounds.
const NOTCH: f64 = 1.25;
const FACTORS: [f64; 2] = [0.05, 20.0];
/// How long a scripted note, and the first view, wait for their ground [s].
const GIVE_UP: f64 = 20.0;
/// The ground about a point that is read before a scripted note or a picture [m] (a choice:
/// what a view from the default height shows near).
const ROUND: f64 = 300.0;
/// Frames after a jump before what is said to be settled is so for the new place.
const FRAMES: u32 = 5;
/// Frames a picture may take.
const PICTURE_FRAMES: u32 = 600;

/// `--course-map` was given and its view is not there yet: a picture waits for it.
static COMING: AtomicBool = AtomicBool::new(false);

pub fn coming() -> bool {
    COMING.load(Ordering::SeqCst)
}

// ---------------------------------------------------------------------------------------
// The camera

/// What the option asks for: how far along the course [km] and how high over it [m].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Open {
    pub km: Option<f64>,
    pub height: Option<f64>,
}

/// `--course-map`'s value: `KM[,HEIGHT]`.
pub fn parse_option(v: &str) -> Result<Open, String> {
    let wrong = || format!("\"{v}\" is not KM[,HEIGHT]");
    let num = |s: &str| {
        let n = s.trim().parse::<f64>().map_err(|_| wrong())?;
        n.is_finite().then_some(n).ok_or_else(wrong)
    };
    let (km, height) = match v.split_once(',') {
        Some((km, h)) => (num(km)?, Some(num(h)?)),
        None => (num(v)?, None),
    };
    if height.is_some_and(|h| !(HEIGHTS[0]..=HEIGHTS[1]).contains(&h)) {
        let [lo, hi] = HEIGHTS;
        return Err(format!("a height is {lo} to {hi} m"));
    }
    Ok(Open {
        km: Some(km),
        height,
    })
}

/// The map's camera: where it is (world [m]) and how it is turned (looking along its −z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub pos: DVec3,
    pub rot: DQuat,
}

/// What the hands ask of the camera in a frame: along its heading, to its right and up
/// (−1..1), the turns [rad], the speed's factor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ask {
    pub go: DVec3,
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    pub level: bool,
    pub factor: f64,
}

impl Ask {
    fn still(&self) -> bool {
        self.go == DVec3::ZERO
            && self.yaw == 0.0
            && self.pitch == 0.0
            && self.roll == 0.0
            && !self.level
    }
}

/// The camera's speed `height` metres over the ground [m/s]: two heights a second, walking
/// pace by a kerb, 24 km in about ten seconds from 1200 m.
pub fn speed(height: f64) -> f64 {
    (2.0 * height).clamp(5.0, 3000.0)
}

impl Eye {
    /// At `pos`, looking at `target`, level (straight down: north up).
    pub fn looking(pos: DVec3, target: DVec3) -> Eye {
        let f = (target - pos).normalize_or(DVec3::NEG_Z);
        let up = if f.y.abs() > 0.999_9 {
            DVec3::NEG_Z
        } else {
            DVec3::Y
        };
        Eye {
            pos,
            rot: facing(f, up),
        }
    }

    pub fn forward(&self) -> DVec3 {
        self.rot * DVec3::NEG_Z
    }

    /// The way it heads over the ground: that of its look, straight down that of its up.
    pub fn heading(&self) -> DVec3 {
        let (f, u) = (self.forward(), self.rot * DVec3::Y);
        let flat = |v: DVec3| DVec3::new(v.x, 0.0, v.z);
        // (Looking down the picture's up lies ahead, looking up it lies behind.)
        let by_up = flat(u) * -f.y.signum();
        let h = if flat(f).length() > 0.02 {
            flat(f)
        } else {
            by_up
        };
        h.normalize_or(DVec3::NEG_Z)
    }

    /// A frame of `dt` seconds at `v` metres a second. Turning is about the vertical, pitch
    /// about the camera's right, roll about its look; flying is over the ground, level.
    pub fn step(&mut self, a: &Ask, v: f64, dt: f64) {
        self.rot = DQuat::from_rotation_y(-a.yaw)
            * self.rot
            * DQuat::from_rotation_x(a.pitch)
            * DQuat::from_rotation_z(-a.roll);
        self.rot = self.rot.normalize();
        if a.level {
            self.level();
        }
        let h = self.heading();
        let right = h.cross(DVec3::Y);
        let go = h * a.go.x + right * a.go.z + DVec3::Y * a.go.y;
        // (No faster on two keys than on one.)
        self.pos += go / go.length().max(1.0) * v * dt;
    }

    /// The same look with the horizon level.
    pub fn level(&mut self) {
        let f = self.forward();
        let up = if f.y.abs() > 0.999_9 {
            self.heading()
        } else {
            DVec3::Y
        };
        self.rot = facing(f, up);
    }
}

fn facing(f: DVec3, up: DVec3) -> DQuat {
    let right = f.cross(up).normalize();
    DQuat::from_mat3(&bevy::math::DMat3::from_cols(right, right.cross(f), -f)).normalize()
}

/// A view of a point of the ground: from `height` over it and as far behind it, against `dir`.
#[derive(Clone, Copy, Debug)]
struct Aim {
    at: [f64; 2],
    dir: [f64; 2],
    height: f64,
}

impl Aim {
    /// The view with the point at height `y`.
    fn eye(&self, y: f64) -> Eye {
        let p = DVec3::new(self.at[0], y, self.at[1]);
        let back = DVec3::new(-self.dir[0], 0.0, -self.dir[1]);
        Eye::looking(p + (back + DVec3::Y) * self.height, p)
    }
}

// ---------------------------------------------------------------------------------------
// The map

/// The course of the ground as the map has it.
struct Chart {
    id: String,
    name: String,
    course: Arc<Resolved>,
    main: Path,
    drawn: draw::Course,
}

impl Chart {
    fn of(course: Arc<Resolved>) -> Chart {
        let key = crate::road_course::PLACE.key;
        let list = crate::challenge_list::list();
        let entry = list.iter().find(|e| e.id == key);
        let main = course.main_way();
        Chart {
            id: key.to_string(),
            name: entry.map_or(String::new(), |e| e.name.clone()),
            drawn: draw::Course::new(&course, &main),
            main,
            course,
        }
    }

    /// Its lines along the course [m]: the start, the splits, the finish.
    fn stops(&self) -> Vec<f64> {
        let c = &self.course;
        let splits = c.splits.iter().map(|s| s.m);
        [0.0]
            .into_iter()
            .chain(splits)
            .chain([c.finish.m])
            .collect()
    }
}

/// The line before `m` along the course, or the next (`on`), of `stops` in order; past the
/// last the last, before the first the first.
fn next_stop(stops: &[f64], m: f64, on: bool) -> Option<f64> {
    let found = if on {
        stops.iter().find(|s| **s > m + 1.0)
    } else {
        stops.iter().rev().find(|s| **s < m - 1.0)
    };
    found
        .or(if on { stops.last() } else { stops.first() })
        .copied()
}

/// The open text box of a note.
struct Edit {
    /// The note, or a new one (its ground and all, its text empty).
    note: Result<usize, Box<text::Dropped>>,
    buf: String,
    focus: bool,
    serial: u64,
}

/// A picture under way: the note's number, whether it was asked for, the frames since.
struct Picture {
    k: usize,
    asked: bool,
    frames: u32,
    done: Arc<AtomicBool>,
}

/// What the cross-hair is on.
#[derive(Default)]
struct Under {
    place: Option<text::Whereabouts>,
    words: String,
}

/// The scripted notes (`M7_COURSE_MAP_NOTES`).
struct Script {
    left: VecDeque<(f64, String)>,
    /// The note under way: jumped to this long ago [s], frames.
    since: Option<(f64, u32)>,
}

#[derive(Resource)]
pub struct CourseMap {
    pub open: bool,
    applied: bool,
    was_frozen: bool,
    /// The option's view, opened once the scene is up; how long it has waited [s].
    ask: Option<Open>,
    waited: f64,
    eye: Eye,
    vel: DVec3,
    aim: Option<Aim>,
    /// Where along the course the last jump went [m], while the camera is still there.
    on: Option<f64>,
    factor: f64,
    /// The last height known of the ground under the camera [m].
    floor: f64,
    /// The right button went down over the map.
    drag: bool,
    chart: Option<Chart>,
    /// Frames until the course is asked for again.
    look: u32,
    under: Under,
    fps: f64,
    /// Since the last jump [s, frames], until the ground under the camera is there.
    jumped: Option<(f64, u32)>,
    /// The view as last drawn, for clicks and scripted notes.
    view: Option<View>,
    notes: Vec<text::Dropped>,
    edit: Option<Edit>,
    serial: u64,
    /// The visit's set: folder and name, once a note was kept.
    set: Option<(PathBuf, String)>,
    taken: String,
    picture: Option<Picture>,
    problems: Vec<String>,
    /// A line for the player, and how long it stays [s].
    say: Option<(String, f64)>,
    script: Option<Script>,
}

impl Default for CourseMap {
    fn default() -> Self {
        CourseMap {
            open: false,
            applied: false,
            was_frozen: false,
            ask: None,
            waited: 0.0,
            eye: Eye {
                pos: DVec3::ZERO,
                rot: DQuat::IDENTITY,
            },
            vel: DVec3::ZERO,
            aim: None,
            on: None,
            factor: 1.0,
            floor: 0.0,
            drag: false,
            chart: None,
            look: 0,
            under: Under::default(),
            fps: 0.0,
            jumped: None,
            view: None,
            notes: Vec::new(),
            edit: None,
            serial: 0,
            set: None,
            taken: String::new(),
            picture: None,
            problems: Vec::new(),
            say: None,
            script: None,
        }
    }
}

impl CourseMap {
    fn tell(&mut self, s: impl Into<String>) {
        let s = s.into();
        info!("course map: {s}");
        self.say = Some((s, 4.0));
    }

    fn goto(&mut self, aim: Aim) {
        self.aim = Some(aim);
        self.on = None;
        self.jumped = Some((0.0, 0));
    }

    /// The view of the course at `m` metres. Whether there is a course.
    fn goto_course(&mut self, m: f64, height: f64) -> bool {
        let Some(c) = &self.chart else {
            return false;
        };
        let m = m.clamp(-c.course.at_line, c.course.length());
        let Some((at, dir)) = c.course.point_at(m) else {
            return false;
        };
        self.goto(Aim { at, dir, height });
        self.on = Some(m);
        true
    }

    /// Opens with the view `ask` wants: the course at its distance, else at the car's place
    /// along it, else (the car off it) its start, by the option, or the car, by the key.
    fn first_view(&mut self, ask: Option<Open>, sim: &crate::sim::Sim, car: [f64; 3]) {
        let height = ask.and_then(|a| a.height).unwrap_or(HEIGHT);
        let at = [car[0], car[2]];
        let by_car = self.chart.as_ref().and_then(|c| {
            let near = c.course.locate(at).filter(|n| n.1 <= c.course.off_route);
            near.map(|n| n.0)
        });
        let m = match ask {
            Some(a) => a.km.map(|k| 1000.0 * k).or(by_car).or(Some(0.0)),
            None => by_car,
        };
        if m.is_some_and(|m| self.goto_course(m, height)) {
            return;
        }
        let yaw = sim.cars[0].car.chassis_pose().rotation * m7_physics::nalgebra::Vector3::x();
        let l = yaw.x.hypot(yaw.z).max(1e-9);
        let dir = [yaw.x / l, yaw.z / l];
        self.goto(Aim { at, dir, height });
    }
}

/// The surface at (x, z) for a point at height `y`; none where the ground is not in memory.
fn surface(sim: &crate::sim::Sim, x: f64, z: f64, y: f64) -> Option<f64> {
    let h = sim.terrain.height_near(x, z, y);
    (h > m7_scene::world::NO_GROUND).then_some(h)
}

/// Whether the ground within `reach` of `p` is in memory (a scene file's is, all of it).
fn read_round(sim: &crate::sim::Sim, p: [f64; 2], reach: f64) -> bool {
    sim.world.as_ref().is_none_or(|w| w.ready_within(p, reach))
}

/// What a ray meets, with the ground that is not read yet told from the sky.
#[derive(Debug, PartialEq)]
enum Meets {
    Ground([f64; 3]),
    /// It passes over ground still being read.
    Loading,
    Nothing,
}

/// The ground under the picture's pixel `px`: the note mode's ray on the ground in memory.
fn meets(sim: &crate::sim::Sim, view: &View, px: [f64; 2]) -> Meets {
    // (The first place on the ray without ground: beyond the world's edge, or not read.)
    let hole = std::cell::Cell::new(None);
    let hit = notes::ground(view, px, |x, z, y| {
        let h = sim.terrain.height_near(x, z, y);
        if h <= m7_scene::world::NO_GROUND && hole.get().is_none() {
            hole.set(Some([x, z]));
        }
        h
    });
    if hole.get().is_some_and(|p| !read_round(sim, p, 1.0)) {
        return Meets::Loading;
    }
    match hit {
        notes::Ground::Hit(p, _) => Meets::Ground(p),
        _ => Meets::Nothing,
    }
}

/// The buildings the ray to `ground` may pass.
fn building_before(sim: &crate::sim::Sim, eye: [f64; 3], ground: [f64; 3]) -> Option<f64> {
    let roads = sim.roads()?;
    let mid = [0.5 * (eye[0] + ground[0]), 0.5 * (eye[2] + ground[2])];
    let reach = 0.5 * (eye[0] - ground[0]).hypot(eye[2] - ground[2]) + 50.0;
    let parts = roads.parts_near(mid[0], mid[1], reach);
    let all = parts.iter().flat_map(|p| p.scene().buildings.iter());
    text::through_building(eye, ground, all)
}

pub struct CourseMapPlugin {
    /// Open at the start, at this view (`--course-map`).
    pub open: Option<Open>,
}

impl Plugin for CourseMapPlugin {
    fn build(&self, app: &mut App) {
        let mut map = CourseMap {
            ask: self.open,
            ..CourseMap::default()
        };
        if self.open.is_some() {
            COMING.store(true, Ordering::SeqCst);
            if let Ok(v) = std::env::var("M7_COURSE_MAP_NOTES") {
                match text::parse_script(&v) {
                    Ok(left) if !left.is_empty() => {
                        notes::MAP_BUSY.store(true, Ordering::SeqCst);
                        map.script = Some(Script {
                            left: left.into(),
                            since: None,
                        });
                    }
                    Ok(_) => {}
                    Err(e) => error!("M7_COURSE_MAP_NOTES: {e}"),
                }
            }
        }
        app.insert_resource(map)
            .add_systems(
                Update,
                (toggle, apply_open, fly)
                    .chain()
                    .after(crate::esc::esc_rule)
                    .after(crate::Stage::Input)
                    .before(crate::Stage::Physics),
            )
            .add_systems(
                Update,
                (place_camera, script, pictures)
                    .chain()
                    .after(crate::Stage::Camera)
                    .before(crate::snapshot::snapshot_system),
            )
            .add_systems(
                EguiPrimaryContextPass,
                map_ui.after(crate::drawer::drawer_ui),
            );
    }
}

/// The key, and the option once the scene is up: the car stands on its ground and the game
/// has run a moment.
fn toggle(
    mut map: ResMut<CourseMap>,
    seat: Res<crate::controls::Seat>,
    (keys, wheel): (Res<ButtonInput<KeyCode>>, Res<crate::wheel::WheelState>),
    sim: Res<crate::SimRes>,
    time: Res<Time<Real>>,
    flags: Res<crate::UiFlags>,
) {
    if map.ask.is_some() && !map.open {
        map.waited += time.delta_secs_f64();
        let up = !sim.0.world_hold && sim.0.ticks > 200;
        if (up || map.waited > GIVE_UP) && !flags.frozen {
            map.open = true;
        }
        return;
    }
    if !map.open {
        // (The input reads no key while another mode holds the game.)
        map.open = seat.frame().pressed.contains(Function::CourseMap) && !flags.frozen;
    } else if map.edit.is_none() {
        let players = crate::controls::players::players();
        let given = crate::controls::driver::read_keyboard(&wheel.keys, players, &keys, false);
        if given.shared.pressed.contains(Function::CourseMap) {
            map.open = false;
        }
    }
}

/// Opening and closing: the game held still and let go, the HUD away and back, the view place
/// taken and given back.
#[allow(clippy::too_many_arguments)]
fn apply_open(
    mut map: ResMut<CourseMap>,
    mut flags: ResMut<crate::UiFlags>,
    mut place: ResMut<crate::view_place::ViewPlace>,
    mut hud: Query<&mut Visibility, With<crate::hud::HudRoot>>,
    mut drawer: ResMut<crate::drawer::DrawerModel>,
    mut commands: Commands,
    cams: Query<(Entity, &ViewId), (With<MainCamera>, With<CamState>)>,
    sim: Res<crate::SimRes>,
    rewind: Res<crate::telemetry::Rewind>,
) {
    if map.open == map.applied {
        return;
    }
    let map = &mut *map;
    if map.open {
        let (car, _) = rewind.place(&sim.0);
        if !place.hold(WHO, car, [0.0; 3]) {
            map.open = false;
            return;
        }
        map.was_frozen = flags.frozen;
        flags.frozen = true;
        flags.help = false;
        drawer.open = false;
        map.floor = car[1];
        map.fps = 0.0;
        map.chart = crate::road_course::here(&sim.0).map(Chart::of);
        // (One set a visit.)
        map.notes.clear();
        map.problems.clear();
        map.set = None;
        map.taken = String::new();
        let ask = map.ask.take();
        map.first_view(ask, &sim.0, car);
        info!(
            "course map: open ({})",
            match &map.chart {
                Some(c) => format!("{}, {:.2} km", c.id, c.course.length() / 1000.0),
                None => "no course on this ground".into(),
            }
        );
    } else {
        place.release(WHO);
        flags.frozen = map.was_frozen;
        map.edit = None;
        map.drag = false;
        map.view = None;
        COMING.store(false, Ordering::SeqCst);
        if map.script.take().is_some() || map.picture.take().is_some() {
            notes::MAP_BUSY.store(false, Ordering::SeqCst);
        }
        info!("course map: closed");
    }
    // (The engine takes the ranges of what casts from one camera of its choice for all of them,
    // and that may be one by the car, the minimap's: far from it no house had a shadow.)
    for (e, _) in cams.iter().filter(|c| *c.1 == ViewId::FIRST) {
        let mut cam = commands.entity(e);
        if map.open {
            cam.insert(bevy::camera::ShadowLodOrigin);
        } else {
            cam.remove::<bevy::camera::ShadowLodOrigin>();
        }
    }
    for mut v in &mut hud {
        *v = if map.open {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    map.applied = map.open;
}

/// The camera's frame: the hands' and the jumps', its height kept over the ground, and the
/// view place held where it is.
#[allow(clippy::too_many_arguments)]
fn fly(
    mut map: ResMut<CourseMap>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    (motion, scroll): (Res<AccumulatedMouseMotion>, Res<AccumulatedMouseScroll>),
    time: Res<Time<Real>>,
    sim: Res<crate::SimRes>,
    mut place: ResMut<crate::view_place::ViewPlace>,
    mut rate: ResMut<crate::PhysRate>,
    offscreen: Option<Res<OffscreenTarget>>,
) {
    if !map.open {
        return;
    }
    let map = &mut *map;
    let sim = &sim.0;
    let dt = time.delta_secs_f64();
    if dt > 0.0 {
        let now = 1.0 / dt;
        let k = if map.fps == 0.0 { 1.0 } else { 0.05 };
        map.fps += (now - map.fps) * k;
        // (The physics, which keeps the game's own count, holds still.)
        rate.fps = map.fps;
    }
    if let Some((_, left)) = map.say.as_mut() {
        *left -= dt;
    }
    map.say.take_if(|s| s.1 <= 0.0);
    // The course again now and then: its file may be read again (`--watch-challenges`), and a
    // world's may be found once more of it is in memory.
    map.look += 1;
    if map.look >= 60 {
        map.look = 0;
        let here = crate::road_course::here(sim);
        let same = match (&here, &map.chart) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, &b.course),
            (None, None) => true,
            _ => false,
        };
        if !same {
            map.chart = here.map(Chart::of);
        }
    }

    // The hands. (Not in a screenshot run, whose window may be under the pointer; no key
    // while a note is typed.)
    let hands = offscreen.is_none();
    let typing = map.edit.is_some();
    let mut ask = Ask {
        factor: 1.0,
        ..Ask::default()
    };
    if hands && !typing {
        let held = |f| bindings::keyboard().fixed_held(&keys, f) as i32;
        let pressed = |f| bindings::keyboard().fixed_pressed(&keys, f);
        let both = |a, b| (held(a) - held(b)) as f64;
        ask.go = DVec3::new(
            both(Function::MapForward, Function::MapBack),
            both(Function::MapUp, Function::MapDown),
            both(Function::MapRight, Function::MapLeft),
        );
        let turn = TURN.to_radians() * dt;
        let tilt = TILT.to_radians() * dt;
        ask.yaw = turn * both(Function::MapTurnRight, Function::MapTurnLeft);
        ask.pitch = tilt * both(Function::MapPitchUp, Function::MapPitchDown);
        ask.roll = tilt * both(Function::MapRollRight, Function::MapRollLeft);
        ask.level = pressed(Function::MapLevel);
        if held(Function::MapFast) > 0 {
            ask.factor = 5.0;
        }
        let jump = [
            (Function::MapPrevLine, Some(false)),
            (Function::MapNextLine, Some(true)),
            (Function::MapFirst, None),
            (Function::MapLast, None),
        ];
        for (f, to) in jump.into_iter().filter(|j| pressed(j.0)) {
            let Some(c) = &map.chart else {
                map.tell("no course on this ground");
                break;
            };
            let stops = c.stops();
            // (From the line jumped to, else from what is looked at, else from under the
            // camera.)
            let here = map.under.place.as_ref();
            let here = here.and_then(|w| w.course.as_ref()).map(|c| c.1);
            let below = || c.course.locate([map.eye.pos.x, map.eye.pos.z]);
            let from = map.on.or(here).or_else(|| below().map(|n| n.0));
            let m = match to {
                Some(on) => next_stop(&stops, from.unwrap_or(0.0), on),
                None if f == Function::MapFirst => stops.first().copied(),
                None => stops.last().copied(),
            };
            if let Some(m) = m {
                map.goto_course(m, HEIGHT);
            }
        }
    }
    if hands {
        if buttons.just_pressed(MouseButton::Right) {
            map.drag = true;
        }
        map.drag &= buttons.pressed(MouseButton::Right);
        if map.drag && !typing {
            let turn = DRAG.to_radians();
            ask.yaw += turn * motion.delta.x as f64;
            ask.pitch -= turn * motion.delta.y as f64;
        }
        let notches = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y as f64,
            MouseScrollUnit::Pixel => scroll.delta.y as f64 / 40.0,
        };
        if notches != 0.0 {
            map.factor = (map.factor * NOTCH.powf(notches)).clamp(FACTORS[0], FACTORS[1]);
        }
    }

    let before = map.eye.pos;
    if !ask.still() {
        map.aim = None;
        if ask.go != DVec3::ZERO {
            map.on = None;
        }
        let v = speed(before.y - map.floor) * map.factor * ask.factor;
        map.eye.step(&ask, v, dt);
        map.vel = (map.eye.pos - before) / dt.max(1e-6);
    } else {
        map.vel = DVec3::ZERO;
    }
    if let Some(aim) = map.aim {
        // (From the ground there once it is read; until then from the nearest height the
        // course has.)
        let own = surface(sim, aim.at[0], aim.at[1], f64::INFINITY);
        let by = || map.chart.as_ref().and_then(|c| c.drawn.height_by(aim.at));
        map.eye = aim.eye(own.or_else(by).unwrap_or(map.floor));
        if own.is_some() {
            map.aim = None;
        }
    }
    let p = map.eye.pos;
    if let Some(y) = surface(sim, p.x, p.z, p.y.max(map.floor)) {
        map.floor = y;
        map.eye.pos.y = p.y.max(y + CLEAR);
    }
    if let Some((t, frames)) = map.jumped.as_mut() {
        *t += dt;
        *frames += 1;
        if map.aim.is_none() && *frames > 1 && read_round(sim, [p.x, p.z], 1.0) {
            info!(
                "course map: the 2 m ground under the camera in memory {t:.2} s after the jump, that within {ROUND:.0} m {}",
                if read_round(sim, [p.x, p.z], ROUND) { "too" } else { "not yet" }
            );
            map.jumped = None;
        }
    }
    place.hold(WHO, map.eye.pos.to_array(), map.vel.to_array());
    let at = [map.eye.pos.x, map.eye.pos.z];
    if let Some(c) = &mut map.chart {
        c.drawn
            .read(at, |p| surface(sim, p[0], p[1], f64::INFINITY));
    }
}

/// The map's camera on the first view's, after the game's own camera system: where it is
/// drawn from this frame's origin, with the fog thinned for its height, as the globe's
/// descent; and the view a click goes by.
#[allow(clippy::type_complexity)]
fn place_camera(
    mut map: ResMut<CourseMap>,
    mut cams: Query<
        (
            &ViewId,
            &mut Transform,
            &mut Projection,
            Option<&mut DistanceFog>,
        ),
        (With<MainCamera>, With<CamState>),
    >,
    huds: Query<(&ViewId, &Camera), With<HudCamera>>,
    fog_base: Option<Res<crate::world::FogBase>>,
) {
    if !map.open {
        return;
    }
    let eye = map.eye;
    for (id, mut tf, mut proj, fog) in &mut cams {
        if *id != ViewId::FIRST {
            continue;
        }
        *tf = Transform {
            translation: crate::origin::to_render(eye.pos.x, eye.pos.y, eye.pos.z),
            rotation: eye.rot.as_quat(),
            scale: Vec3::ONE,
        };
        let mut aspect = 16.0 / 9.0;
        if let Projection::Perspective(p) = &mut *proj {
            p.fov = FOV.to_radians() as f32;
            aspect = p.aspect_ratio as f64;
        }
        if let (Some(base), Some(mut f)) = (fog_base.as_ref(), fog) {
            f.falloff = base.falloff((eye.pos.y - map.floor).max(0.0) as f32);
        }
        let Some((_, hud)) = huds.iter().find(|h| *h.0 == ViewId::FIRST) else {
            continue;
        };
        let (Some(size), Some(rect)) = (hud.physical_target_size(), hud.physical_viewport_rect())
        else {
            continue;
        };
        map.view = Some(View {
            eye: eye.pos.to_array(),
            rot: eye.rot,
            fov_y: FOV.to_radians(),
            aspect,
            rect: [
                rect.min.x as f64,
                rect.min.y as f64,
                rect.width() as f64,
                rect.height() as f64,
            ],
            size: size.to_array(),
        });
    }
}

impl CourseMap {
    /// A click on the picture's pixel `px`: the note there, its text to come; or why not.
    fn drop_at(&self, sim: &crate::sim::Sim, px: [f64; 2]) -> Result<text::Dropped, String> {
        let view = self.view.clone().ok_or("no view yet")?;
        let ground = match meets(sim, &view, px) {
            Meets::Ground(p) => p,
            Meets::Loading => return Err("the ground there is still loading: no note".into()),
            Meets::Nothing => {
                let far = notes::MAX_RAY;
                return Err(format!("no ground within {far:.0} m there: no note"));
            }
        };
        let f = self.eye.forward();
        // (30 m ahead; straight down nudged towards the picture's up, as a screenshot's, so
        // that the look camera keeps the heading.)
        let mut target = self.eye.pos + 30.0 * f;
        if f.y.abs() > 0.99 {
            target += 0.3 * (self.eye.rot * DVec3::Y);
        }
        Ok(text::Dropped {
            pin: Pin {
                px: px.map(|v| v as f32),
                text: String::new(),
            },
            ground,
            target: target.to_array(),
            place: self.whereabouts(sim, [ground[0], ground[2]]),
            building: building_before(sim, view.eye, ground),
            view,
        })
    }

    fn whereabouts(&self, sim: &crate::sim::Sim, p: [f64; 2]) -> text::Whereabouts {
        let chart = self.chart.as_ref();
        let course = chart.map(|c| (c.id.as_str(), &*c.course, &c.main));
        text::whereabouts(course, sim.roads(), p)
    }

    /// The text of note `i` (`None`: a new note) is `words` from now on: kept, or deleted
    /// when empty, the later ones a number down. Writes the set again.
    fn keep(&mut self, note: Result<usize, Box<text::Dropped>>, words: &str, head: Head) {
        let words = notes::one_line(words);
        match note {
            Err(_) if words.is_empty() => return,
            Err(mut new) => {
                new.pin.text = words;
                self.notes.push(*new);
                self.picture = Some(Picture {
                    k: self.notes.len(),
                    asked: false,
                    frames: 0,
                    done: Arc::default(),
                });
                notes::MAP_BUSY.store(true, Ordering::SeqCst);
            }
            Ok(i) if words.is_empty() => {
                self.notes.remove(i);
                if let Some((dir, base)) = &self.set {
                    remove_picture(dir, base, i + 1, self.notes.len());
                }
            }
            Ok(i) => self.notes[i].pin.text = words,
        }
        self.write(head);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn write(&mut self, head: Head) {
        if self.set.is_none() {
            let (stamp, taken) = crate::snapshot::now_stamp();
            let dir = notes::notes_dir_here();
            // (A free name: an earlier set is never written over.)
            let free = |b: &str| {
                let pics = dir.join(format!("{b}.png"));
                !dir.join(format!("{b}.txt")).exists() && !pics.exists()
            };
            let names = (1..).map(|n| match n {
                1 => format!("shot-{stamp}"),
                n => format!("shot-{stamp}-n{n}"),
            });
            let base = names.into_iter().find(|b| free(b)).unwrap_or_default();
            self.taken = taken;
            self.set = Some((dir, base));
        }
        let Some((dir, base)) = self.set.clone() else {
            return;
        };
        let course = self.chart.as_ref().map(|c| {
            let r = &c.course;
            (c.id.clone(), c.name.clone(), r.version.clone(), r.length())
        });
        let head = text::Head {
            taken: self.taken.clone(),
            scene: head.scene,
            course,
            size: self.view.as_ref().map_or([0, 0], |v| v.size),
            quality: head.quality,
            fps: self.fps,
            problems: self.problems.clone(),
        };
        let file = dir.join(format!("{base}.txt"));
        let text = text::set_text(&base, &head, &self.notes);
        let written = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, text));
        let n = self.notes.len();
        match written {
            Ok(()) => self.tell(format!(
                "{n} note{} in {}",
                if n == 1 { "" } else { "s" },
                file.display()
            )),
            Err(e) => self.tell(format!("cannot write {}: {e}", file.display())),
        }
    }

    /// (A browser has no files.)
    #[cfg(target_arch = "wasm32")]
    fn write(&mut self, _: Head) {
        self.tell("notes are kept by the desktop version only");
    }
}

/// What of a set's head the game knows, not the map.
struct Head {
    scene: String,
    quality: String,
}

impl Head {
    fn of(sim: &crate::sim::Sim, gfx: &crate::quality::Graphics) -> Head {
        Head {
            scene: sim.scene.key().to_string(),
            quality: gfx.label(),
        }
    }
}

/// Note `k` is deleted, `left` are left: its picture goes and the later ones take their notes'
/// new numbers. (Pictures of this visit, made by the map.)
fn remove_picture(dir: &std::path::Path, base: &str, k: usize, left: usize) {
    let at = |k: usize| dir.join(text::picture(base, k));
    let _ = std::fs::remove_file(at(k));
    for k in k..=left {
        let _ = std::fs::rename(at(k + 1), at(k));
    }
}

/// The picture of a note just kept: asked for in the frame after, when its text box is gone,
/// and waited for.
fn pictures(
    mut commands: Commands,
    mut map: ResMut<CourseMap>,
    offscreen: Option<Res<OffscreenTarget>>,
) {
    let map = &mut *map;
    let Some(p) = map.picture.as_mut() else {
        return;
    };
    p.frames += 1;
    if !p.asked {
        p.asked = true;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((dir, base)) = &map.set {
            use bevy::render::view::screenshot::{save_to_disk, Screenshot, ScreenshotCaptured};
            let shot = match offscreen.as_deref() {
                Some(o) => o.screenshot(),
                None => Screenshot::primary_window(),
            };
            let done = p.done.clone();
            commands
                .spawn(shot)
                .observe(save_to_disk(dir.join(text::picture(base, p.k))))
                .observe(move |_: On<ScreenshotCaptured>| done.store(true, Ordering::SeqCst));
            return;
        }
        let _ = (&mut commands, &offscreen);
        p.done.store(true, Ordering::SeqCst);
    }
    let done = p.done.load(Ordering::SeqCst);
    if done || p.frames > PICTURE_FRAMES {
        if !done {
            let k = p.k;
            map.tell(format!("the picture of note {k} was not captured"));
        }
        map.picture = None;
        if map.script.is_none() {
            notes::MAP_BUSY.store(false, Ordering::SeqCst);
        }
    }
}

/// The scripted notes, one after the other: over the course at its distance, the ground there
/// read and drawn, the note dropped on the point's pixel, its picture taken. And the option's
/// first view: there once its ground is.
fn script(
    mut map: ResMut<CourseMap>,
    sim: Res<crate::SimRes>,
    gfx: Res<crate::quality::Graphics>,
    time: Res<Time<Real>>,
    mut first: Local<(f64, u32)>,
) {
    if !map.open {
        return;
    }
    let map = &mut *map;
    let sim = &sim.0;
    // (Settled: the frames since the jump, so that what is said is of the new place, the
    // ground read round the point looked at and the camera, and all of it drawn.)
    let settled = |map: &CourseMap, frames: u32| {
        let p = map.eye.pos;
        let f = map.eye.forward();
        let down = (p.y - map.floor).max(0.0) / (-f.y).max(0.1);
        let at = [p.x + f.x * down, p.z + f.z * down];
        frames > FRAMES
            && map.aim.is_none()
            && read_round(sim, [p.x, p.z], ROUND)
            && read_round(sim, at, ROUND)
            && crate::world_view::settled()
    };
    if coming() {
        let (t, frames) = &mut *first;
        *t += time.delta_secs_f64();
        *frames += 1;
        if settled(map, *frames) || *t > GIVE_UP {
            info!("course map: the first view after {t:.1} s, {frames} frames");
            COMING.store(false, Ordering::SeqCst);
        }
        return;
    }
    if map.picture.is_some() {
        return;
    }
    let Some(mut s) = map.script.take() else {
        return;
    };
    let Some((km, words)) = s.left.front().cloned() else {
        // (All written: the run may end.)
        if !map.problems.is_empty() && map.notes.is_empty() {
            error!("course map: no scripted note: {}", map.problems.join("; "));
        }
        notes::MAP_BUSY.store(false, Ordering::SeqCst);
        return;
    };
    match s.since.as_mut() {
        None => {
            if map.goto_course(1000.0 * km, HEIGHT) {
                s.since = Some((0.0, 0));
            } else {
                map.problems
                    .push(format!("km {km}: no course on this ground"));
                s.left.pop_front();
            }
        }
        Some((t, frames)) => {
            *t += time.delta_secs_f64();
            *frames += 1;
            let there = settled(map, *frames);
            if there || *t > GIVE_UP {
                if !there {
                    map.problems.push(format!(
                        "km {km}: the ground there was not all read and drawn in {GIVE_UP:.0} s"
                    ));
                }
                s.since = None;
                s.left.pop_front();
                let dropped = map
                    .course_pixel(sim, 1000.0 * km)
                    .ok_or("the point is not in view".to_string())
                    .and_then(|px| map.drop_at(sim, px));
                match dropped {
                    Ok(d) => map.keep(Err(Box::new(d)), &words, Head::of(sim, &gfx)),
                    Err(e) => map.problems.push(format!("km {km}: {e}")),
                }
            }
        }
    }
    map.script = Some(s);
}

impl CourseMap {
    /// The picture's pixel the course's point at `m` metres is seen on.
    fn course_pixel(&self, sim: &crate::sim::Sim, m: f64) -> Option<[f64; 2]> {
        let c = &self.chart.as_ref()?.course;
        let v = self.view.as_ref()?;
        let ([x, z], _) = c.point_at(m.clamp(-c.at_line, c.length()))?;
        let y = surface(sim, x, z, f64::INFINITY)?;
        // (In the picture's pixels: a lens on its rectangle.)
        let p = lens(v, 1.0).point([x, y, z])?;
        Some([p.x as f64, p.y as f64])
    }
}

/// The view's lens in points, `ppp` pixels each.
fn lens(v: &View, ppp: f32) -> draw::Lens {
    let [x, y, w, h] = v.rect.map(|r| r as f32 / ppp);
    let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
    draw::Lens::new(DVec3::from(v.eye), v.rot, v.fov_y, v.aspect, rect)
}

/// What is drawn over the view: the course, the pins and the text box, the cross-hair with
/// what it is on, the keys; and the clicks.
#[allow(clippy::too_many_arguments)]
pub(crate) fn map_ui(
    mut contexts: EguiContexts,
    mut map: ResMut<CourseMap>,
    mut cap: ResMut<crate::UiCapture>,
    sim: Res<crate::SimRes>,
    gfx: Res<crate::quality::Graphics>,
    wheel: Res<crate::wheel::WheelState>,
    mut frame: Local<u32>,
) -> Result {
    if !map.open || !map.applied {
        return Ok(());
    }
    // (No key and no button is the game's.)
    cap.keyboard = true;
    cap.pointer = true;
    let map = &mut *map;
    let sim = &sim.0;
    let Some(view) = map.view.clone() else {
        return Ok(());
    };
    let ctx = contexts.ctx_mut()?.clone();
    let ppp = ctx.pixels_per_point();
    let screen = ctx.content_rect();
    let lens = lens(&view, ppp);
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("course_map"));
    let painter = ctx.layer_painter(layer).with_clip_rect(lens.rect);
    if let Some(c) = &map.chart {
        c.drawn.paint(&painter, &lens, map.floor);
    }

    // (Ten times a second: a long ray's march is a good part of a millisecond.)
    *frame += 1;
    if *frame % 6 == 0 || map.under.words.is_empty() {
        let mid = [
            view.rect[0] + 0.5 * view.rect[2],
            view.rect[1] + 0.5 * view.rect[3],
        ];
        map.under = match meets(sim, &view, mid) {
            Meets::Ground(p) => {
                let w = map.whereabouts(sim, [p[0], p[2]]);
                Under {
                    words: under_words(&w),
                    place: Some(w),
                }
            }
            Meets::Loading => Under {
                words: "ground loading".into(),
                place: None,
            },
            Meets::Nothing => Under {
                words: format!("no ground within {:.0} m", notes::MAX_RAY),
                place: None,
            },
        };
    }

    egui::Area::new(egui::Id::new("course_map"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(&ctx, |ui| {
            let catcher = ui.allocate_rect(screen, egui::Sense::click());
            let clicked = catcher.clicked();
            let esc = ctx.input(|i| crate::keymap::fixed_typed(i, Function::Back));
            // The pins, on the ground they were dropped on.
            let seen = |g: [f64; 3]| lens.point(g).filter(|p| lens.rect.contains(*p));
            let pins: Vec<Option<egui::Pos2>> = map.notes.iter().map(|n| seen(n.ground)).collect();
            let mut closed = None;
            if let Some(e) = map.edit.as_mut() {
                let at = match &e.note {
                    Ok(i) => pins[*i],
                    Err(new) => seen(new.ground),
                };
                let c = at.unwrap_or(lens.rect.center());
                if e.note.is_err() {
                    notes::paint_pin(&painter, c, map.notes.len() + 1);
                }
                let r = notes::beside(c, egui::vec2(300.0, 22.0), screen);
                let hint = crate::keymap::fixed_first(Function::Accept);
                let te = ui.put(
                    r,
                    egui::TextEdit::singleline(&mut e.buf)
                        .id(egui::Id::new(("course_map_note", e.serial)))
                        .hint_text(format!("note ({hint} keeps it)"))
                        .desired_width(300.0),
                );
                if e.focus {
                    te.request_focus();
                    e.focus = false;
                } else if esc {
                    // (The box alone: the text as it was, a new note gone.)
                    closed = Some(false);
                } else if te.lost_focus() || clicked {
                    closed = Some(true);
                }
            }
            for (i, p) in pins.iter().enumerate() {
                let editing = map
                    .edit
                    .as_ref()
                    .is_some_and(|e| matches!(e.note, Ok(k) if k == i));
                if let Some(p) = p {
                    if !editing {
                        notes::paint_label(&painter, *p, &map.notes[i].pin.text, screen);
                    }
                    notes::paint_pin(&painter, *p, i + 1);
                }
            }
            if let Some(kept) = closed {
                if let Some(e) = map.edit.take().filter(|_| kept) {
                    map.keep(e.note, &e.buf, Head::of(sim, &gfx));
                }
                return;
            }
            let at = catcher.interact_pointer_pos().filter(|_| clicked);
            let (Some(pos), None, None) = (at, &map.edit, &map.picture) else {
                return;
            };
            let hit = |p: &Option<egui::Pos2>| p.is_some_and(|p| p.distance(pos) <= notes::PIN_R);
            let note = match pins.iter().rposition(hit) {
                Some(i) => Ok(i),
                None => match map.drop_at(sim, [(pos.x * ppp) as f64, (pos.y * ppp) as f64]) {
                    Ok(d) => Err(Box::new(d)),
                    Err(why) => {
                        map.tell(why);
                        return;
                    }
                },
            };
            map.serial += 1;
            map.edit = Some(Edit {
                buf: note
                    .as_ref()
                    .map_or(String::new(), |i| map.notes[*i].pin.text.clone()),
                note,
                focus: true,
                serial: map.serial,
            });
        });

    // (A note's picture has its pin where the cross-hair would lie, and no message.)
    let shooting = map.picture.is_some();
    if !shooting {
        draw::cross(&painter, lens.rect.center());
    }
    let light = egui::Color32::from_rgb(242, 242, 247);
    let dim = egui::Color32::from_rgb(178, 182, 198);
    let mut lines = vec![(
        match &map.chart {
            Some(c) => format!("{}  {:.2} km", c.name, c.course.length() / 1000.0),
            None => "no course on this ground".into(),
        },
        crate::run_hud::GOLD,
    )];
    lines.push((map.under.words.clone(), light));
    if let Some([lat, lon]) = map.under.place.as_ref().and_then(|p| p.latlon) {
        lines.push((format!("lat {lat:.6}  lon {lon:.6}"), dim));
    }
    let height = map.eye.pos.y - map.floor;
    lines.push((
        format!(
            "{height:.0} m over the ground, {:.0} m/s",
            speed(height) * map.factor
        ),
        dim,
    ));
    let corner = lens.rect.min + egui::vec2(12.0, 12.0);
    draw::plate(&painter, corner, egui::Align2::LEFT_TOP, &lines);
    let foot = lens.rect.center_bottom() - egui::vec2(0.0, 10.0);
    let keys = [(keys_line(&wheel.keys), dim)];
    draw::plate(&painter, foot, egui::Align2::CENTER_BOTTOM, &keys);
    if let Some((s, _)) = map.say.as_ref().filter(|_| !shooting) {
        let at = foot - egui::vec2(0.0, 40.0);
        draw::plate(
            &painter,
            at,
            egui::Align2::CENTER_BOTTOM,
            &[(s.clone(), light)],
        );
    }
    Ok(())
}

/// The cross-hair's place in words.
fn under_words(w: &text::Whereabouts) -> String {
    let mut out = Vec::new();
    if let Some((_, m, off, way)) = &w.course {
        out.push(format!("km {:.3}", m / 1000.0));
        out.push(format!("{off:.1} m off"));
        out.push(match way.as_str() {
            text::MAIN => "main way".into(),
            text::NONE => "on no way".into(),
            name => name.to_string(),
        });
    }
    out.extend(w.street.clone());
    if out.is_empty() {
        out.push("no street here".into());
    }
    out.join("  |  ")
}

/// The keys, in one line.
fn keys_line(map: &crate::keymap::KeyMap) -> String {
    use crate::keymap::fixed_first as k;
    use Function as F;
    let all = |fs: &[F]| fs.iter().map(|f| k(*f)).collect::<Vec<_>>().join(" ");
    let mut leave = map.caps(F::CourseMap);
    leave.push(k(F::Back));
    [
        format!(
            "{} fly",
            all(&[F::MapForward, F::MapLeft, F::MapBack, F::MapRight])
        ),
        format!("{} up / down", all(&[F::MapUp, F::MapDown])),
        "right drag, arrows turn".into(),
        format!("{} roll", all(&[F::MapRollLeft, F::MapRollRight])),
        format!("{} level", k(F::MapLevel)),
        "wheel, Shift speed".into(),
        "click note".into(),
        format!("{} lines", all(&[F::MapPrevLine, F::MapNextLine])),
        format!("{} start / finish", all(&[F::MapFirst, F::MapLast])),
        format!("{} leave", leave.join(" ")),
    ]
    .join("   ")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use m7_scene::geo::{Georef, Tangent};
    use m7_scene::s2frame::S2Frame;

    /// The game's own course from its file, in the metres of a world frame at its start.
    pub(crate) fn resolved() -> Resolved {
        let key = crate::road_course::PLACE.key;
        let text = crate::challenge_file::built_in(key).unwrap();
        let v: serde_json::Value = serde_json::from_str(text).unwrap();
        let at = |i: usize| v["start"]["box"]["at"][i].as_f64().unwrap();
        let g = Georef::World(S2Frame::of(&Tangent::new(at(0), at(1))));
        crate::road_course::place(&g, "its file", text, "test".into()).unwrap()
    }

    #[test]
    fn the_options_value() {
        let o = |km, height| {
            Ok(Open {
                km: Some(km),
                height,
            })
        };
        assert_eq!(parse_option("24.1"), o(24.1, None));
        assert_eq!(parse_option(" 0, 600"), o(0.0, Some(600.0)));
        for wrong in ["", "x", "1,", "1,2,3", "1,0", "nan", "1,1e9"] {
            assert!(parse_option(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_speed_follows_the_height() {
        assert_eq!(speed(-3.0), 5.0);
        assert_eq!(speed(1.0), 5.0);
        assert_eq!(speed(120.0), 240.0);
        // 24 km in ten seconds from 1200 m.
        assert_eq!(24_000.0 / speed(1200.0), 10.0);
        assert_eq!(speed(9000.0), 3000.0);
    }

    fn near(a: DVec3, b: DVec3) {
        assert!((a - b).length() < 1e-9, "{a} {b}");
    }

    /// Flying goes over the ground whichever way the camera looks: forward along its heading
    /// at the same height, right to its right, no faster on two keys.
    #[test]
    fn flying_is_level() {
        let east = Eye::looking(DVec3::new(0.0, 100.0, 0.0), DVec3::new(100.0, 0.0, 0.0));
        let go = |e: Eye, go: DVec3| {
            let mut e = e;
            let from = e.pos;
            let ask = Ask {
                go,
                ..Ask::default()
            };
            e.step(&ask, 10.0, 0.5);
            e.pos - from
        };
        near(go(east, DVec3::X), DVec3::new(5.0, 0.0, 0.0));
        near(go(east, DVec3::Z), DVec3::new(0.0, 0.0, 5.0));
        near(go(east, DVec3::Y), DVec3::new(0.0, 5.0, 0.0));
        let both = go(east, DVec3::new(1.0, 0.0, 1.0));
        assert!((both.length() - 5.0).abs() < 1e-9);
        // Straight down, north up: forward is north; upside down is no matter.
        let down = Eye::looking(DVec3::new(0.0, 100.0, 0.0), DVec3::ZERO);
        near(go(down, DVec3::X), DVec3::new(0.0, 0.0, -5.0));
        near(go(down, DVec3::Z), DVec3::new(5.0, 0.0, 0.0));
    }

    /// Turning is about the vertical, pitch about the camera's own right, roll about its look;
    /// level takes the roll out and leaves the look.
    #[test]
    fn turns_compose_and_level_takes_the_roll_out() {
        let north = Eye::looking(DVec3::ZERO, DVec3::NEG_Z);
        let turn = |e: &mut Eye, yaw: f64, pitch: f64, roll: f64, level: bool| {
            let ask = Ask {
                yaw: yaw.to_radians(),
                pitch: pitch.to_radians(),
                roll: roll.to_radians(),
                level,
                ..Ask::default()
            };
            e.step(&ask, 0.0, 0.0);
        };
        let mut e = north;
        turn(&mut e, 90.0, 0.0, 0.0, false);
        near(e.forward(), DVec3::X);
        turn(&mut e, 0.0, -45.0, 0.0, false);
        let r = std::f64::consts::FRAC_1_SQRT_2;
        near(e.forward(), DVec3::new(r, -r, 0.0));
        // Still level after a turn while it looks down.
        turn(&mut e, 90.0, 0.0, 0.0, false);
        near(e.forward(), DVec3::new(0.0, -r, r));
        assert!((e.rot * DVec3::X).y.abs() < 1e-9);
        // To the right: its right side down.
        turn(&mut e, 0.0, 0.0, 30.0, false);
        near(e.forward(), DVec3::new(0.0, -r, r));
        assert!((e.rot * DVec3::X).y < -0.1);
        turn(&mut e, 0.0, 0.0, 0.0, true);
        near(e.forward(), DVec3::new(0.0, -r, r));
        assert!((e.rot * DVec3::X).y.abs() < 1e-9);
        assert!((e.rot * DVec3::Y).y > 0.0);
        // Pitch and its opposite, roll and its opposite: back where it was.
        let before = e;
        turn(&mut e, 0.0, 20.0, 0.0, false);
        turn(&mut e, 0.0, -20.0, 0.0, false);
        turn(&mut e, 0.0, 0.0, 70.0, false);
        turn(&mut e, 0.0, 0.0, -70.0, false);
        near(e.forward(), before.forward());
        // Straight down, level keeps the heading.
        let mut down = Eye::looking(DVec3::Y, DVec3::ZERO);
        turn(&mut down, 90.0, 0.0, 0.0, true);
        near(down.heading(), DVec3::X);
        near(down.forward(), DVec3::NEG_Y);
    }

    /// A jump's view: as far behind the point as over it, looking at it.
    #[test]
    fn a_jump_looks_at_its_point() {
        let aim = Aim {
            at: [500.0, -200.0],
            dir: [0.0, -1.0],
            height: 120.0,
        };
        let e = aim.eye(30.0);
        near(e.pos, DVec3::new(500.0, 150.0, -80.0));
        let to = DVec3::new(500.0, 30.0, -200.0) - e.pos;
        near(e.forward(), to.normalize());
        near(e.heading(), DVec3::NEG_Z);
    }

    #[test]
    fn the_lines_before_and_after() {
        let stops = [0.0, 1000.0, 2500.0];
        for (m, on, want) in [
            (0.0, true, 1000.0),
            (1000.0, true, 2500.0),
            (1000.0, false, 0.0),
            (1200.0, false, 1000.0),
            (2500.0, true, 2500.0),
            (0.0, false, 0.0),
            (-3.0, true, 0.0),
        ] {
            assert_eq!(next_stop(&stops, m, on), Some(want), "{m} {on}");
        }
        assert_eq!(next_stop(&[], 0.0, true), None);
    }

    /// `point_at` is the way back from `locate`, on the climb, the route and the way in; the
    /// main way goes through the same points.
    #[test]
    fn a_point_along_the_course_is_found_again() {
        let r = resolved();
        let main = r.main_way();
        assert!((main.len() - r.length() - r.at_line).abs() < 1.0);
        let n = 500;
        for k in 0..=n {
            let m = -r.at_line + (r.length() + r.at_line) * k as f64 / n as f64;
            let (p, d) = r.point_at(m).unwrap();
            assert!((d[0].hypot(d[1]) - 1.0).abs() < 1e-9);
            let (at, off) = r.locate(p).unwrap();
            assert!(off < 0.06, "{m}: {off} m off");
            // (Where the course passes the same spot twice, or by itself, either will do.)
            let q = r.point_at(at).unwrap().0;
            assert!(
                (at - m).abs() < 0.2 || (q[0] - p[0]).hypot(q[1] - p[1]) < 0.2,
                "{m}: found at {at}"
            );
            assert!(main.nearest(p).unwrap().1 < 0.06);
        }
        // The lines lie across it.
        let mid = |l: [[f64; 2]; 2]| [0.5 * (l[0][0] + l[1][0]), 0.5 * (l[0][1] + l[1][1])];
        for (m, l) in [(0.0, r.start_line), (r.length(), r.finish_line)] {
            let (p, q) = (r.point_at(m).unwrap().0, mid(l));
            assert!((p[0] - q[0]).hypot(p[1] - q[1]) < 5.0, "{m}");
        }
    }

    /// Open, the game holds still, the HUD is away, the view place is the map's and the map's
    /// camera is the one shadows' ranges are taken from; closed, all of it is as it was, and an
    /// open text box is gone.
    #[test]
    fn closing_puts_everything_back() {
        use crate::view_place::ViewPlace;
        use bevy::camera::ShadowLodOrigin;
        use bevy::ecs::system::RunSystemOnce;
        for frozen in [false, true] {
            let mut w = World::new();
            w.insert_resource(CourseMap::default());
            w.insert_resource(crate::UiFlags {
                paused: false,
                autodrive: false,
                waiting: false,
                frozen,
                help: true,
            });
            w.init_resource::<ViewPlace>();
            w.init_resource::<crate::drawer::DrawerModel>();
            w.init_resource::<crate::telemetry::Rewind>();
            w.insert_resource(crate::SimRes(crate::sim::Sim::new()));
            let hud = w
                .spawn((crate::hud::HudRoot::Dials, Visibility::Inherited))
                .id();
            let cam = w
                .spawn((MainCamera, CamState::default(), ViewId::FIRST))
                .id();
            let step = |w: &mut World, open: bool| {
                w.resource_mut::<CourseMap>().open = open;
                w.run_system_once(apply_open).unwrap();
            };
            step(&mut w, true);
            assert!(w.resource::<crate::UiFlags>().frozen && !w.resource::<crate::UiFlags>().help);
            assert!(w.resource::<ViewPlace>().held().is_some());
            assert_eq!(*w.get::<Visibility>(hud).unwrap(), Visibility::Hidden);
            assert!(w.get::<ShadowLodOrigin>(cam).is_some());
            w.resource_mut::<CourseMap>().edit = Some(Edit {
                note: Ok(0),
                buf: "half a word".into(),
                focus: false,
                serial: 1,
            });
            step(&mut w, false);
            assert_eq!(w.resource::<crate::UiFlags>().frozen, frozen);
            assert!(w.resource::<ViewPlace>().held().is_none());
            assert_eq!(*w.get::<Visibility>(hud).unwrap(), Visibility::Inherited);
            assert!(w.get::<ShadowLodOrigin>(cam).is_none());
            assert!(w.resource::<CourseMap>().edit.is_none());
        }
    }

    /// A deleted note's picture goes and the later ones take their notes' new numbers.
    #[test]
    fn pictures_follow_their_notes() {
        let dir = std::env::temp_dir().join(format!("m7-course-map-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let at = |k: usize| dir.join(text::picture("shot-x", k));
        for k in 1..=4 {
            std::fs::write(at(k), format!("{k}")).unwrap();
        }
        remove_picture(&dir, "shot-x", 2, 3);
        let left: Vec<_> = (1..=4)
            .map(|k| std::fs::read_to_string(at(k)).ok())
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        let want = [Some("1"), Some("3"), Some("4"), None];
        assert_eq!(left, want.map(|s| s.map(String::from)));
    }
}

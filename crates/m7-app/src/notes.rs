//! Note mode, after every screenshot (the screenshot key or F12, `snapshot`): the game
//! holds still on the frame just saved, a thin bar at the top says "click to add a note, Esc when done", and
//! a left click on the picture drops a numbered pin with a small text box next to it
//! (Enter keeps the note; a click on a pin edits it; an empty note deletes the pin and the
//! others renumber; Esc closes an open box, else ends note mode, as does the screenshot
//! key or F12).
//! While it lasts, no game key does anything (the keys type into the note).
//!
//! Holding still: `UiFlags::frozen` stops the physics, the drive recorder, the replay
//! recorder / play head, the driving input (keyboard, pad and wheel: nothing is queued),
//! smoke, skid marks, engine sound and force feedback, and the virtual clock is paused so
//! the cameras' easing, the replay and the toasts keep their state too. The physics'
//! accumulator and tick count are untouched, so the game goes on from exactly where it
//! was; a game that was paused (replaying) stays so, with its cursor where it was.
//!
//! Leaving with at least one note writes a set into the notes folder (`notes_dir`):
//! `shot-STAMP.png` (a copy of the clean picture), `shot-STAMP-pins.png` (the same frame
//! with the pins and their texts drawn on it, captured once more without the bar or a
//! text box) and `shot-STAMP.txt` (the screenshot's `.txt`, then `notes: N` and one line
//! per note with its pixel, where the camera ray through it meets the ground, and its
//! text) and `shot-STAMP.csv` (the last minute driven, `last_drive`, for `--replay`). The web build has no files: the location line and the note lines go to the
//! clipboard instead.
//!
//! Test hook: `M7_SNAPSHOT_NOTES="X,Y,text;X,Y,text"` with `M7_SNAPSHOT_AT_FRAME=N` adds
//! those notes (picture pixels) as if clicked and typed, then leaves note mode; an
//! offscreen run does not exit before the set is written (`busy`).

use crate::controls::driver::read_keyboard;
use crate::controls::Function;
use crate::controls::keymap::fixed_first;
use crate::controls::players::players;
use crate::panel_keys::fixed_typed;
use crate::snapshot::Record;
use crate::UiCapture;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The notes folder's name.
pub const FOLDER: &str = "7m-notes";
/// How far a ray is followed before it counts as sky [m].
pub const MAX_RAY: f64 = 3000.0;
/// Frames to wait for a picture file before giving up (about 10 s).
const WAIT_FRAMES: u32 = 600;
/// Frames the test hook holds note mode before adding its notes.
const SCRIPT_HOLD: u32 = 60;
/// Toast time for the result [s].
const TOAST_S: f64 = 8.0;

/// Whether note mode or its writing is under way (an offscreen run waits for it).
static BUSY: AtomicBool = AtomicBool::new(false);

/// The same for the course map's notes (`course_map`), which are written on their own.
pub(crate) static MAP_BUSY: AtomicBool = AtomicBool::new(false);

pub fn busy() -> bool {
    BUSY.load(Ordering::SeqCst) || MAP_BUSY.load(Ordering::SeqCst)
}

/// How many sets this run has written, and the last few: their files, notes and the car's state
/// then (`control`'s `notes`).
static WRITTEN: std::sync::Mutex<(u64, Vec<serde_json::Value>)> = std::sync::Mutex::new((0, Vec::new()));
/// How many are kept to be told.
const TOLD: usize = 20;

/// The sets written in this run after the `since`th, oldest first; `run` tells one start of the
/// game from another.
pub fn since(since: u64) -> serde_json::Value {
    let w = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    let new = (w.0.saturating_sub(since) as usize).min(w.1.len());
    serde_json::json!({
        "run": std::process::id(),
        "count": w.0,
        "notes": w.1[w.1.len() - new..],
    })
}

/// A set is on disk, or a note of the course map's.
pub(crate) fn told(note: serde_json::Value) {
    let mut w = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    w.0 += 1;
    w.1.push(note);
    if w.1.len() > TOLD {
        w.1.remove(0);
    }
}

// ---------------------------------------------------------------------------------------
// Pure parts (unit-tested)

/// The notes folder: `$M7_HOME/7m-notes` when `M7_HOME` is set, else `7m-notes` on the
/// user's Desktop (`home/Desktop`) when there is one, else `<data>/7m-notes`.
pub fn notes_dir(
    m7_home: Option<PathBuf>,
    user_home: Option<PathBuf>,
    is_dir: impl Fn(&Path) -> bool,
    data: &Path,
) -> PathBuf {
    if let Some(h) = m7_home.filter(|p| !p.as_os_str().is_empty()) {
        return h.join(FOLDER);
    }
    if let Some(home) = user_home.filter(|p| !p.as_os_str().is_empty()) {
        let desk = home.join("Desktop");
        if is_dir(&desk) {
            return desk.join(FOLDER);
        }
    }
    data.join(FOLDER)
}

/// The notes folder for this run (`HOME`, on Windows `USERPROFILE`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn notes_dir_here() -> PathBuf {
    let v = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let home = if cfg!(windows) {
        // (A Desktop kept in OneDrive is not under the profile folder.)
        [v("OneDrive"), v("USERPROFILE"), v("HOME")]
            .into_iter()
            .flatten()
            .find(|h| h.join("Desktop").is_dir())
            .or_else(|| v("USERPROFILE"))
    } else {
        v("HOME")
    };
    notes_dir(
        v(crate::paths::HOME_ENV),
        home,
        |p| p.is_dir(),
        &crate::paths::dirs().data,
    )
}

/// One note: where it was clicked (picture pixels) and its text.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub px: [f32; 2],
    pub text: String,
}

/// The notes in order; a pin's number is its place in the list (from 1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pins(pub Vec<Pin>);

/// A note's text on one line: line breaks become spaces, no spaces at either end.
pub fn one_line(s: &str) -> String {
    s.replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
        .trim()
        .to_string()
}

impl Pins {
    /// A new pin with no text yet; its index.
    pub fn add(&mut self, px: [f32; 2]) -> usize {
        self.0.push(Pin {
            px,
            text: String::new(),
        });
        self.0.len() - 1
    }

    /// Set pin `i`'s text (`one_line`). An empty text deletes the pin (the later ones move
    /// up a number). Returns whether the pin is still there.
    pub fn confirm(&mut self, i: usize, text: &str) -> bool {
        if i >= self.0.len() {
            return false;
        }
        let t = one_line(text);
        if t.is_empty() {
            self.0.remove(i);
            false
        } else {
            self.0[i].text = t;
            true
        }
    }

    /// The pin under `px` (within `r` pixels; the top-most, i.e. the last drawn, first).
    pub fn hit(&self, px: [f32; 2], r: f32) -> Option<usize> {
        self.0
            .iter()
            .enumerate()
            .rev()
            .find(|(_, p)| (p.px[0] - px[0]).hypot(p.px[1] - px[1]) <= r)
            .map(|(i, _)| i)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// The 3D view as it was when the picture was taken: camera eye (world: x east, y up,
/// z south [m]), orientation, vertical field of view, aspect and the view's rectangle on
/// the picture `[x, y, w, h]` (pixels; the telemetry panel takes the bottom when open).
#[derive(Clone, Debug)]
pub struct View {
    pub eye: [f64; 3],
    pub rot: DQuat,
    pub fov_y: f64,
    pub aspect: f64,
    pub rect: [f64; 4],
    /// The whole picture [pixels].
    pub size: [u32; 2],
}

impl View {
    /// The unit world direction of the camera ray through picture pixel `px` (`None`
    /// when the pixel is not on the 3D view).
    pub fn ray(&self, px: [f64; 2]) -> Option<[f64; 3]> {
        let [rx, ry, rw, rh] = self.rect;
        if rw <= 0.0 || rh <= 0.0 {
            return None;
        }
        let (u, v) = ((px[0] - rx) / rw, (px[1] - ry) / rh);
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        let t = (0.5 * self.fov_y).tan();
        let local = DVec3::new((2.0 * u - 1.0) * t * self.aspect, (1.0 - 2.0 * v) * t, -1.0);
        let d = (self.rot * local).normalize();
        Some([d.x, d.y, d.z])
    }
}

/// Where the ray from `eye` along unit `dir` first meets the ground `h(x, z, y)` (the
/// surface height there for a point at height y), within `max` metres: marched in steps
/// growing with the distance (0.05 m near the camera, at most 2 m), then bisected.
pub fn march(
    eye: [f64; 3],
    dir: [f64; 3],
    max: f64,
    h: impl Fn(f64, f64, f64) -> f64,
) -> Option<[f64; 3]> {
    let at = |t: f64| {
        [
            eye[0] + dir[0] * t,
            eye[1] + dir[1] * t,
            eye[2] + dir[2] * t,
        ]
    };
    let above = |t: f64| {
        let p = at(t);
        p[1] - h(p[0], p[2], p[1])
    };
    if above(0.0) <= 0.0 {
        return Some(eye);
    }
    let mut t0 = 0.0;
    while t0 < max {
        let t1 = (t0 + (0.01 * t0).clamp(0.05, 2.0)).min(max);
        if above(t1) <= 0.0 {
            let (mut lo, mut hi) = (t0, t1);
            for _ in 0..50 {
                let mid = 0.5 * (lo + hi);
                if above(mid) <= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            return Some(at(hi));
        }
        t0 = t1;
    }
    None
}

/// What a note's pixel shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Ground {
    /// The ground point and its distance from the camera [m].
    Hit([f64; 3], f64),
    /// Nothing within `MAX_RAY`: the ray's direction.
    Sky([f64; 3]),
    /// The pixel is not on the 3D view (a panel).
    OffView,
    /// The picture is the globe's: the place on the earth (latitude, longitude), None beside it.
    Globe(Option<[f64; 2]>),
}

/// The ground under picture pixel `px`: the terrain (`h`) along the view's ray.
pub fn ground(view: &View, px: [f64; 2], h: impl Fn(f64, f64, f64) -> f64) -> Ground {
    let Some(dir) = view.ray(px) else {
        return Ground::OffView;
    };
    match march(view.eye, dir, MAX_RAY, h) {
        Some(p) => {
            let d = DVec3::from(p) - DVec3::from(view.eye);
            Ground::Hit(p, d.length())
        }
        None => Ground::Sky(dir),
    }
}

/// `note K: pixel X,Y of WxH; ground x,y,z (D m from the camera); TEXT`.
pub fn note_line(k: usize, pin: &Pin, size: [u32; 2], g: &Ground) -> String {
    let ground = match g {
        Ground::Hit(p, d) => format!(
            "ground {:.2},{:.2},{:.2} ({d:.2} m from the camera)",
            p[0], p[1], p[2]
        ),
        Ground::Sky(r) => format!(
            "ground none (nothing within {MAX_RAY:.0} m; ray direction {:.3},{:.3},{:.3})",
            r[0], r[1], r[2]
        ),
        Ground::OffView => "ground none (not on the 3D view)".to_string(),
        Ground::Globe(Some(_)) => "ground on the globe".to_string(),
        Ground::Globe(None) => "ground none (beside the earth)".to_string(),
    };
    format!(
        "note {k}: pixel {},{} of {}x{}; {ground}; {}",
        pin.px[0].round() as i64,
        pin.px[1].round() as i64,
        size[0],
        size[1],
        one_line(&pin.text)
    )
}

/// `note K lat lng: LAT, LNG`: where note `k`'s ground is on the earth.
pub fn lat_lng_line(k: usize, at: [f64; 2]) -> String {
    format!("note {k} lat lng: {}", crate::picture::lat_lng(at))
}

/// The notes' `.txt`: the screenshot's sidecar, `notes: N`, one line per note, and what
/// the ground points mean.
pub fn notes_text(sidecar: &str, lines: &[String]) -> String {
    let mut s = sidecar.to_string();
    if !s.is_empty() && !s.ends_with('\n') {
        s.push('\n');
    }
    s += &format!("notes: {}\n", lines.len());
    for l in lines {
        s += l;
        s.push('\n');
    }
    s += &format!(
        "note: ground points are where the camera ray through the pixel first meets the \
         terrain surface (in the parking lot the plane y = 0), within {MAX_RAY:.0} m; \
         buildings, walls and other objects are not ray-tested\n"
    );
    s
}

/// `M7_SNAPSHOT_NOTES`: `X,Y,text;X,Y,text` (picture pixels).
pub fn parse_script(v: &str) -> Vec<([f32; 2], String)> {
    v.split(';')
        .filter_map(|n| {
            let mut it = n.splitn(3, ',');
            let x = it.next()?.trim().parse().ok()?;
            let y = it.next()?.trim().parse().ok()?;
            Some(([x, y], it.next().unwrap_or("").to_string()))
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// Note mode

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    /// Frozen, taking notes.
    Active,
    /// Frozen, capturing the picture with the pins.
    Capture,
    /// Running again, copying the clean picture into the notes folder.
    Writing,
}

/// What the screenshot left for note mode.
pub struct Shot {
    pub rec: Record,
    pub view: View,
    /// The globe's view when the picture is of the globe.
    pub globe: Option<crate::globe::View>,
    pub terrain: Arc<dyn m7_physics::Terrain>,
    /// The clean picture's file (native).
    pub clean: Option<PathBuf>,
    /// The toast of a screenshot without notes (as before note mode existed).
    pub toast: String,
}

struct Edit {
    idx: usize,
    buf: String,
    /// The text before this edit (Esc keeps it).
    before: String,
    focus: bool,
    serial: u64,
}

/// Where the set goes and how it went.
struct Out {
    dir: PathBuf,
    base: String,
    problems: Vec<String>,
    clean_done: bool,
    /// What is told of the set once it is written (`since`).
    note: serde_json::Value,
}

#[derive(Resource, Default)]
pub struct NoteMode {
    pub phase: Phase,
    shot: Option<Shot>,
    pins: Pins,
    edit: Option<Edit>,
    serial: u64,
    script: Option<Vec<([f32; 2], String)>>,
    end: bool,
    /// Frames in the current phase (Update) and note-mode frames drawn (egui).
    frames: u32,
    ui_frames: u32,
    clean_captured: Arc<AtomicBool>,
    pins_captured: Arc<AtomicBool>,
    out: Option<Out>,
    /// The game holds still for the notes (over the globe it did before, and does after).
    froze: bool,
}

impl NoteMode {
    pub fn idle(&self) -> bool {
        self.phase == Phase::Idle
    }

    /// The picture is on the screen for its notes.
    pub fn holds(&self) -> bool {
        matches!(self.phase, Phase::Active | Phase::Capture)
    }

    /// Start note mode on a screenshot just taken; `captured` turns true once the clean
    /// picture has been rendered (nothing is drawn over the view before that).
    pub fn begin(&mut self, shot: Shot, captured: Arc<AtomicBool>, test: bool) {
        *self = NoteMode {
            phase: Phase::Active,
            shot: Some(shot),
            serial: self.serial,
            script: test
                .then(|| std::env::var("M7_SNAPSHOT_NOTES").ok())
                .flatten()
                .map(|v| parse_script(&v)),
            clean_captured: captured,
            ..default()
        };
        BUSY.store(true, Ordering::SeqCst);
    }
}

pub struct NotesPlugin;

impl Plugin for NotesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NoteMode>()
            .add_systems(Update, notes_update.after(crate::snapshot::snapshot_system))
            .add_systems(
                bevy_egui::EguiPrimaryContextPass,
                notes_ui.after(crate::drawer::drawer_ui),
            );
    }
}

fn freeze_log(what: &str, sim: &crate::sim::Sim) {
    let p = sim.cars[0].car.cg_position();
    let v = sim.cars[0].car.velocity();
    info!(
        "note mode: {what} at sim tick {} (accumulator {:e} s), car cg {:?} velocity {:?}",
        sim.ticks,
        sim.accumulator(),
        [p.x, p.y, p.z],
        [v.x, v.y, v.z]
    );
}

#[allow(clippy::too_many_arguments)]
fn notes_update(
    mut commands: Commands,
    mut nm: ResMut<NoteMode>,
    mut flags: ResMut<crate::UiFlags>,
    mut vt: ResMut<Time<Virtual>>,
    sim: Res<crate::SimRes>,
    clipboard: Option<ResMut<bevy::clipboard::Clipboard>>,
    mut ui: ResMut<crate::toasts::Toasts>,
    recorder: Res<crate::recorder::Recorder>,
    time: Res<Time>,
) {
    let nm = &mut *nm;
    let now = time.elapsed_secs_f64();
    match nm.phase {
        Phase::Idle => {}
        Phase::Active => {
            if !flags.frozen {
                flags.frozen = true;
                nm.froze = true;
                vt.pause();
                freeze_log("frozen", &sim.0);
            }
            if nm.script.is_some() && nm.clean_captured.load(Ordering::SeqCst) {
                // (The test hook holds the frozen frame a second first, as a person would:
                // the picture with the pins then shows whether anything moved meanwhile.)
                nm.frames += 1;
                if nm.frames < SCRIPT_HOLD {
                    return;
                }
                if let Some(script) = nm.script.take() {
                    for (px, text) in script {
                        let i = nm.pins.add(px);
                        nm.pins.confirm(i, &text);
                    }
                    nm.end = true;
                }
            }
            if !nm.end {
                return;
            }
            nm.end = false;
            if let Some(e) = nm.edit.take() {
                nm.pins.confirm(e.idx, &e.buf);
            }
            let Some(shot) = nm.shot.as_ref() else {
                nm.phase = Phase::Idle;
                return;
            };
            if nm.pins.len() == 0 {
                ui.shown.push((shot.toast.clone(), now + 5.0));
                unfreeze(&mut nm.froze, &mut flags, &mut vt, &sim.0);
                nm.shot = None;
                nm.phase = Phase::Idle;
                BUSY.store(false, Ordering::SeqCst);
                return;
            }
            // Where each pixel meets the ground, as the car feels it.
            let terrain = shot.terrain.clone();
            let h = |x: f64, z: f64, y: f64| terrain.height_near(x, z, y);
            // (Two lines a note, the second where that is on the earth.)
            let lines: Vec<String> = nm
                .pins
                .0
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let px = [p.px[0] as f64, p.px[1] as f64];
                    let g = match shot.globe {
                        Some(v) => Ground::Globe(v.at(px, shot.view.size)),
                        None => ground(&shot.view, px, h),
                    };
                    let at = match &g {
                        Ground::Hit(p, _) => crate::picture::on_earth(&sim.0, [p[0], p[2]]),
                        Ground::Globe(at) => *at,
                        _ => None,
                    };
                    let line = note_line(i + 1, p, shot.view.size, &g);
                    at.map_or(line.clone(), |at| format!("{line}\n{}", lat_lng_line(i + 1, at)))
                })
                .collect();
            for l in lines.iter().flat_map(|l| l.lines()) {
                info!("{l}");
            }
            if cfg!(target_arch = "wasm32") {
                // No files: the location line and the notes to the clipboard.
                let text = format!("{}\n{}", shot.rec.clip_line(), lines.join("\n"));
                let copied = clipboard.is_some_and(|mut c| c.set_text(text.clone()).is_ok());
                let msg = if copied {
                    format!("{} notes copied with the location", lines.len())
                } else {
                    format!("{} notes: {text}", lines.len())
                };
                info!("{msg}");
                ui.shown.push((msg, now + TOAST_S));
                unfreeze(&mut nm.froze, &mut flags, &mut vt, &sim.0);
                nm.shot = None;
                nm.phase = Phase::Idle;
                BUSY.store(false, Ordering::SeqCst);
                return;
            }
            let drive = recorder.last_minute();
            let recorded = drive.is_some();
            let mut out = write_text(shot, &lines, drive, sim.0.aids.traction);
            out.note = serde_json::json!({
                "folder": out.dir.display().to_string(),
                "files": set_files(&out.base, recorded),
                "notes": lines.iter().flat_map(|l| l.lines()).collect::<Vec<_>>(),
                "car": crate::control::status(&sim.0),
            });
            nm.out = Some(out);
            nm.phase = Phase::Capture;
            nm.frames = 0;
        }
        Phase::Capture => {
            nm.frames += 1;
            // (The frame before this one already drew the pins alone.)
            if nm.frames == 1 {
                if let Some(out) = nm.out.as_ref() {
                    spawn_pins_capture(&mut commands, out, &nm.pins_captured);
                }
            }
            let done = nm.pins_captured.load(Ordering::SeqCst);
            if done || nm.frames > WAIT_FRAMES {
                if !done {
                    if let Some(out) = nm.out.as_mut() {
                        out.problems
                            .push("the picture with the pins was not captured".into());
                    }
                }
                unfreeze(&mut nm.froze, &mut flags, &mut vt, &sim.0);
                nm.phase = Phase::Writing;
                nm.frames = 0;
            }
        }
        Phase::Writing => {
            nm.frames += 1;
            let (Some(out), Some(shot)) = (nm.out.as_mut(), nm.shot.as_ref()) else {
                nm.phase = Phase::Idle;
                BUSY.store(false, Ordering::SeqCst);
                return;
            };
            if !out.clean_done {
                match copy_clean(shot, out) {
                    Ok(true) => out.clean_done = true,
                    Ok(false) if nm.frames <= WAIT_FRAMES => return,
                    Ok(false) => {
                        out.problems
                            .push("the clean picture was never written".into());
                        out.clean_done = true;
                    }
                    Err(e) => {
                        out.problems.push(e);
                        out.clean_done = true;
                    }
                }
            }
            let n = nm.pins.len();
            let msg = if out.problems.is_empty() {
                format!(
                    "{n} note{} saved to {} ({})",
                    if n == 1 { "" } else { "s" },
                    out.dir.display(),
                    out.base
                )
            } else {
                format!(
                    "notes ({n}) saved to {} ({}) with problems: {}",
                    out.dir.display(),
                    out.base,
                    out.problems.join("; ")
                )
            };
            if out.problems.is_empty() {
                info!("{msg}");
            } else {
                warn!("{msg}");
            }
            ui.shown.push((msg, now + TOAST_S));
            out.note["problems"] = serde_json::json!(out.problems);
            told(std::mem::take(&mut out.note));
            nm.shot = None;
            nm.out = None;
            nm.phase = Phase::Idle;
            BUSY.store(false, Ordering::SeqCst);
        }
    }
}

fn unfreeze(froze: &mut bool, flags: &mut crate::UiFlags, vt: &mut Time<Virtual>, sim: &crate::sim::Sim) {
    if std::mem::take(froze) {
        flags.frozen = false;
        vt.unpause();
        freeze_log("resumed", sim);
    }
}

/// The files of the set `base` (`recorded`: the drive's too).
fn set_files(base: &str, recorded: bool) -> Vec<String> {
    let all = [".txt", ".png", "-pins.png", ".csv"];
    let n = if recorded { 4 } else { 3 };
    all[..n].iter().map(|end| format!("{base}{end}")).collect()
}

/// The sidecar's line on the drive's file `csv`, `seconds` long: what replays it.
#[cfg(any(test, not(target_arch = "wasm32")))]
fn drive_line(csv: &str, seconds: f64, aids: bool) -> String {
    let raw = if aids { "" } else { " --raw" };
    format!("drive: the {seconds:.0} s before, replayed by 7m --replay {csv}{raw}\n")
}

/// Native: the notes folder, a free base name, the last minute's drive (a recording and its
/// length), the `.txt`. Problems are kept for the toast.
#[cfg(not(target_arch = "wasm32"))]
fn write_text(shot: &Shot, lines: &[String], drive: Option<(String, f64)>, aids: bool) -> Out {
    let dir = notes_dir_here();
    let stem = shot
        .clean
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("shot-{}", shot.rec.stamp));
    let mut out = Out {
        dir: dir.clone(),
        base: stem.clone(),
        problems: Vec::new(),
        clean_done: false,
        note: serde_json::Value::Null,
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        out.problems.push(format!("cannot create the folder: {e}"));
        return out;
    }
    // A free name: never overwrite an earlier set.
    let taken = |b: &str| {
        ["png", "txt", "csv"]
            .iter()
            .any(|x| dir.join(format!("{b}.{x}")).exists())
            || dir.join(format!("{b}-pins.png")).exists()
    };
    let mut n = 1;
    while taken(&out.base) {
        n += 1;
        out.base = format!("{stem}-n{n}");
    }
    let mut sidecar = shot.rec.sidecar();
    if let Some((rows, seconds)) = drive {
        let csv = dir.join(format!("{}.csv", out.base));
        match std::fs::write(&csv, rows) {
            Ok(()) => sidecar += &drive_line(&format!("{}.csv", out.base), seconds, aids),
            Err(e) => {
                let what = format!("cannot write {}: {e}", csv.display());
                out.problems.push(what);
            }
        }
    }
    let txt = dir.join(format!("{}.txt", out.base));
    if let Err(e) = std::fs::write(&txt, notes_text(&sidecar, lines)) {
        out.problems
            .push(format!("cannot write {}: {e}", txt.display()));
    } else {
        info!("notes: {}", txt.display());
    }
    out
}

#[cfg(target_arch = "wasm32")]
fn write_text(_: &Shot, _: &[String], _: Option<(String, f64)>, _: bool) -> Out {
    Out {
        dir: PathBuf::new(),
        base: String::new(),
        problems: vec!["no files in the web build".into()],
        clean_done: true,
        note: serde_json::Value::Null,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_pins_capture(
    commands: &mut Commands,
    out: &Out,
    flag: &Arc<AtomicBool>,
) {
    let path = out.dir.join(format!("{}-pins.png", out.base));
    let flag = flag.clone();
    crate::picture::save(commands, path, move || flag.store(true, Ordering::SeqCst));
}

#[cfg(target_arch = "wasm32")]
fn spawn_pins_capture(
    _: &mut Commands,
    _: &Out,
    flag: &Arc<AtomicBool>,
) {
    flag.store(true, Ordering::SeqCst);
}

/// Copy the clean picture once it is on disk: `Ok(false)` while it is not there yet.
#[cfg(not(target_arch = "wasm32"))]
fn copy_clean(shot: &Shot, out: &Out) -> Result<bool, String> {
    let Some(src) = &shot.clean else {
        return Err("the screenshot itself was not saved".into());
    };
    if !std::fs::metadata(src).is_ok_and(|m| m.len() > 0) {
        return Ok(false);
    }
    let dst = out.dir.join(format!("{}.png", out.base));
    std::fs::copy(src, &dst)
        .map(|_| {
            info!("notes: {}", dst.display());
            true
        })
        .map_err(|e| format!("cannot copy the clean picture to {}: {e}", dst.display()))
}

#[cfg(target_arch = "wasm32")]
fn copy_clean(_: &Shot, _: &Out) -> Result<bool, String> {
    Ok(true)
}

// ---------------------------------------------------------------------------------------
// Drawing

pub(crate) const PIN_R: f32 = 11.0;
const PIN_FILL: egui::Color32 = egui::Color32::from_rgb(222, 52, 36);
const LABEL_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(0, 0, 0, 200);
const BAR_H: f32 = 26.0;

/// Where a label or text box of `size` goes beside the pin at `c`: to its right, or to
/// its left near the right edge; inside the screen.
pub(crate) fn beside(c: egui::Pos2, size: egui::Vec2, screen: egui::Rect) -> egui::Rect {
    let mut x = c.x + PIN_R + 6.0;
    if x + size.x > screen.max.x - 4.0 {
        x = c.x - PIN_R - 6.0 - size.x;
    }
    let x = x.clamp(
        screen.min.x + 4.0,
        (screen.max.x - 4.0 - size.x).max(screen.min.x),
    );
    let y = (c.y - size.y * 0.5).clamp(
        screen.min.y + 2.0,
        (screen.max.y - 2.0 - size.y).max(screen.min.y),
    );
    egui::Rect::from_min_size(egui::pos2(x, y), size)
}

/// The pins and their texts (`skip_label`: the pin whose text box is open).
fn paint_pins(
    painter: &egui::Painter,
    pins: &Pins,
    ppp: f32,
    screen: egui::Rect,
    skip_label: Option<usize>,
) {
    for (i, p) in pins.0.iter().enumerate() {
        let c = screen.min + egui::vec2(p.px[0], p.px[1]) / ppp;
        if Some(i) != skip_label {
            paint_label(painter, c, &p.text, screen);
        }
        paint_pin(painter, c, i + 1);
    }
}

/// The words of the pin at `c`, beside it.
pub(crate) fn paint_label(painter: &egui::Painter, c: egui::Pos2, text: &str, screen: egui::Rect) {
    if text.is_empty() {
        return;
    }
    let g = painter.layout(
        text.to_string(),
        egui::FontId::proportional(15.0),
        egui::Color32::WHITE,
        320.0,
    );
    let r = beside(c, g.size() + egui::vec2(12.0, 8.0), screen);
    painter.rect_filled(r, egui::CornerRadius::same(4), LABEL_BG);
    painter.galley(r.min + egui::vec2(6.0, 4.0), g, egui::Color32::WHITE);
}

/// The mark of pin `n`: wide enough for its number.
pub(crate) fn pin_r(n: usize) -> f32 {
    let digits = n.max(1).ilog10() as f32 + 1.0;
    PIN_R + 4.0 * (digits - 2.0).max(0.0)
}

/// A pin at `c` with its number.
pub(crate) fn paint_pin(painter: &egui::Painter, c: egui::Pos2, n: usize) {
    painter.circle(
        c,
        pin_r(n),
        PIN_FILL,
        egui::Stroke::new(2.0, egui::Color32::WHITE),
    );
    painter.text(
        c,
        egui::Align2::CENTER_CENTER,
        n.to_string(),
        egui::FontId::proportional(14.0),
        egui::Color32::WHITE,
    );
}

/// Note mode's overlay: the bar, the pins and the text box; clicks and keys.
pub(crate) fn notes_ui(
    mut contexts: EguiContexts,
    mut nm: ResMut<NoteMode>,
    mut cap: ResMut<UiCapture>,
    (kb, wheel): (Res<ButtonInput<KeyCode>>, Res<crate::wheel::WheelState>),
) -> Result {
    let nm = &mut *nm;
    if !matches!(nm.phase, Phase::Active | Phase::Capture) {
        return Ok(());
    }
    // The game sees no keys and no mouse while the notes are open.
    cap.keyboard = true;
    cap.pointer = true;
    if !nm.clean_captured.load(Ordering::SeqCst) {
        // The clean picture first: nothing over the view until it is taken.
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let ppp = ctx.pixels_per_point();
    let screen = ctx.content_rect();
    let layer = egui::LayerId::new(egui::Order::Debug, egui::Id::new("note_mode"));
    let painter = ctx.layer_painter(layer);
    if nm.phase == Phase::Capture {
        paint_pins(&painter, &nm.pins, ppp, screen, None);
        return Ok(());
    }
    nm.ui_frames += 1;
    // (Keys of the frame that started note mode do not count.)
    let keys = nm.ui_frames > 1;
    let (esc, f12) = ctx.input(|i| {
        (
            keys && fixed_typed(i, Function::Back),
            keys && fixed_typed(i, Function::Screenshot),
        )
    });
    // The screenshot key by its position, as bound in the Keyboard tab (egui would give
    // the letter of the keyboard layout).
    let given = read_keyboard(&wheel.keys, players(), &kb, false);
    let k = keys && given.shared.pressed.contains(Function::Screenshot);
    egui::Area::new(egui::Id::new("note_mode"))
        .order(egui::Order::Debug)
        .fixed_pos(screen.min)
        .show(&ctx, |ui| {
            let catcher = ui.allocate_rect(screen, egui::Sense::click());
            // The bar.
            let bar = egui::Rect::from_min_max(
                screen.min,
                egui::pos2(screen.max.x, screen.min.y + BAR_H),
            );
            painter.rect_filled(
                bar,
                egui::CornerRadius::ZERO,
                egui::Color32::from_rgba_premultiplied(0, 0, 0, 215),
            );
            painter.text(
                bar.center(),
                egui::Align2::CENTER_CENTER,
                format!(
                    "click to add a note, {} when done",
                    fixed_first(Function::Back)
                ),
                egui::FontId::proportional(14.0),
                egui::Color32::WHITE,
            );
            // A click beside an open text box keeps its text, as Enter does.
            let clicked = catcher.clicked();
            // The open text box.
            let mut closed = false;
            if let Some(e) = nm.edit.as_mut() {
                if let Some(p) = nm.pins.0.get(e.idx) {
                    let c = screen.min + egui::vec2(p.px[0], p.px[1]) / ppp;
                    let r = beside(c, egui::vec2(300.0, 22.0), screen);
                    let te = ui.put(
                        r,
                        egui::TextEdit::singleline(&mut e.buf)
                            .id(egui::Id::new(("note_edit", e.serial)))
                            .hint_text(format!("note ({} keeps it)", fixed_first(Function::Accept)))
                            .desired_width(300.0),
                    );
                    if e.focus {
                        te.request_focus();
                        e.focus = false;
                    }
                    if esc {
                        // Close the box only: the text as it was.
                        let before = e.before.clone();
                        nm.pins.confirm(e.idx, &before);
                        closed = true;
                    } else if te.lost_focus() || clicked || f12 {
                        // Enter, a click elsewhere, or F12 (which also ends).
                        let buf = e.buf.clone();
                        nm.pins.confirm(e.idx, &buf);
                        closed = true;
                    }
                } else {
                    closed = true;
                }
            } else if esc || k || f12 {
                nm.end = true;
            }
            if closed {
                nm.edit = None;
                if f12 {
                    nm.end = true;
                }
            }
            paint_pins(
                &painter,
                &nm.pins,
                ppp,
                screen,
                nm.edit.as_ref().map(|e| e.idx),
            );
            if !nm.end && clicked {
                if let Some(pos) = catcher.interact_pointer_pos() {
                    if nm.edit.is_none() {
                        let px = [(pos.x - screen.min.x) * ppp, (pos.y - screen.min.y) * ppp];
                        let idx = match nm.pins.hit(px, PIN_R * ppp) {
                            Some(i) => i,
                            None => nm.pins.add(px),
                        };
                        nm.serial += 1;
                        nm.edit = Some(Edit {
                            idx,
                            buf: nm.pins.0[idx].text.clone(),
                            before: nm.pins.0[idx].text.clone(),
                            focus: true,
                            serial: nm.serial,
                        });
                    }
                }
            }
        });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pin's mark grows with the digits of its number, not before the third.
    #[test]
    fn a_pins_mark_holds_its_number() {
        assert_eq!([1, 9, 10, 99].map(pin_r), [PIN_R; 4]);
        assert_eq!((pin_r(100), pin_r(999)), (PIN_R + 4.0, PIN_R + 4.0));
        assert_eq!(pin_r(1000), PIN_R + 8.0);
    }

    #[test]
    fn folder_choice() {
        let data = Path::new("/data/7m");
        let yes = |_: &Path| true;
        let no = |_: &Path| false;
        assert_eq!(
            notes_dir(Some("/tmp/h".into()), Some("/Users/x".into()), yes, data),
            PathBuf::from("/tmp/h/7m-notes")
        );
        assert_eq!(
            notes_dir(None, Some("/Users/x".into()), yes, data),
            PathBuf::from("/Users/x/Desktop/7m-notes")
        );
        assert_eq!(
            notes_dir(None, Some("/Users/x".into()), no, data),
            PathBuf::from("/data/7m/7m-notes")
        );
        assert_eq!(
            notes_dir(None, None, yes, data),
            PathBuf::from("/data/7m/7m-notes")
        );
        // An empty M7_HOME counts as unset (as in `paths`).
        assert_eq!(
            notes_dir(Some("".into()), Some("/Users/x".into()), yes, data),
            PathBuf::from("/Users/x/Desktop/7m-notes")
        );
        // Only that Desktop is asked about.
        let only = |p: &Path| p == Path::new("/Users/x/Desktop");
        assert_eq!(
            notes_dir(None, Some("/Users/x".into()), only, data),
            PathBuf::from("/Users/x/Desktop/7m-notes")
        );
    }

    #[test]
    fn renumber_and_delete() {
        let mut p = Pins::default();
        let a = p.add([10.0, 10.0]);
        assert!(p.confirm(a, "first"));
        let b = p.add([100.0, 50.0]);
        assert!(p.confirm(b, "second\nline"));
        let c = p.add([200.0, 80.0]);
        assert!(p.confirm(c, "third"));
        assert_eq!(p.0[1].text, "second line");
        // Edit the second to empty: deleted, the third becomes number 2.
        assert_eq!(p.hit([101.0, 52.0], 11.0), Some(1));
        assert!(!p.confirm(1, "  \n "));
        assert_eq!(p.len(), 2);
        assert_eq!(p.0[1].text, "third");
        assert_eq!(p.hit([101.0, 52.0], 11.0), None);
        assert_eq!(p.hit([199.0, 81.0], 11.0), Some(1));
        // A new pin that is confirmed empty is not kept.
        let d = p.add([300.0, 300.0]);
        assert!(!p.confirm(d, ""));
        assert_eq!(p.len(), 2);
        // Overlapping pins: the later (drawn on top) is hit.
        let e = p.add([12.0, 10.0]);
        p.confirm(e, "on top");
        assert_eq!(p.hit([11.0, 10.0], 11.0), Some(2));
        assert!(!p.confirm(9, "out of range"));
    }

    fn flat_view() -> View {
        // 2 m above the plane y = 0, looking north (-z), level; 90 deg vertical view.
        View {
            eye: [10.0, 2.0, 5.0],
            rot: DQuat::IDENTITY,
            fov_y: std::f64::consts::FRAC_PI_2,
            aspect: 2.0,
            rect: [0.0, 0.0, 200.0, 100.0],
            size: [200, 120],
        }
    }

    #[test]
    fn ray_to_flat_ground() {
        let v = flat_view();
        // Centre: level, straight ahead (-z): never meets the plane.
        let d = v.ray([100.0, 50.0]).unwrap();
        assert!((d[0]).abs() < 1e-12 && d[1].abs() < 1e-12 && (d[2] + 1.0).abs() < 1e-12);
        assert!(matches!(
            ground(&v, [100.0, 50.0], |_, _, _| 0.0),
            Ground::Sky(_)
        ));
        // Bottom edge: 45 deg down: meets y = 0 2 m ahead.
        match ground(&v, [100.0, 100.0], |_, _, _| 0.0) {
            Ground::Hit(p, dist) => {
                assert!((p[0] - 10.0).abs() < 1e-6 && p[1].abs() < 1e-6);
                assert!((p[2] - 3.0).abs() < 1e-6, "{p:?}");
                assert!((dist - 8f64.sqrt()).abs() < 1e-6);
            }
            g => panic!("{g:?}"),
        }
        // Any pixel below the horizon against the exact intersection.
        for (px, py) in [(30.0, 60.0), (170.0, 77.5), (100.0, 51.0), (5.0, 99.0)] {
            let dir = v.ray([px, py]).unwrap();
            let t = -v.eye[1] / dir[1];
            let want = [v.eye[0] + dir[0] * t, 0.0, v.eye[2] + dir[2] * t];
            match ground(&v, [px, py], |_, _, _| 0.0) {
                Ground::Hit(p, d) if t < MAX_RAY => {
                    for i in 0..3 {
                        assert!((p[i] - want[i]).abs() < 1e-6 * t.max(1.0), "{p:?} {want:?}");
                    }
                    assert!((d - t).abs() < 1e-6 * t.max(1.0));
                }
                Ground::Sky(_) if t >= MAX_RAY => {}
                g => panic!("({px},{py}) {g:?} t {t}"),
            }
        }
        // Left edge of the view at mid height: 45 deg * aspect off to the left.
        let d = v.ray([0.0, 50.0]).unwrap();
        assert!((d[0] / -d[2] + 2.0).abs() < 1e-12);
        // Off the 3D view (a panel below it).
        assert_eq!(ground(&v, [100.0, 110.0], |_, _, _| 0.0), Ground::OffView);
        // Turned: yaw 90 deg left looks west (-x).
        let w = View {
            rot: DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2),
            ..v
        };
        let d = w.ray([100.0, 50.0]).unwrap();
        assert!((d[0] + 1.0).abs() < 1e-12);
        // A raised plane (y = 1.5): 0.5 m below the eye.
        match ground(&w, [100.0, 100.0], |_, _, _| 1.5) {
            Ground::Hit(p, _) => assert!((p[0] - 9.5).abs() < 1e-6 && (p[1] - 1.5).abs() < 1e-6),
            g => panic!("{g:?}"),
        }
    }

    #[test]
    fn text_format() {
        let pins = [
            Pin {
                px: [812.4, 455.6],
                text: "kerb\ntoo high".into(),
            },
            Pin {
                px: [10.0, 5.0],
                text: "sky".into(),
            },
            Pin {
                px: [10.0, 890.0],
                text: "panel".into(),
            },
        ];
        let size = [1600, 900];
        let l1 = note_line(
            1,
            &pins[0],
            size,
            &Ground::Hit([-1234.567, 12.3, 456.789], 8.214),
        );
        assert_eq!(
            l1,
            "note 1: pixel 812,456 of 1600x900; ground -1234.57,12.30,456.79 \
             (8.21 m from the camera); kerb too high"
        );
        let l2 = note_line(2, &pins[1], size, &Ground::Sky([0.1, 0.2, -0.97468]));
        assert_eq!(
            l2,
            "note 2: pixel 10,5 of 1600x900; ground none (nothing within 3000 m; ray \
             direction 0.100,0.200,-0.975); sky"
        );
        let l3 = note_line(3, &pins[2], size, &Ground::OffView);
        assert!(l3.ends_with("ground none (not on the 3D view); panel"));
        let side = "picture: shot-1.png\nclipboard: x\n";
        let t = notes_text(side, &[l1.clone(), l2, l3]);
        assert!(t.starts_with(side));
        let rest: Vec<&str> = t[side.len()..].lines().collect();
        assert_eq!(rest[0], "notes: 3");
        assert_eq!(rest[1], l1);
        assert!(rest[4].starts_with("note: ground points are where the camera ray"));
        assert!(rest[4].contains("not ray-tested"));
        assert_eq!(lat_lng_line(2, [38.000_31, 14.278_17]), "note 2 lat lng: 38.000310, 14.278170");
        assert_eq!(rest.len(), 5);
        // Still one `key: value` per line.
        assert!(t.lines().all(|l| l.split_once(": ").is_some()));
    }

    #[test]
    fn the_drives_line_says_how_to_replay_it() {
        assert_eq!(
            drive_line("shot-1.csv", 59.98, false),
            "drive: the 60 s before, replayed by 7m --replay shot-1.csv --raw\n"
        );
        assert!(drive_line("shot-1.csv", 12.0, true).ends_with("--replay shot-1.csv\n"));
    }

    #[test]
    fn a_set_written_is_told_once_counted() {
        let before = since(0)["count"].as_u64().unwrap();
        for i in 0..TOLD as u64 + 2 {
            told(serde_json::json!({ "n": i }));
        }
        let now = before + TOLD as u64 + 2;
        assert_eq!(since(now)["count"], now);
        assert_eq!(since(now)["notes"], serde_json::json!([]));
        assert_eq!(since(now - 2)["notes"], serde_json::json!([{ "n": TOLD }, { "n": TOLD + 1 }]));
        assert_eq!(since(0)["notes"].as_array().unwrap().len(), TOLD);
    }

    #[test]
    fn script() {
        assert_eq!(
            parse_script("800,500,a kerb, too high;10.5,20,sky; bad;3,4"),
            vec![
                ([800.0, 500.0], "a kerb, too high".to_string()),
                ([10.5, 20.0], "sky".to_string()),
                ([3.0, 4.0], String::new()),
            ]
        );
    }
}

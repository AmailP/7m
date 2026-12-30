//! I (the Keyboard tab's screenshot key; F12 too, fixed): a screenshot with its location. Saves the window as the player sees it to
//! `screenshots/shot-YYYYMMDD-HHMMSS.png` in the user data folder (`paths`), a `.txt` next
//! to it saying exactly where the view was (scene and its file, car, camera, quality, a
//! `--shots` line that redraws the view offscreen) and copies a one-line summary to the
//! clipboard. Then the game holds still on that frame in note mode (`notes`): clicks on
//! the picture add numbered notes; leaving it (Esc, the screenshot key or F12) with notes writes the clean
//! picture, one with the pins and a `.txt` with the notes and where each pixel meets the
//! ground to the `7m-notes` folder (on the Desktop, or `$M7_HOME/7m-notes`) and says so
//! in a toast; without notes only the toast. Works while driving, paused and in replay.
//! The web build has no files: it copies the line (with the notes) and shows the toast.
//!
//! `M7_SNAPSHOT_AT_FRAME=N` takes one at frame N of an offscreen run (`--screenshot` /
//! `--shots`; once the streamed scene has settled), for testing without a key press;
//! `M7_SNAPSHOT_NOTES` adds notes to it (see `notes`).

use crate::camera::{CamState, MainCamera};
use crate::controls::driver::read_keyboard;
use crate::controls::players::players;
use crate::picture::{compass, lat_lng};
use crate::views::ViewId;
use crate::{SimRes, UiCapture};
use bevy::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct SnapshotPlugin;

impl Plugin for SnapshotPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, snapshot_system.after(crate::Stage::Camera))
            .add_systems(Last, crate::picture::take)
            .add_plugins(crate::notes::NotesPlugin);
    }
}

/// Everything the sidecar and the clipboard line say about one shot.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// Local date and time, `YYYYMMDD-HHMMSS` (the file stem without `shot-`).
    pub stamp: String,
    /// Local date and time for people, with the UTC offset.
    pub taken: String,
    /// The picture's file name.
    pub png: String,
    pub scene: String,
    pub version: String,
    /// Station along the route [m] and the HUD's road line (road scenes).
    pub station: Option<f64>,
    pub road: Option<String>,
    /// Car (chassis) position, world x east, y up, z south [m], and heading [deg].
    pub car: [f64; 4],
    /// The car on the earth: latitude, longitude [deg], and its compass heading [deg].
    pub car_at: Option<[f64; 2]>,
    pub car_heading: Option<f64>,
    pub cam_mode: String,
    pub eye: [f64; 3],
    /// The camera on the earth: latitude, longitude [deg].
    pub eye_at: Option<[f64; 2]>,
    pub target: [f64; 3],
    pub fov_deg: f64,
    pub quality: String,
    pub fps: f64,
    pub hz: f64,
    /// Replay cursor [s before the pause point] when replaying.
    pub replay: Option<f64>,
    /// Window size (logical pixels), for `--size`.
    pub size: [u32; 2],
    /// The sky's time [Unix s] (`None` where it is always midday).
    pub sky_time: Option<f64>,
    /// The car's lamps, as switched.
    pub lamps: crate::lamps::Switches,
}

/// A sky time as Rome date and time: `(YYYY-MM-DD HH:MM, YYYY-MM-DDTHH:MM)`.
fn sky_stamp(t: f64) -> (String, String) {
    let (day, h, m) = crate::solar::local_hm(t);
    let (y, mo, d) = crate::solar::civil_from_days(day);
    (
        format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}"),
        format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}"),
    )
}

pub(crate) fn f2(v: f64) -> String {
    format!("{v:.2}")
}

pub(crate) fn xyz(v: [f64; 3]) -> String {
    format!("{},{},{}", f2(v[0]), f2(v[1]), f2(v[2]))
}

// (The web build uses the clipboard line only.)
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
impl Record {
    /// The car for `--shots` AT: `X,Z,YAW,free` (no snapping to a lane).
    fn at(&self) -> String {
        format!(
            "{},{},{},free",
            f2(self.car[0]),
            f2(self.car[2]),
            f2(self.car[3])
        )
    }

    /// One `--shots` line that redraws this view offscreen (3D view only, the car hidden).
    pub fn shots_line(&self) -> String {
        let out = self.png.replace(".png", "-repro.png");
        format!(
            "{out} {} look {},{}",
            self.at(),
            xyz(self.eye),
            xyz(self.target)
        )
    }

    /// The same view from the chase camera behind the car (car shown).
    pub fn chase_line(&self) -> String {
        let out = self.png.replace(".png", "-chase.png");
        format!("{out} {} chase", self.at())
    }

    /// A shell command that writes the `--shots` file and runs it.
    pub fn command(&self) -> String {
        let file = self.png.replace(".png", ".shots");
        let time = self
            .sky_time
            .map(|t| format!(" --time {}", sky_stamp(t).1))
            .unwrap_or_default();
        let mut lamps = String::new();
        if self.lamps.on {
            lamps += &format!(" --lights {}", self.lamps.name());
        }
        if let Some(side) = self.lamps.signalling() {
            lamps += &format!(" --signal {side}");
        }
        format!(
            "echo '{}' > {file} && 7m --scene {} --size {}x{}{time}{lamps} --shots {file}",
            self.shots_line(),
            self.scene,
            self.size[0],
            self.size[1]
        )
    }

    /// The compact line for the clipboard (pasted into a chat).
    pub fn clip_line(&self) -> String {
        let at = self.car_at.map_or(String::new(), |p| format!(" at {}", lat_lng(p)));
        format!(
            "7m shot {}{at} car {},{},{} cam {}>{} file {}",
            self.scene,
            f2(self.car[0]),
            f2(self.car[2]),
            f2(self.car[3]),
            xyz(self.eye),
            xyz(self.target),
            self.png
        )
    }

    /// The `.txt` next to the picture: one `key: value` per line.
    pub fn sidecar(&self) -> String {
        let mut l: Vec<(&str, String)> = vec![
            ("picture", self.png.clone()),
            ("taken", self.taken.clone()),
            ("version", self.version.clone()),
            ("scene", self.scene.clone()),
        ];
        if let Some(s) = self.station {
            l.push(("road km", format!("{:.3}", s / 1000.0)));
        }
        if let Some(r) = &self.road {
            l.push(("road", r.clone()));
        }
        l.push((
            "car x y z",
            format!(
                "{} {} {}",
                f2(self.car[0]),
                f2(self.car[1]),
                f2(self.car[2])
            ),
        ));
        l.push(("car yaw deg", f2(self.car[3])));
        l.extend(self.car_at.map(|p| ("car lat lng", lat_lng(p))));
        l.extend(self.car_heading.map(|d| ("car heading", compass(d))));
        if let Some(t) = self.sky_time {
            l.push(("sky time", format!("{} (Rome)", sky_stamp(t).0)));
        }
        let signal = self.lamps.signalling();
        let signal = signal.map_or(String::new(), |s| format!(", signalling {s}"));
        l.push(("lights", self.lamps.name().to_string() + &signal));
        l.push((
            "replay",
            match self.replay {
                Some(t) => format!("yes, {t:.2} s from the pause point"),
                None => "no (live)".into(),
            },
        ));
        l.push(("camera", self.cam_mode.clone()));
        l.push(("camera eye", xyz(self.eye)));
        l.extend(self.eye_at.map(|p| ("camera lat lng", lat_lng(p))));
        l.push(("camera target", xyz(self.target)));
        l.push(("field of view deg", format!("{:.0}", self.fov_deg)));
        l.push(("window", format!("{}x{}", self.size[0], self.size[1])));
        l.push(("quality", self.quality.clone()));
        l.push(("fps", format!("{:.0}", self.fps)));
        l.push(("physics hz", format!("{:.0}", self.hz)));
        l.push(("shots line", self.shots_line()));
        l.push(("shots line chase", self.chase_line()));
        l.push(("command", self.command()));
        l.push((
            "note",
            "the --shots look camera has a 62 deg field of view, no HUD, and hides the car".into(),
        ));
        l.push(("clipboard", self.clip_line()));
        let mut s = String::new();
        for (k, v) in l {
            s += &format!("{k}: {v}\n");
        }
        s
    }
}

/// The cameras the notes need: the HUD's (their viewports are the 3D views' places on the
/// picture) and egui's, which has no view (its target is the whole picture).
type ViewCams<'w, 's> = Query<
    'w,
    's,
    (&'static Camera, Option<&'static ViewId>),
    Or<(
        With<crate::camera::HudCamera>,
        With<bevy_egui::PrimaryEguiContext>,
    )>,
>;

/// Who holds the keyboard when the screenshot key or F12 is pressed.
struct Held {
    /// An egui card or field has it (`UiCapture`).
    keyboard: bool,
    /// The records pane is open.
    pane: bool,
    /// "Who's driving?" is open.
    prompt: bool,
    /// A text field has egui's focus (`esc::Typing`).
    typing: bool,
}

impl Held {
    /// Whether the key starts a screenshot with notes. The cards that hold the keyboard
    /// are commented on all the same: the records pane (either key, unless its driver
    /// field is being typed in) and "Who's driving?" (F12 alone: its letters are the
    /// name's).
    fn takes_notes(&self, key: bool, f12: bool) -> bool {
        (!self.keyboard && key)
            || (self.pane && !self.prompt && !self.typing && key)
            || (self.prompt && f12)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn snapshot_system(
    mut commands: Commands,
    (keys, capture): (Res<ButtonInput<KeyCode>>, Res<UiCapture>),
    sim: Res<SimRes>,
    (rate, gfx): (Res<crate::PhysRate>, Res<crate::quality::Graphics>),
    (rewind, wheel): (Res<crate::telemetry::Rewind>, Res<crate::wheel::WheelState>),
    q_cam: Query<(&ViewId, &Transform, &Projection, &CamState), With<MainCamera>>,
    views: ViewCams,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    (offscreen, sky_clock, quit): (
        Option<Res<crate::camera::OffscreenTarget>>,
        Option<Res<crate::sky_clock::SkyClock>>,
        // (No notes under "Quit 7m?": the card is answered first, also in the frame it
        // opens, before it has the keyboard, `esc`.)
        Option<Res<crate::esc::QuitCard>>,
    ),
    clipboard: Option<ResMut<bevy::clipboard::Clipboard>>,
    // (The cards the player takes notes on: the records pane and "Who's driving?".)
    (globe, pane, prompt, typing): (
        Option<Res<crate::globe::Globe>>,
        Option<Res<crate::records_pane::RecordsPane>>,
        Option<Res<crate::name_prompt::NamePrompt>>,
        Option<Res<crate::esc::Typing>>,
    ),
    mut notes: ResMut<crate::notes::NoteMode>,
    mut frame: Local<u32>,
    mut test_done: Local<bool>,
) {
    *frame += 1;
    // (In note mode the screenshot key and F12 belong to the notes: `UiCapture` has the
    // keyboard. While replaying, a replay key bound to it works the replay only.)
    let f12 = crate::controls::bindings::keyboard()
        .fixed_pressed(&keys, crate::controls::Function::Screenshot);
    let given = read_keyboard(&wheel.keys, players(), &keys, rewind.active);
    let key = f12
        || given
            .shared
            .pressed
            .contains(crate::controls::Function::Screenshot);
    let held = Held {
        keyboard: capture.keyboard,
        pane: pane.is_some_and(|p| p.is_open()),
        prompt: prompt.is_some_and(|p| p.is_open()),
        typing: typing.is_some_and(|t| t.0),
    };
    let pressed = notes.idle() && !quit.is_some_and(|q| q.open) && held.takes_notes(key, f12);
    // The test hook: at frame N, or as soon after it as the streamed scene has settled.
    let test = offscreen.is_some()
        && !*test_done
        && notes.idle()
        && std::env::var("M7_SNAPSHOT_AT_FRAME")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .is_some_and(|n| *frame >= n)
        && (crate::world_view::settled() || *frame > 2000);
    if !pressed && !test {
        return;
    }
    *test_done |= test;
    // The first view's camera, player 1's, and car 0. (Notes in the view clicked in, on
    // its car, are a later step.)
    let Some((_, tf, proj, cam)) = q_cam.iter().find(|c| *c.0 == ViewId::FIRST) else {
        return;
    };
    let s = &sim.0;
    // The car as shown: the replayed one while replaying, else the live one.
    let (pos, yaw) = crate::picture::car(s, Some(&rewind));
    let eye = crate::origin::to_world(tf.translation);
    // (Over the globe the picture is the globe's own camera's.)
    let globe = globe.filter(|g| g.open).map(|g| g.view);
    // 30 m ahead; straight down (top-down) nudged towards the view's up so a camera with
    // a world-up of +Y (the `--shots` look camera) keeps the same heading.
    let fwd = tf.forward().as_vec3();
    let mut tgt = tf.translation + fwd * 30.0;
    if fwd.y.abs() > 0.99 {
        tgt += tf.up().as_vec3() * 0.3;
    }
    let target = crate::origin::to_world(tgt);
    let fov_deg = match proj {
        Projection::Perspective(p) => p.fov.to_degrees() as f64,
        _ => 0.0,
    };
    let station = s
        .roads()
        .and_then(|r| r.along_route(pos[0], pos[2]))
        .map(|on| on.1);
    let size = window
        .single()
        .map(|w| [w.width().round() as u32, w.height().round() as u32])
        .unwrap_or([1600, 900]);
    let (stamp, taken) = now_stamp();
    let mut rec = Record {
        png: format!("shot-{stamp}.png"),
        stamp,
        taken,
        scene: s.scene.key().to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        station,
        road: if rewind.active {
            None
        } else {
            s.route_readout(0)
        },
        car: [pos[0], pos[1], pos[2], yaw.to_degrees()],
        car_at: crate::picture::on_earth(s, [pos[0], pos[2]]),
        car_heading: crate::picture::heading(s, [pos[0], pos[2]], yaw),
        cam_mode: if globe.is_some() {
            "globe".into()
        } else if cam.fixed.is_some() {
            "fixed (--shots look)".into()
        } else {
            cam.mode.label().to_string()
        },
        eye,
        eye_at: globe.map(|v| [v.lat, v.lon]).or_else(|| crate::picture::on_earth(s, [eye[0], eye[2]])),
        target,
        fov_deg,
        quality: gfx.label(),
        fps: rate.fps,
        hz: rate.hz,
        replay: rewind.active.then(|| rewind.cursor_rel()),
        size,
        sky_time: sky_clock
            .filter(|_| crate::sky::supported())
            .map(|c| c.shown(crate::sky_clock::now_unix())),
        lamps: s.cars[0].lamps,
    };
    let captured = Arc::new(AtomicBool::new(false));
    let saved = save(&mut commands, &mut rec, &captured);
    if saved.is_none() {
        rec.png = "none".into();
    }
    // (On iOS Bevy's clipboard stays inside the app: not reported as copied.)
    let copied = clipboard.is_some_and(|mut c| c.set_text(rec.clip_line()).is_ok())
        && !cfg!(target_os = "ios");
    info!("snapshot: {}", rec.clip_line());
    let msg = match (&saved, copied) {
        (Some(name), true) => format!("screenshot saved: {name}, location copied"),
        (Some(name), false) => format!("screenshot saved: {name} (location in its .txt)"),
        (None, true) => "location copied".to_string(),
        (None, false) => format!("location: {}", rec.clip_line()),
    };
    // Note mode: the 3D view as it is now, for the notes' ground points.
    let (mut pic, mut rect) = ([size[0] as f64, size[1] as f64], None);
    for (c, of) in &views {
        if let Some(t) = c.physical_target_size() {
            if of.is_none() {
                pic = [t.x as f64, t.y as f64];
            } else if of == Some(&ViewId::FIRST) {
                rect = Some(match &c.viewport {
                    Some(v) => [
                        v.physical_position.x as f64,
                        v.physical_position.y as f64,
                        v.physical_size.x as f64,
                        v.physical_size.y as f64,
                    ],
                    None => [0.0, 0.0, t.x as f64, t.y as f64],
                });
            }
        }
    }
    let (fov_y, aspect) = match proj {
        Projection::Perspective(p) => (p.fov as f64, p.aspect_ratio as f64),
        _ => (60f64.to_radians(), pic[0] / pic[1].max(1.0)),
    };
    let r = tf.rotation;
    let view = crate::notes::View {
        eye,
        rot: bevy::math::DQuat::from_xyzw(r.x as f64, r.y as f64, r.z as f64, r.w as f64)
            .normalize(),
        fov_y,
        aspect,
        rect: rect.unwrap_or([0.0, 0.0, pic[0], pic[1]]),
        size: [pic[0].round() as u32, pic[1].round() as u32],
    };
    if saved.is_none() {
        // (Nothing to wait for.)
        captured.store(true, Ordering::SeqCst);
    }
    let clean = saved.map(|name| shots_dir().join(name));
    notes.begin(
        crate::notes::Shot {
            rec,
            view,
            globe,
            terrain: s.terrain.clone(),
            clean,
            toast: msg,
        },
        captured,
        test,
    );
}

/// Native: the picture and the sidecar in `screenshots/` (a free name: `-2`, `-3` if two
/// are taken within a second). Returns the picture's file name.
#[cfg(not(target_arch = "wasm32"))]
fn save(
    commands: &mut Commands,
    rec: &mut Record,
    captured: &Arc<AtomicBool>,
) -> Option<String> {
    let dir = shots_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        warn!("snapshot: cannot create {}: {e}", dir.display());
        return None;
    }
    let mut n = 1;
    while dir.join(&rec.png).exists() || dir.join(rec.png.replace(".png", ".txt")).exists() {
        n += 1;
        rec.png = format!("shot-{}-{n}.png", rec.stamp);
    }
    let png = dir.join(&rec.png);
    let txt = png.with_extension("txt");
    if let Err(e) = std::fs::write(&txt, rec.sidecar()) {
        warn!("snapshot: cannot write {}: {e}", txt.display());
        return None;
    }
    let flag = captured.clone();
    crate::picture::save(commands, &png, move || flag.store(true, Ordering::SeqCst));
    info!("snapshot: {} and {}", png.display(), txt.display());
    Some(rec.png.clone())
}

#[cfg(target_arch = "wasm32")]
fn save(
    _: &mut Commands,
    _: &mut Record,
    _: &Arc<AtomicBool>,
) -> Option<String> {
    None
}

/// The screenshots' folder in the user data folder.
fn shots_dir() -> std::path::PathBuf {
    crate::paths::dirs().data.join("screenshots")
}

/// The local time now, as `local_time` writes it: for a file's name, and to be read.
#[cfg(not(target_arch = "wasm32"))]
pub fn now_stamp() -> (String, String) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    local_time(secs)
}

/// (No wall clock in the web build: `SystemTime` is not available there.)
#[cfg(target_arch = "wasm32")]
pub fn now_stamp() -> (String, String) {
    ("web".into(), "unknown".into())
}

#[cfg(not(target_arch = "wasm32"))]
/// Unix time [s] to local (`YYYYMMDD-HHMMSS`, `YYYY-MM-DD HH:MM:SS +HH:MM`).
pub fn local_time(secs: i64) -> (String, String) {
    format_time(secs, utc_offset(secs))
}

#[cfg(not(target_arch = "wasm32"))]
/// Unix time [s] at a UTC offset [s] to (`YYYYMMDD-HHMMSS`, `YYYY-MM-DD HH:MM:SS +HH:MM`).
pub fn format_time(secs: i64, offset: i64) -> (String, String) {
    let t = secs + offset;
    let (days, sod) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (proleptic Gregorian).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let (hh, mm, ss) = (sod / 3600, sod / 60 % 60, sod % 60);
    let sign = if offset < 0 { '-' } else { '+' };
    let oa = offset.abs();
    (
        format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}"),
        format!(
            "{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02} {sign}{:02}:{:02}",
            oa / 3600,
            oa / 60 % 60
        ),
    )
}

/// The local UTC offset [s] at `secs`, from the C library (`localtime_r`).
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
fn utc_offset(secs: i64) -> i64 {
    use std::ffi::{c_char, c_int, c_long};
    // `struct tm` on these systems: nine ints, `tm_gmtoff`, `tm_zone` (spare room after).
    #[repr(C)]
    struct Tm {
        _fields: [c_int; 9],
        gmtoff: c_long,
        _zone: *const c_char,
        _spare: [u64; 8],
    }
    extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    if std::mem::size_of::<c_long>() != 8 {
        return 0;
    }
    let mut tm = Tm {
        _fields: [0; 9],
        gmtoff: 0,
        _zone: std::ptr::null(),
        _spare: [0; 8],
    };
    // SAFETY: `localtime_r` is reentrant and writes one `struct tm` into `tm`, which is at
    // least that large; `secs` is a valid 64-bit `time_t` (64-bit targets only, checked
    // above).
    let r = unsafe { localtime_r(&secs, &mut tm) };
    if r.is_null() {
        0
    } else {
        tm.gmtoff as i64
    }
}

/// Elsewhere: UTC (the offset in the sidecar says so).
#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "linux",
    target_arch = "wasm32"
)))]
fn utc_offset(_secs: i64) -> i64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec() -> Record {
        Record {
            stamp: "20261214-153012".into(),
            taken: "2026-12-14 15:30:12 +01:00".into(),
            png: "shot-20261214-153012.png".into(),
            scene: "world".into(),
            version: "0.1.0".into(),
            station: Some(12_345.6),
            road: Some("km 12.3".into()),
            car: [-1234.567, 12.3, 456.789, 101.25],
            car_at: Some([38.000_31, 14.278_17]),
            car_heading: Some(348.6),
            cam_mode: "chase".into(),
            eye: [-1240.0, 14.5, 460.0],
            eye_at: Some([38.000_28, 14.278_11]),
            target: [-1215.5, 12.25, 442.75],
            fov_deg: 62.0,
            quality: "high (auto)".into(),
            fps: 60.0,
            hz: 1000.0,
            replay: None,
            size: [1600, 900],
            sky_time: Some(crate::solar::unix_from_local(2026, 12, 17, 16, 46)),
            lamps: Default::default(),
        }
    }

    /// The screenshot key and F12 take notes over the records pane (not while its driver
    /// field is typed in) and over "Who's driving?" (F12 only).
    #[test]
    fn notes_are_taken_over_the_pane_and_the_prompt() {
        let held = |keyboard, pane, prompt, typing| Held {
            keyboard,
            pane,
            prompt,
            typing,
        };
        // Nothing holds the keyboard: either key.
        assert!(held(false, false, false, false).takes_notes(true, false));
        // A card or field of another kind holds it: neither.
        assert!(!held(true, false, false, false).takes_notes(true, true));
        // The records pane: either key, not while its driver field is typed in.
        assert!(held(true, true, false, false).takes_notes(true, false));
        assert!(!held(true, true, false, true).takes_notes(true, true));
        // "Who's driving?": F12 only (I is a letter of the name).
        assert!(!held(true, false, true, true).takes_notes(true, false));
        assert!(held(true, false, true, true).takes_notes(true, true));
        // No key, no notes.
        assert!(!held(false, true, true, false).takes_notes(false, false));
    }

    /// The sky's time is in the sidecar and in the command that redraws the view, so the
    /// same sun comes back on another day.
    #[test]
    fn sky_time_travels() {
        let r = rec();
        let s = r.sidecar();
        assert!(s.contains("sky time: 2026-12-17 16:46 (Rome)\n"), "{s}");
        assert!(
            r.command().contains(" --time 2026-12-17T16:46 "),
            "{}",
            r.command()
        );
        let none = Record {
            sky_time: None,
            ..rec()
        };
        assert!(!none.sidecar().contains("sky time"));
        assert!(!none.command().contains("--time"));
    }

    /// So are the car's lamps, when they are on: a view at night is black without them.
    #[test]
    fn the_lamps_travel() {
        let mut r = rec();
        assert!(r.sidecar().contains("\nlights: off\n") && !r.command().contains("--lights"));
        r.lamps = crate::lamps::Switches::parse("low").unwrap();
        r.lamps.push(crate::lamps::Side::Left);
        assert!(r.sidecar().contains("\nlights: low, signalling left\n"));
        assert!(r.command().contains(" --lights low --signal left --shots "));
    }

    #[test]
    fn lines() {
        let r = rec();
        assert_eq!(
            r.shots_line(),
            "shot-20261214-153012-repro.png -1234.57,456.79,101.25,free look \
             -1240.00,14.50,460.00,-1215.50,12.25,442.75"
        );
        assert_eq!(
            r.clip_line(),
            "7m shot world at 38.000310, 14.278170 car -1234.57,456.79,101.25 cam \
             -1240.00,14.50,460.00>-1215.50,12.25,442.75 file shot-20261214-153012.png"
        );
        let s = r.sidecar();
        for want in [
            "scene: world\n",
            "road km: 12.346\n",
            "car x y z: -1234.57 12.30 456.79\n",
            "car yaw deg: 101.25\n",
            "car lat lng: 38.000310, 14.278170\n",
            "car heading: 349°\n",
            "camera lat lng: 38.000280, 14.278110\n",
            "camera target: -1215.50,12.25,442.75\n",
            "command: echo 'shot-20261214-153012-repro.png ",
            "7m --scene world --size 1600x900 --time 2026-12-17T16:46 --shots \
             shot-20261214-153012.shots\n",
        ] {
            assert!(s.contains(want), "{want:?} not in\n{s}");
        }
        // One `key: value` per line.
        assert!(s.lines().all(|l| l.split_once(": ").is_some()));
    }

    /// The emitted line goes through the `--shots` parser to the same car, eye and target.
    #[test]
    fn shots_round_trip() {
        let r = rec();
        let shot = crate::shot_line(&r.shots_line()).expect("parses");
        assert_eq!(shot[0], "shot-20261214-153012-repro.png");
        assert_eq!(shot[2], "look");
        let (e, t) = crate::shot_look(&shot).expect("look");
        for i in 0..3 {
            assert!((e[i] - r.eye[i]).abs() < 0.006, "eye {e:?}");
            assert!((t[i] - r.target[i]).abs() < 0.006, "target {t:?}");
        }
        let at: Vec<f64> = shot[1].split(',').filter_map(|x| x.parse().ok()).collect();
        assert!(shot[1].ends_with(",free"));
        assert!((at[0] - r.car[0]).abs() < 0.006 && (at[1] - r.car[2]).abs() < 0.006);
        assert!((at[2] - r.car[3]).abs() < 0.006);
        let chase = crate::shot_line(&r.chase_line()).expect("parses");
        assert_eq!(chase[2], "chase");
    }

    #[test]
    fn time_format() {
        // 2026-12-14 14:30:12 UTC
        let t = 1_797_258_612;
        assert_eq!(
            format_time(t, 3600),
            (
                "20261214-153012".to_string(),
                "2026-12-14 15:30:12 +01:00".to_string()
            )
        );
        assert_eq!(format_time(0, -5 * 3600).0, "19691231-190000");
        assert_eq!(format_time(951_782_400, 0).0, "20000229-000000");
    }
}

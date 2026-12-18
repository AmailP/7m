//! Telemetry panel (F3) and pause / replay (P).
//!
//! While live, every rendered frame (up to 60 Hz) is recorded into a 5-minute
//! [`rewind::Ring`]. The panel, docked at the bottom of the window, plots the last
//! 10 / 30 / 60 s from it on one time axis with rear slides shaded. Pausing stops the
//! physics and turns the panel into a timeline over the whole buffer: scrub, play at
//! 0.25 / 0.5 / 1x, step frames, jump between slides. The car view, cameras, HUD and
//! (at 1x) the sounds then show the snapshot at the cursor; the live car state is never
//! touched, so resuming continues exactly where the physics stopped.
//!
//! The HUD camera's viewport ends at the top of the panel, so the 3D view's image and the
//! Bevy UI HUD (laid out in that viewport) sit above it; egui draws on its own overlay
//! camera over the whole window.

use crate::car_view::iso_to_transform;
use crate::rewind::{self, ch, Frame, Playhead, Pose, Ring, View, NCH, NLINK};
use crate::sim::Sim;
use crate::{RawInputRes, SimRes, UiCapture, UiFlags};
use bevy::camera::Viewport;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use egui_plot::{Line, LineStyle, Plot, Span, VLine};

pub struct TelemetryPlugin {
    /// Open the panel at start.
    pub open: bool,
    /// Plot window at start [s] (10, 30 or 60).
    pub window_s: f64,
    /// `(frame, seconds)`: at that rendered frame, pause and put the cursor that many
    /// seconds back (screenshots / visual checks without a human).
    pub rewind_at: Option<(u32, f64)>,
}

impl Plugin for TelemetryPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Rewind {
            panel_open: self.open,
            window_s: self.window_s,
            ..default()
        })
        .insert_resource(AutoRewind {
            at: self.rewind_at,
            frame: 0,
        })
        .add_systems(
            Update,
            replay_keys
                .in_set(crate::Stage::Input)
                .after(crate::input::gather_input),
        )
        .add_systems(
            Update,
            record_and_replay
                .in_set(crate::Stage::Physics)
                .after(crate::step_physics),
        )
        .add_systems(
            EguiPrimaryContextPass,
            telemetry_ui.before(crate::drawer::drawer_ui),
        );
    }
}

/// Plot windows offered [s].
pub const WINDOWS: [f64; 3] = [10.0, 30.0, 60.0];
/// A cursor move larger than this re-initialises the chase camera instead of easing [s].
const SNAP_S: f64 = 0.25;
/// Key repeat for frame stepping: delay and rate.
const REPEAT_DELAY: f32 = 0.35;
const REPEAT_HZ: f32 = 30.0;

/// Recorder, replay cursor and panel state.
#[derive(Resource)]
pub struct Rewind {
    pub ring: Ring,
    pub head: Playhead,
    /// Replaying (the sim is paused).
    pub active: bool,
    /// The car at the cursor while replaying (`None` when live or nothing is recorded).
    pub view: Option<View>,
    /// The camera should jump to the shown car this frame instead of easing.
    pub snap_camera: bool,
    pub panel_open: bool,
    /// Panel state before the pause opened it (restored on resume).
    panel_before: bool,
    pub window_s: f64,
    /// Replay: sim time at the right edge of the plots.
    window_end: Option<f64>,
    /// Sim time under the mouse over a plot (last frame).
    hover_t: Option<f64>,
    /// Height of the panel as drawn this frame [logical px]; 0 when closed.
    pub panel_h: f32,
    /// Height chosen by dragging the panel's top edge.
    pref_h: Option<f32>,
    /// The cursor was moved by the user (scrub / step) this frame.
    user_moved: bool,
    last_cursor: f64,
    last_resets: u32,
    last_scene: u32,
    /// The car the buffer was recorded on (`Sim::car_gen`), and whether it drives its
    /// front wheels (the slip-ratio plot then shows those).
    last_car: u32,
    front_drive: bool,
    /// The world the buffer was recorded in.
    pub scene: crate::scene::SceneId,
    hold: f32,
    links: Vec<(
        m7_physics::nalgebra::Point3<f64>,
        m7_physics::nalgebra::Point3<f64>,
    )>,
    /// Seek to this many seconds before the end once replay starts (CLI).
    pending_back: Option<f64>,
}

impl Default for Rewind {
    fn default() -> Self {
        Rewind {
            ring: Ring::default(),
            head: Playhead::default(),
            active: false,
            view: None,
            snap_camera: false,
            panel_open: false,
            panel_before: false,
            window_s: 30.0,
            window_end: None,
            hover_t: None,
            panel_h: 0.0,
            pref_h: None,
            user_moved: false,
            last_cursor: 0.0,
            last_resets: 0,
            last_scene: 0,
            last_car: 0,
            front_drive: false,
            scene: Default::default(),
            hold: 0.0,
            links: Vec::new(),
            pending_back: None,
        }
    }
}

impl Rewind {
    /// The render origin moved: the recorded positions are world coordinates and stay;
    /// the car shown is placed again for the new origin (exactly, not shifted in f32).
    pub fn rebased(&mut self) {
        if self.view.is_some() {
            self.view = self.ring.view_at(self.head.t, crate::origin::get());
        }
    }

    /// The car shown instead of the live one (replaying with something recorded).
    pub fn shown(&self) -> Option<&View> {
        if self.active {
            self.view.as_ref()
        } else {
            None
        }
    }

    /// Replayed sound follows the sample only when playing at 1x.
    pub fn audible(&self) -> bool {
        self.active && self.head.playing && self.head.speed() == 1.0 && self.view.is_some()
    }

    /// Cursor position relative to the end of the buffer (the pause point) [s].
    pub fn cursor_rel(&self) -> f64 {
        self.ring
            .span()
            .map(|(_, t1)| self.head.t - t1)
            .unwrap_or(0.0)
    }

    /// Enters replay at the pause point. The plots open with it on the PC (`touch` false);
    /// on the touch layer they stay closed (the replay bar is the transport there, and the
    /// HUD keeps the whole screen), and so under the name prompt's own pause (no replay
    /// was asked for). The panel's state before is kept for the resume either way.
    pub(crate) fn enter(&mut self, touch: bool) {
        self.active = true;
        self.panel_before = self.panel_open;
        self.panel_open = !touch;
        self.window_end = None;
        self.head.playing = false;
        if let Some((t0, t1)) = self.ring.span() {
            self.head.seek(t1, t0, t1);
            if let Some(back) = self.pending_back.take() {
                self.head.seek(t1 - back, t0, t1);
            }
        }
        self.last_cursor = self.head.t;
        self.snap_camera = true;
    }

    pub(crate) fn apply(&mut self, act: Act) {
        let Some((t0, t1)) = self.ring.span() else {
            return;
        };
        match act {
            Act::Seek(t) => {
                self.head.seek(t, t0, t1);
                self.user_moved = true;
            }
            Act::Step(d) => {
                self.head.playing = false;
                if let Some(t) = self.ring.step_time(self.head.t, d) {
                    self.head.seek(t, t0, t1);
                }
                self.user_moved = true;
            }
            Act::Slide(d) => {
                if let Some(t) = self.ring.slide_start(self.head.t, d) {
                    self.head.seek(t, t0, t1);
                    self.user_moved = true;
                }
            }
            Act::Toggle => self.head.toggle(t0, t1),
            Act::Speed(i) => self.head.speed_idx = i.min(rewind::SPEEDS.len() - 1),
            Act::Faster => self.head.faster(),
            Act::Slower => self.head.slower(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Act {
    Seek(f64),
    Step(i32),
    Slide(i32),
    Toggle,
    Speed(usize),
    Faster,
    Slower,
}

#[derive(Resource)]
struct AutoRewind {
    at: Option<(u32, f64)>,
    frame: u32,
}

// ---------------------------------------------------------------------------------------
// Recording / replay systems

/// One frame of the live car.
fn capture(
    sim: &Sim,
    raw: &crate::shaping::RawInput,
    links: &mut Vec<(
        m7_physics::nalgebra::Point3<f64>,
        m7_physics::nalgebra::Point3<f64>,
    )>,
) -> Frame {
    let car = &sim.car;
    let t = car.telemetry();
    let pose = car.chassis_pose();
    let tf = iso_to_transform(&pose);
    let chassis = Pose {
        p: tf.translation,
        q: tf.rotation,
    };
    let world = [
        pose.translation.vector.x,
        pose.translation.vector.y,
        pose.translation.vector.z,
    ];
    let v = car.velocity();
    let vel = Vec3::new(v.x as f32, v.y as f32, v.z as f32);
    let wheels: [Pose; 4] = std::array::from_fn(|i| {
        let w = iso_to_transform(&car.wheel_pose(i));
        Pose {
            p: w.translation,
            q: w.rotation,
        }
    });
    car.links(links);
    let l: Vec<(Vec3, Vec3)> = links
        .iter()
        .take(NLINK)
        .map(|(a, b)| (crate::car_view::wp3(a), crate::car_view::wp3(b)))
        .collect();
    let vb = pose.rotation.inverse() * v;
    let speed_h = (v.x * v.x + v.z * v.z).sqrt();
    let beta = if (vb.x * vb.x + vb.z * vb.z).sqrt() > 1.0 {
        let b = vb.z.atan2(vb.x.abs()).to_degrees();
        if vb.x < 0.0 {
            (180.0 - b.abs()) * b.signum()
        } else {
            b
        }
    } else {
        0.0
    };
    let c = &sim.controls;
    let w = &t.wheels;
    let mut x = [0f32; NCH];
    x[ch::SPEED] = (t.speed * 3.6) as f32;
    x[ch::GEAR] = t.gear as f32;
    x[ch::RPM] = t.rpm as f32;
    x[ch::THR] = c.throttle as f32;
    x[ch::BRK] = c.brake as f32;
    x[ch::STEER] = c.steer as f32;
    x[ch::HB] = c.handbrake as f32;
    x[ch::RAW_THR] = raw.throttle as f32;
    x[ch::RAW_BRK] = raw.brake as f32;
    x[ch::RAW_STEER] = raw.steer as f32;
    x[ch::RAW_HB] = raw.handbrake as f32;
    x[ch::LAT_G] = t.lat_g as f32;
    x[ch::LONG_G] = t.long_g as f32;
    x[ch::YAW] = t.yaw_rate.to_degrees() as f32;
    x[ch::BETA] = beta as f32;
    for i in 0..4 {
        x[ch::FZ + i] = w[i].fz as f32;
        x[ch::KAPPA + i] = w[i].kappa as f32;
        x[ch::ALPHA + i] = w[i].alpha.to_degrees() as f32;
        x[ch::SLIDING + i] = w[i].sliding as f32;
    }
    x[ch::THR_ACTUAL] = t.throttle_actual as f32;
    x[ch::SPEED_H] = speed_h as f32;
    x[ch::TWIST] = t.frame_twist_deg as f32;
    x[ch::UNDERBODY] = t.underbody_force as f32;
    x[ch::CONTACT] = if sim.stats.active > 0 { 1.0 } else { 0.0 };
    let road = sim.road_position();
    x[ch::ROAD] = road.map_or(f32::NAN, |r| r.0 as f32);
    x[ch::STATION] = road.map_or(f32::NAN, |r| r.1 as f32);
    x[ch::OFFSET] = road.map_or(f32::NAN, |r| r.2 as f32);
    let sliding = crate::hud::rear_sliding(crate::ffb::rear_slip(t).0, speed_h as f32);
    Frame::new(
        sim.ticks as f64 * crate::sim::DT,
        chassis,
        world,
        vel,
        wheels,
        &l,
        x,
        sliding,
    )
}

/// Record while live; while paused advance the play head and interpolate the car.
fn record_and_replay(
    time: Res<Time>,
    sim: Res<SimRes>,
    raw: Res<RawInputRes>,
    mut flags: ResMut<UiFlags>,
    mut rw: ResMut<Rewind>,
    mut auto: ResMut<AutoRewind>,
    mode: Res<crate::touch_view::TouchMode>,
    // ("Who's driving?" pauses with no replay asked for: the plots stay as they were.)
    prompt: Option<Res<crate::name_prompt::NamePrompt>>,
) {
    // Note mode: no recording, the play head stays where it is.
    if flags.frozen {
        return;
    }
    let rw = &mut *rw;
    rw.snap_camera = false;
    auto.frame += 1;
    if let Some((at, back)) = auto.at {
        if auto.frame == at {
            flags.paused = true;
            rw.pending_back = Some(back);
        }
    }
    if flags.paused && !rw.active {
        rw.enter(mode.enabled || prompt.is_some_and(|p| p.pause_is_ours()));
    } else if !flags.paused && rw.active {
        // Back to the live car (untouched while replaying).
        rw.active = false;
        rw.view = None;
        rw.head.playing = false;
        rw.panel_open = rw.panel_before;
        rw.snap_camera = true;
    }

    if !rw.active {
        if sim.0.scene_gen != rw.last_scene {
            // A new world: the old replay would show the car in the wrong place.
            rw.last_scene = sim.0.scene_gen;
            rw.scene = sim.0.scene;
            rw.ring.clear();
        }
        if sim.0.car_gen != rw.last_car {
            // Another car: the old replay would show the wrong one.
            rw.last_car = sim.0.car_gen;
            rw.front_drive = sim.0.car.params().drive.driven_axle == 0;
            rw.ring.clear();
        }
        if sim.0.resets != rw.last_resets {
            rw.last_resets = sim.0.resets;
            rw.ring.mark_gap();
        }
        let t = sim.0.ticks as f64 * crate::sim::DT;
        if rw.ring.wants(t) {
            let f = capture(&sim.0, &raw.0, &mut rw.links);
            rw.ring.push(f);
        }
        return;
    }

    let Some((t0, t1)) = rw.ring.span() else {
        rw.view = None;
        return;
    };
    rw.head.advance(time.delta_secs_f64(), t0, t1);
    let (a, b) = (rw.last_cursor.min(rw.head.t), rw.last_cursor.max(rw.head.t));
    let crossed_gap = match (rw.ring.index_at(a), rw.ring.index_at(b)) {
        (Some(i), Some(j)) if j > i => rw.ring.frames().range(i + 1..=j).any(|f| f.gap),
        _ => false,
    };
    if rw.user_moved || crossed_gap || (rw.head.t - rw.last_cursor).abs() > SNAP_S {
        rw.snap_camera = true;
    }
    rw.user_moved = false;
    rw.last_cursor = rw.head.t;
    rw.view = rw.ring.view_at(rw.head.t, crate::origin::get());
}

/// F3 toggles the panel; while replaying: Space play / pause, Left / Right one frame
/// (held: repeats), [ / ] previous / next slide, Up / Down play speed, Home / End.
/// A replay key bound to the Pause action (Keyboard tab) pauses and resumes instead.
fn replay_keys(
    input: Res<ButtonInput<KeyCode>>,
    capture: Res<UiCapture>,
    time: Res<Time>,
    mut rw: ResMut<Rewind>,
    wheel: Res<crate::wheel::WheelState>,
) {
    let keys = ReplayInput {
        input: &input,
        map: &wheel.keys,
    };
    if capture.keyboard {
        return;
    }
    if input.just_pressed(KeyCode::F3) {
        rw.panel_open = !rw.panel_open;
    }
    if !rw.active {
        return;
    }
    let mut acts = Vec::new();
    if keys.just_pressed(KeyCode::Space) {
        acts.push(Act::Toggle);
    }
    let dir = keys.pressed(KeyCode::ArrowRight) as i32 - keys.pressed(KeyCode::ArrowLeft) as i32;
    if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::ArrowLeft) {
        rw.hold = 0.0;
        acts.push(Act::Step(if keys.just_pressed(KeyCode::ArrowRight) {
            1
        } else {
            -1
        }));
    } else if dir != 0 {
        let before = rw.hold;
        rw.hold += time.delta_secs();
        if rw.hold > REPEAT_DELAY {
            let n = ((rw.hold - REPEAT_DELAY) * REPEAT_HZ) as i32
                - ((before - REPEAT_DELAY).max(0.0) * REPEAT_HZ) as i32;
            for _ in 0..n.min(10) {
                acts.push(Act::Step(dir));
            }
        }
    }
    if keys.just_pressed(KeyCode::BracketLeft) {
        acts.push(Act::Slide(-1));
    }
    if keys.just_pressed(KeyCode::BracketRight) {
        acts.push(Act::Slide(1));
    }
    if keys.just_pressed(KeyCode::ArrowUp) {
        acts.push(Act::Faster);
    }
    if keys.just_pressed(KeyCode::ArrowDown) {
        acts.push(Act::Slower);
    }
    if keys.just_pressed(KeyCode::Home) {
        acts.push(Act::Seek(f64::NEG_INFINITY));
    }
    if keys.just_pressed(KeyCode::End) {
        acts.push(Act::Seek(f64::INFINITY));
    }
    for a in acts {
        rw.apply(a);
    }
}

/// The keyboard as the replay sees it: its keys, less any bound to Pause.
struct ReplayInput<'a> {
    input: &'a ButtonInput<KeyCode>,
    map: &'a crate::keymap::KeyMap,
}

impl ReplayInput<'_> {
    fn pressed(&self, k: KeyCode) -> bool {
        self.map.replay_uses(k) && self.input.pressed(k)
    }

    fn just_pressed(&self, k: KeyCode) -> bool {
        self.map.replay_uses(k) && self.input.just_pressed(k)
    }
}

// ---------------------------------------------------------------------------------------
// Plot data

/// Min / max decimation of `get` over frames `[ia, ib)` to about `cols` columns: at most
/// two points per column, in time order, split into segments at gaps. x = t - `x_ref`.
pub fn decimate(
    frames: &std::collections::VecDeque<Frame>,
    ia: usize,
    ib: usize,
    cols: usize,
    x_ref: f64,
    get: impl Fn(&[f32; NCH]) -> f32,
) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    let ib = ib.min(frames.len());
    if ia >= ib {
        return out;
    }
    let chunk = ((ib - ia) / cols.max(1)).max(1);
    let mut seg: Vec<[f64; 2]> = Vec::new();
    let mut i = ia;
    while i < ib {
        let end = (i + chunk).min(ib);
        // A gap inside the chunk ends the segment before it.
        let split = (i + 1..end).find(|&k| frames[k].gap).unwrap_or(end);
        if frames[i].gap && i != ia && !seg.is_empty() {
            out.push(std::mem::take(&mut seg));
        }
        let (mut lo, mut hi) = (i, i);
        for k in i..split {
            let v = get(&frames[k].ch);
            if v < get(&frames[lo].ch) {
                lo = k;
            }
            if v > get(&frames[hi].ch) {
                hi = k;
            }
        }
        let (p, q) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        seg.push([frames[p].t - x_ref, get(&frames[p].ch) as f64]);
        if q != p {
            seg.push([frames[q].t - x_ref, get(&frames[q].ch) as f64]);
        }
        i = split;
    }
    if !seg.is_empty() {
        out.push(seg);
    }
    out
}

#[derive(Clone, Copy)]
enum YRange {
    Fixed(f64, f64),
    /// Data range, always including `[lo, hi]`; `sym`: symmetric about zero.
    Auto {
        lo: f64,
        hi: f64,
        sym: bool,
    },
}

struct Series {
    name: &'static str,
    unit: &'static str,
    colour: egui::Color32,
    get: fn(&[f32; NCH]) -> f32,
    decimals: usize,
    dashed: bool,
}

struct PlotSpec {
    key: &'static str,
    series: &'static [Series],
    y: YRange,
}

const C_YEL: egui::Color32 = egui::Color32::from_rgb(255, 205, 40);
const C_BLUE: egui::Color32 = egui::Color32::from_rgb(90, 170, 255);
const C_GREEN: egui::Color32 = egui::Color32::from_rgb(80, 220, 110);
const C_RED: egui::Color32 = egui::Color32::from_rgb(255, 85, 70);
const C_ORANGE: egui::Color32 = egui::Color32::from_rgb(255, 150, 40);
const C_VIOLET: egui::Color32 = egui::Color32::from_rgb(200, 130, 255);
const C_CYAN: egui::Color32 = egui::Color32::from_rgb(80, 225, 225);
const C_GREY: egui::Color32 = egui::Color32::from_rgb(190, 192, 205);

const fn s(
    name: &'static str,
    unit: &'static str,
    colour: egui::Color32,
    get: fn(&[f32; NCH]) -> f32,
    decimals: usize,
) -> Series {
    Series {
        name,
        unit,
        colour,
        get,
        decimals,
        dashed: false,
    }
}
const fn sd(
    name: &'static str,
    unit: &'static str,
    colour: egui::Color32,
    get: fn(&[f32; NCH]) -> f32,
    decimals: usize,
) -> Series {
    Series {
        name,
        unit,
        colour,
        get,
        decimals,
        dashed: true,
    }
}

const PLOTS: [PlotSpec; 8] = [
    PlotSpec {
        key: "speed",
        series: &[s("speed", " km/h", C_YEL, |c| c[ch::SPEED], 0)],
        y: YRange::Auto {
            lo: 0.0,
            hi: 40.0,
            sym: false,
        },
    },
    PlotSpec {
        key: "inputs",
        series: &[
            s("thr", "", C_GREEN, |c| c[ch::THR], 2),
            s("brk", "", C_RED, |c| c[ch::BRK], 2),
            s("steer", "", C_BLUE, |c| c[ch::STEER], 2),
            sd("raw steer", "", C_GREY, |c| c[ch::RAW_STEER], 2),
        ],
        y: YRange::Fixed(-1.08, 1.08),
    },
    PlotSpec {
        key: "slip",
        series: &[
            s("body slip", " deg", C_ORANGE, |c| c[ch::BETA], 1),
            s("yaw rate", " deg/s", C_CYAN, |c| c[ch::YAW], 0),
        ],
        y: YRange::Auto {
            lo: -20.0,
            hi: 20.0,
            sym: true,
        },
    },
    PlotSpec {
        key: "alpha",
        series: &[
            s(
                "front slip angle",
                " deg",
                C_BLUE,
                |c| 0.5 * (c[ch::ALPHA] + c[ch::ALPHA + 1]),
                1,
            ),
            s(
                "rear",
                " deg",
                C_ORANGE,
                |c| 0.5 * (c[ch::ALPHA + 2] + c[ch::ALPHA + 3]),
                1,
            ),
        ],
        y: YRange::Auto {
            lo: -10.0,
            hi: 10.0,
            sym: true,
        },
    },
    PlotSpec {
        key: "kappa",
        series: &[
            s("rear slip ratio L", "", C_VIOLET, |c| c[ch::KAPPA + 2], 2),
            s("R", "", C_CYAN, |c| c[ch::KAPPA + 3], 2),
        ],
        y: YRange::Auto {
            lo: -0.3,
            hi: 0.3,
            sym: false,
        },
    },
    PlotSpec {
        key: "g",
        series: &[
            s("lat", " g", C_BLUE, |c| c[ch::LAT_G], 2),
            s("long", " g", C_GREEN, |c| c[ch::LONG_G], 2),
        ],
        y: YRange::Fixed(-1.6, 1.6),
    },
    PlotSpec {
        key: "fz",
        series: &[
            s("load FL", "", C_BLUE, |c| c[ch::FZ], 0),
            s("FR", "", C_CYAN, |c| c[ch::FZ + 1], 0),
            s("RL", "", C_ORANGE, |c| c[ch::FZ + 2], 0),
            s("RR", " N", C_YEL, |c| c[ch::FZ + 3], 0),
        ],
        y: YRange::Auto {
            lo: 0.0,
            hi: 4000.0,
            sym: false,
        },
    },
    PlotSpec {
        key: "rpm",
        series: &[
            s("rpm", "", C_ORANGE, |c| c[ch::RPM], 0),
            sd("gear x1000", "", C_GREY, |c| c[ch::GEAR] * 1000.0, 0),
        ],
        y: YRange::Fixed(-1100.0, 8200.0),
    },
];

/// The slip-ratio plot of a front-driven car: the driven front wheels.
const KAPPA_FRONT: PlotSpec = PlotSpec {
    key: "kappa",
    series: &[
        s("front slip ratio L", "", C_VIOLET, |c| c[ch::KAPPA], 2),
        s("R", "", C_CYAN, |c| c[ch::KAPPA + 1], 2),
    ],
    y: YRange::Auto {
        lo: -0.3,
        hi: 0.3,
        sym: false,
    },
};

/// Plot `i` for a car that drives its front (`front`) or its rear wheels.
fn plot_spec(i: usize, front: bool) -> &'static PlotSpec {
    if front && PLOTS[i].key == "kappa" {
        &KAPPA_FRONT
    } else {
        &PLOTS[i]
    }
}

fn y_bounds(spec: &PlotSpec, segs: &[Vec<Vec<[f64; 2]>>]) -> (f64, f64) {
    match spec.y {
        YRange::Fixed(a, b) => (a, b),
        YRange::Auto { lo, hi, sym } => {
            let (mut a, mut b) = (lo, hi);
            for p in segs.iter().flatten().flatten() {
                if p[1].is_finite() {
                    a = a.min(p[1]);
                    b = b.max(p[1]);
                }
            }
            if sym {
                let m = a.abs().max(b.abs());
                (a, b) = (-m, m);
            }
            let pad = (b - a) * 0.06;
            (a - pad, b + pad)
        }
    }
}

fn fmt_value(sr: &Series, v: f32) -> String {
    if sr.key_is_gear() {
        return match v.round() as i32 / 1000 {
            -1 => "R".into(),
            0 => "N".into(),
            g => g.to_string(),
        };
    }
    let x = format!("{:.*}", sr.decimals, v);
    // No "-0" / "-0.0".
    let x = if x.starts_with('-') && x[1..].chars().all(|c| c == '0' || c == '.') {
        x[1..].to_string()
    } else {
        x
    };
    format!("{x}{}", sr.unit)
}

impl Series {
    fn key_is_gear(&self) -> bool {
        self.name.starts_with("gear")
    }
}

/// Where the shown car is: road station and offset on a road scene, else x / z.
fn place(scene: crate::scene::SceneId, v: &View) -> String {
    let c = &v.ch;
    if c[ch::STATION].is_finite() {
        format!(
            "{} road {} {:.0} m {:+.1} m",
            scene.key(),
            c[ch::ROAD] as i32,
            c[ch::STATION],
            c[ch::OFFSET]
        )
    } else {
        format!("{} x {:.0} z {:.0}", scene.key(), v.world[0], v.world[2])
    }
}

// ---------------------------------------------------------------------------------------
// UI

const PANEL: egui::Color32 = egui::Color32::from_rgba_premultiplied(10, 12, 20, 245);
const DIM: egui::Color32 = egui::Color32::from_rgb(150, 155, 175);
const SLIDE_FILL: egui::Color32 = egui::Color32::from_rgba_premultiplied(70, 34, 6, 70);
const CURSOR: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);

/// Right edge of the HUD's bottom-left tacho panel [px] (the replayed-input indicator
/// sits next to it, left of the pedal panel).
const HUD_TACHO_RIGHT: f32 = 276.0;

#[allow(clippy::too_many_arguments)]
pub(crate) fn telemetry_ui(
    mut contexts: EguiContexts,
    mut rw: ResMut<Rewind>,
    mut flags: ResMut<UiFlags>,
    wheel: Res<crate::wheel::WheelState>,
    mut cams: Query<&mut Camera, With<crate::camera::HudCamera>>,
    mode: Res<crate::touch_view::TouchMode>,
    // (The touch layer's own pauses: no replayed-input panel under them.)
    touch_help: Option<Res<crate::touch_menu::TouchHelp>>,
    touch_menu: Option<Res<crate::touch_menu::TouchMenu>>,
    // ("Who's driving?" pauses too: no replayed-input panel under it.)
    prompt: Option<Res<crate::name_prompt::NamePrompt>>,
) -> Result {
    let pause_hint = wheel.keys.hint(crate::keymap::Action::Pause);
    let ctx = contexts.ctx_mut()?.clone();
    let screen = ctx.content_rect();
    let rw = &mut *rw;
    let mut acts: Vec<Act> = Vec::new();
    let mut pause: Option<Option<f64>> = None;
    let mut resume = false;
    let mut panel_h = 0.0;
    if rw.panel_open && screen.height() > 300.0 {
        let default_h = (screen.height() * 0.34).clamp(220.0, 330.0);
        let h = rw
            .pref_h
            .unwrap_or(default_h)
            .clamp(170.0, (screen.height() * 0.7).max(170.0));
        panel_h = h;
        // Under the panel (where the HUD's viewport, and the 3D view's, end) the window
        // kept its clear colour, the painted sky's horizon, which shows through the
        // panel's last few percent. The real sky clears to black (`world.rs`), so that
        // backdrop is painted here, for the panel to look the same over either.
        let [r, g, b] = crate::world::HORIZON.map(|c| (c * 255.0).round() as u8);
        ctx.layer_painter(egui::LayerId::background()).rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(screen.left(), screen.bottom() - h),
                screen.right_bottom(),
            ),
            0.0,
            egui::Color32::from_rgb(r, g, b),
        );
        egui::Area::new(egui::Id::new("telemetry_panel"))
            .anchor(egui::Align2::LEFT_BOTTOM, [0.0, 0.0])
            .order(egui::Order::Middle)
            .movable(false)
            .constrain(false)
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 8,
                        top: 0,
                        bottom: 4,
                    })
                    .show(ui, |ui| {
                        ui.set_width(screen.width() - 16.0);
                        ui.set_height(h - 4.0);
                        panel(ui, rw, h, &mut acts, &mut pause, &mut resume, &pause_hint);
                    });
            });
    }
    rw.panel_h = panel_h;
    for a in acts {
        rw.apply(a);
    }
    if let Some(at) = pause {
        // Pause from the panel (button or a click on a plot while live); the cursor goes
        // where the click was once replay starts.
        flags.paused = true;
        if let (Some(t), Some((_, t1))) = (at, rw.ring.span()) {
            rw.pending_back = Some(t1 - t);
        }
    }
    if resume {
        flags.paused = false;
    }
    let pause_only = crate::touch_menu::ui_pause_only(touch_help.as_deref(), touch_menu.as_deref())
        || prompt.is_some_and(|p| p.pause_is_ours());
    if let Some(v) = rw
        .shown()
        .filter(|_| crate::hud::replay_tag_shows(true, pause_only))
    {
        // Bottom-left corner: on the PC beside the tacho, above the panel; on the touch
        // layer above the dials, which sit above the replay bar there.
        let at = if mode.enabled {
            let (x, from_bottom) = crate::touch::hud_place_replay(
                mode.layout.screen,
                mode.insets,
                &mode.layout,
                mode.scale,
            )
            .1;
            [x, -from_bottom]
        } else {
            [HUD_TACHO_RIGHT + 10.0, -(panel_h + 16.0)]
        };
        inputs_overlay(&ctx, v, at, wheel.settings.lock_deg);
    }

    // 3D view above the panel.
    let ppp = ctx.pixels_per_point();
    for mut cam in &mut cams {
        let want = match cam.physical_target_size() {
            Some(size) if panel_h > 0.0 => {
                let ph = (panel_h * ppp).round() as u32;
                (size.y > ph + 64).then(|| (UVec2::ZERO, UVec2::new(size.x, size.y - ph)))
            }
            _ => None,
        };
        let have = cam
            .viewport
            .as_ref()
            .map(|v| (v.physical_position, v.physical_size));
        if have != want {
            cam.viewport = want.map(|(p, s)| Viewport {
                physical_position: p,
                physical_size: s,
                ..default()
            });
        }
    }
    Ok(())
}

fn panel(
    ui: &mut egui::Ui,
    rw: &mut Rewind,
    h: f32,
    acts: &mut Vec<Act>,
    pause: &mut Option<Option<f64>>,
    resume: &mut bool,
    pause_hint: &str,
) {
    // Resize grip along the top edge.
    let w = ui.available_width();
    let (grip, resp) = ui.allocate_exact_size(egui::vec2(w, 7.0), egui::Sense::drag());
    let hot = resp.hovered() || resp.dragged();
    ui.painter().rect_filled(
        egui::Rect::from_center_size(grip.center(), egui::vec2(60.0, 3.0)),
        2.0,
        if hot { C_YEL } else { DIM.gamma_multiply(0.6) },
    );
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if resp.dragged() {
        rw.pref_h = Some(h - resp.drag_delta().y);
    }
    if resp.double_clicked() {
        rw.pref_h = None;
    }

    let span = rw.ring.span();
    // Header.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(egui::RichText::new("TELEMETRY").strong().color(C_YEL));
        for wnd in WINDOWS {
            if ui
                .selectable_label(rw.window_s == wnd, format!("{wnd:.0} s"))
                .clicked()
            {
                rw.window_s = wnd;
                rw.window_end = None;
            }
        }
        ui.separator();
        if rw.active {
            ui.label(egui::RichText::new("REPLAY").strong().color(C_RED));
            if ui
                .button("[ slide")
                .on_hover_text("previous slide start ([)")
                .clicked()
            {
                acts.push(Act::Slide(-1));
            }
            if ui
                .button("< frame")
                .on_hover_text("one frame back (Left)")
                .clicked()
            {
                acts.push(Act::Step(-1));
            }
            let play = if rw.head.playing { "pause" } else { "play" };
            if ui
                .button(egui::RichText::new(play).strong())
                .on_hover_text("play / pause (Space)")
                .clicked()
            {
                acts.push(Act::Toggle);
            }
            if ui
                .button("frame >")
                .on_hover_text("one frame forward (Right)")
                .clicked()
            {
                acts.push(Act::Step(1));
            }
            if ui
                .button("slide ]")
                .on_hover_text("next slide start (])")
                .clicked()
            {
                acts.push(Act::Slide(1));
            }
            ui.separator();
            for (i, sp) in rewind::SPEEDS.iter().enumerate() {
                if ui
                    .selectable_label(rw.head.speed_idx == i, format!("{sp}x"))
                    .on_hover_text("play speed (Up / Down)")
                    .clicked()
                {
                    acts.push(Act::Speed(i));
                }
            }
            ui.separator();
            ui.label(
                egui::RichText::new(format!("{:+.2} s", rw.cursor_rel()))
                    .monospace()
                    .color(egui::Color32::WHITE),
            );
            if ui
                .button(egui::RichText::new(format!("resume live{pause_hint}")).color(C_GREEN))
                .clicked()
            {
                *resume = true;
            }
        } else {
            if ui.button(format!("pause + replay{pause_hint}")).clicked() {
                *pause = Some(None);
            }
            ui.label(
                egui::RichText::new("click a plot or the timeline to replay from there")
                    .color(DIM)
                    .small(),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("close (F3)").clicked() {
                rw.panel_open = false;
            }
            if let Some(v) = span.and_then(|(_, t1)| {
                rw.ring
                    .view_at(if rw.active { rw.head.t } else { t1 }, crate::origin::get())
            }) {
                ui.label(
                    egui::RichText::new(place(rw.scene, &v))
                        .color(DIM)
                        .small()
                        .monospace(),
                );
            }
            if let Some((t0, t1)) = span {
                let secs = (t1 - t0).max(0.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{}:{:02} recorded, {:.1} MB",
                        (secs / 60.0) as u32,
                        (secs % 60.0) as u32,
                        rw.ring.bytes() as f64 / 1.0e6
                    ))
                    .color(DIM)
                    .small(),
                );
            }
        });
    });

    let Some((t0, t1)) = span else {
        ui.label(egui::RichText::new("nothing recorded yet: drive!").color(DIM));
        return;
    };

    // Plot window.
    let wnd = rw.window_s;
    let end = if rw.active {
        let c = rw.head.t;
        let mut e = rw.window_end.unwrap_or(t1);
        if c > e || c < e - wnd {
            e = c + wnd * 0.5;
        }
        e = e.min(t1).max((t0 + wnd).min(t1));
        rw.window_end = Some(e);
        e
    } else {
        t1
    };
    let start = end - wnd;
    let cursor = rw.active.then_some(rw.head.t);

    // Timeline over the whole buffer.
    {
        let (r, resp) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 12.0),
            egui::Sense::click_and_drag(),
        );
        let p = ui.painter_at(r);
        p.rect_filled(r, 3.0, egui::Color32::from_rgb(34, 37, 52));
        let len = (t1 - t0).max(1e-6);
        let x_of = |t: f64| r.left() + ((t - t0) / len) as f32 * r.width();
        for (a, b) in rw.ring.slides() {
            let (xa, xb) = (x_of(*a), x_of(*b).max(x_of(*a) + 1.5));
            p.rect_filled(
                egui::Rect::from_x_y_ranges(xa..=xb, r.y_range()),
                0.0,
                C_ORANGE.gamma_multiply(0.8),
            );
        }
        let wr = egui::Rect::from_x_y_ranges(x_of(start.max(t0))..=x_of(end), r.y_range());
        p.rect_stroke(
            wr,
            2.0,
            egui::Stroke::new(1.0, egui::Color32::from_gray(200)),
            egui::StrokeKind::Inside,
        );
        if let Some(c) = cursor {
            let x = x_of(c);
            p.line_segment(
                [egui::pos2(x, r.top()), egui::pos2(x, r.bottom())],
                egui::Stroke::new(2.0, CURSOR),
            );
        }
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.is_pointer_button_down_on() || resp.clicked() {
                let t = t0 + ((pos.x - r.left()) / r.width()).clamp(0.0, 1.0) as f64 * len;
                if rw.active {
                    acts.push(Act::Seek(t));
                    rw.window_end = None;
                } else if resp.clicked() || resp.drag_started() {
                    *pause = Some(Some(t));
                }
            }
        }
        resp.on_hover_text("whole recording (orange: rear slides, box: plotted window); click or drag to replay there");
    }
    ui.add_space(2.0);

    // Plots: 2 columns x 4 rows sharing one time axis (x = seconds before the end).
    let frames = rw.ring.frames();
    let ia = rw.ring.index_at(start).unwrap_or(0);
    let ib = rw
        .ring
        .index_at(end)
        .map(|i| i + 2)
        .unwrap_or(0)
        .min(frames.len());
    let readout_t = rw.hover_t.or(cursor).unwrap_or(t1);
    let readout = rw
        .ring
        .view_at(readout_t, crate::origin::get())
        .map(|v| v.ch);
    let gap = 6.0;
    let avail = ui.available_size();
    let col_w = ((avail.x - gap) / 2.0).floor();
    let rows = 4;
    let row_h = ((avail.y - gap * (rows as f32 - 1.0)) / rows as f32)
        .floor()
        .max(24.0);
    let slides: Vec<(f64, f64)> = rw
        .ring
        .slides()
        .iter()
        .filter(|r| r.1 >= start && r.0 <= end)
        .copied()
        .collect();
    let mut hover = None;
    let mut press = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        for col in 0..2 {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                for row in 0..rows {
                    let spec = plot_spec(col * rows + row, rw.front_drive);
                    let ctx = PlotCtx {
                        frames,
                        ia,
                        ib,
                        x_ref: t1,
                        x_range: (start - t1, end - t1),
                        cursor: cursor.map(|c| c - t1),
                        hover: rw.hover_t.map(|c| c - t1),
                        slides: &slides,
                        readout: readout.as_ref(),
                        size: egui::vec2(col_w, row_h),
                        x_axis: row == rows - 1,
                    };
                    let (hv, pr) = plot(ui, spec, &ctx);
                    hover = hover.or(hv);
                    press = press.or(pr);
                }
            });
        }
    });
    rw.hover_t = hover;
    if let Some((t, first)) = press {
        if rw.active {
            acts.push(Act::Seek(t));
        } else if first {
            *pause = Some(Some(t));
        }
    }
}

struct PlotCtx<'a> {
    frames: &'a std::collections::VecDeque<Frame>,
    ia: usize,
    ib: usize,
    x_ref: f64,
    x_range: (f64, f64),
    cursor: Option<f64>,
    hover: Option<f64>,
    slides: &'a [(f64, f64)],
    readout: Option<&'a [f32; NCH]>,
    size: egui::Vec2,
    x_axis: bool,
}

/// One plot; returns the sim time under the mouse and, while the button is down on it,
/// the time pressed (with whether the press just started).
fn plot(ui: &mut egui::Ui, spec: &PlotSpec, c: &PlotCtx) -> (Option<f64>, Option<(f64, bool)>) {
    let cols = (c.size.x as usize).max(16);
    let segs: Vec<Vec<Vec<[f64; 2]>>> = spec
        .series
        .iter()
        .map(|sr| decimate(c.frames, c.ia, c.ib, cols, c.x_ref, sr.get))
        .collect();
    let (ya, yb) = y_bounds(spec, &segs);
    let (xa, xb) = c.x_range;
    // Time grid: labelled every 2 / 5 / 10 s for the 10 / 30 / 60 s windows.
    let steps = match xb - xa {
        w if w <= 15.0 => [0.5, 1.0, 2.0],
        w if w <= 40.0 => [1.0, 2.0, 5.0],
        _ => [2.0, 5.0, 10.0],
    };
    let resp = Plot::new(("tele", spec.key))
        .width(c.size.x)
        .height(c.size.y)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .allow_axis_zoom_drag(false)
        .show_x(false)
        .show_y(false)
        .show_crosshair(false)
        .grid_color(egui::Color32::from_gray(120))
        .grid_fade(0.6)
        .show_axes([c.x_axis, true])
        .y_axis_min_width(40.0)
        .x_grid_spacer(egui_plot::uniform_grid_spacer(move |_| steps))
        .x_axis_formatter(|m, _| format!("{:.0} s", m.value))
        .y_axis_formatter(|m, _| {
            let v = m.value;
            if v.abs() >= 1000.0 {
                format!("{:.0}k", v / 1000.0)
            } else if m.step_size < 0.1 {
                format!("{v:.2}")
            } else if m.step_size < 1.0 {
                format!("{v:.1}")
            } else {
                format!("{v:.0}")
            }
        })
        .show(ui, |pui| {
            pui.set_plot_bounds_x(xa..=xb);
            pui.set_plot_bounds_y(ya..=yb);
            for (a, b) in c.slides {
                pui.span(
                    Span::new("", (a - c.x_ref)..=(b - c.x_ref + 1.0 / 60.0)).fill(SLIDE_FILL),
                );
            }
            if ya < 0.0 && yb > 0.0 {
                pui.hline(
                    egui_plot::HLine::new("", 0.0)
                        .color(egui::Color32::from_gray(90))
                        .width(1.0),
                );
            }
            for (sr, ss) in spec.series.iter().zip(segs) {
                for seg in ss {
                    let mut l = Line::new(sr.name, seg)
                        .color(sr.colour)
                        .width(1.4)
                        .allow_hover(false);
                    if sr.dashed {
                        l = l.style(LineStyle::Dashed { length: 6.0 });
                    }
                    pui.line(l);
                }
            }
            if let Some(h) = c.hover {
                pui.vline(
                    VLine::new("", h)
                        .color(egui::Color32::from_gray(150))
                        .width(1.0)
                        .allow_hover(false),
                );
            }
            if let Some(x) = c.cursor {
                pui.vline(
                    VLine::new("", x)
                        .color(CURSOR)
                        .width(1.6)
                        .allow_hover(false),
                );
            }
        });
    // Legend with the values at the readout time, top-left inside the plot.
    let frame = *resp.transform.frame();
    let painter = ui.painter_at(frame);
    let font = egui::FontId::proportional(11.5);
    let mut x = frame.left() + 4.0;
    let y = frame.top() + 2.0;
    let galleys: Vec<_> = spec
        .series
        .iter()
        .map(|sr| {
            let v = c
                .readout
                .map(|r| fmt_value(sr, (sr.get)(r)))
                .unwrap_or_default();
            painter.layout_no_wrap(format!("{} {}", sr.name, v), font.clone(), sr.colour)
        })
        .collect();
    let total: f32 = galleys.iter().map(|g| g.size().x + 10.0).sum();
    painter.rect_filled(
        egui::Rect::from_min_size(egui::pos2(x - 3.0, y - 1.0), egui::vec2(total, 15.0)),
        3.0,
        egui::Color32::from_black_alpha(215),
    );
    for g in galleys {
        let w = g.size().x;
        painter.galley(egui::pos2(x, y), g, egui::Color32::WHITE);
        x += w + 10.0;
    }

    let r = &resp.response;
    let to_t = |p: egui::Pos2| resp.transform.value_from_position(p).x + c.x_ref;
    let hover = r.hover_pos().filter(|p| frame.contains(*p)).map(to_t);
    let press = if r.is_pointer_button_down_on() || r.clicked() {
        r.interact_pointer_pos()
            .map(|p| (to_t(p), r.drag_started() || r.clicked()))
    } else {
        None
    };
    (hover, press)
}

/// Replayed driver inputs (raw): a small steering wheel turned by the steering input and
/// throttle / brake bars, its bottom-left corner at `at` from the screen's [pt].
fn inputs_overlay(ctx: &egui::Context, v: &View, at: [f32; 2], lock_deg: f32) {
    let raw_steer = v.ch[ch::RAW_STEER];
    let steer = v.ch[ch::STEER];
    let half = lock_deg.max(90.0) * 0.5;
    egui::Area::new(egui::Id::new("replay_inputs"))
        .anchor(egui::Align2::LEFT_BOTTOM, at)
        .order(egui::Order::Middle)
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_premultiplied(12, 14, 23, 210))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::hover());
                        let p = ui.painter_at(r.expand(2.0));
                        let c = r.center();
                        let rad = 27.0;
                        let at = |deg: f32, k: f32| {
                            let a = deg.to_radians();
                            c + egui::vec2(a.sin(), -a.cos()) * rad * k
                        };
                        let ang = raw_steer * half;
                        p.circle_stroke(
                            c,
                            rad,
                            egui::Stroke::new(5.0, egui::Color32::from_gray(40)),
                        );
                        p.circle_stroke(
                            c,
                            rad,
                            egui::Stroke::new(2.0, egui::Color32::from_gray(170)),
                        );
                        for d in [90.0, 180.0, 270.0] {
                            p.line_segment(
                                [c, at(ang + d, 0.92)],
                                egui::Stroke::new(3.0, egui::Color32::from_gray(150)),
                            );
                        }
                        p.circle_filled(c, 6.0, egui::Color32::from_gray(60));
                        // Top mark: driver input; blue tick: steering sent to the rack.
                        p.line_segment(
                            [at(ang, 0.78), at(ang, 1.18)],
                            egui::Stroke::new(4.0, C_YEL),
                        );
                        p.line_segment(
                            [at(steer * half, 1.08), at(steer * half, 1.3)],
                            egui::Stroke::new(2.5, C_BLUE),
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(egui::RichText::new("REPLAYED INPUT").small().color(DIM));
                            ui.label(
                                egui::RichText::new(format!("wheel {:+.0} deg", ang))
                                    .monospace()
                                    .color(C_YEL),
                            );
                            bar(ui, "thr", v.ch[ch::RAW_THR], C_GREEN);
                            bar(ui, "brk", v.ch[ch::RAW_BRK], C_RED);
                            if v.ch[ch::RAW_HB] > 0.05 {
                                ui.label(egui::RichText::new("handbrake").small().color(C_ORANGE));
                            }
                        });
                    });
                });
        });
}

fn bar(ui: &mut egui::Ui, label: &str, v: f32, colour: egui::Color32) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).small().monospace().color(DIM));
        let (r, _) = ui.allocate_exact_size(egui::vec2(80.0, 9.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 2.0, egui::Color32::from_rgb(38, 40, 56));
        let f =
            egui::Rect::from_min_size(r.min, egui::vec2(r.width() * v.clamp(0.0, 1.0), r.height()));
        p.rect_filled(f, 2.0, colour);
        ui.label(egui::RichText::new(format!("{:.2}", v)).small().monospace());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(n: usize, gap_at: Option<usize>) -> Ring {
        let mut r = Ring::default();
        for k in 0..n {
            if Some(k) == gap_at {
                r.mark_gap();
            }
            let mut c = [0f32; NCH];
            c[ch::SPEED] = if k % 2 == 0 { k as f32 } else { -(k as f32) };
            let p = Pose {
                p: Vec3::ZERO,
                q: Quat::IDENTITY,
            };
            r.push(Frame::new(
                k as f64 / 60.0,
                p,
                [0.0; 3],
                Vec3::ZERO,
                [p; 4],
                &[],
                c,
                false,
            ));
        }
        r
    }

    #[test]
    fn decimation_keeps_extremes_and_splits_at_gaps() {
        let r = ring(3600, None);
        let segs = decimate(r.frames(), 0, 3600, 400, 0.0, |c| c[ch::SPEED]);
        assert_eq!(segs.len(), 1);
        let pts = &segs[0];
        assert!(pts.len() <= 2 * 400 + 2, "{}", pts.len());
        let max = pts.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        let min = pts.iter().map(|p| p[1]).fold(f64::MAX, f64::min);
        assert_eq!((max, min), (3598.0, -3599.0));
        assert!(pts.windows(2).all(|w| w[1][0] >= w[0][0]), "time order");
        // Few frames: all of them.
        assert_eq!(
            decimate(r.frames(), 10, 20, 400, 0.0, |c| c[ch::SPEED])[0].len(),
            10
        );
        // A gap splits the line.
        let r = ring(600, Some(300));
        let segs = decimate(r.frames(), 0, 600, 100, 0.0, |c| c[ch::SPEED]);
        assert_eq!(segs.len(), 2);
        assert!(segs[0].last().unwrap()[0] < 300.0 / 60.0 && segs[1][0][0] >= 300.0 / 60.0 - 1e-9);
        // Empty / out of range.
        assert!(decimate(r.frames(), 5, 5, 100, 0.0, |c| c[ch::SPEED]).is_empty());
    }

    #[test]
    fn entering_replay_opens_the_plots_on_pc() {
        let mut rw = Rewind::default();
        rw.enter(false);
        assert!(rw.active && rw.panel_open);
    }

    #[test]
    fn entering_replay_keeps_the_plots_closed_on_touch() {
        let mut rw = Rewind::default();
        rw.enter(true);
        assert!(rw.active && !rw.panel_open);
    }

    #[test]
    fn values_format() {
        let gear = &PLOTS[7].series[1];
        assert_eq!(fmt_value(gear, 3000.0), "3");
        assert_eq!(fmt_value(gear, 0.0), "N");
        assert_eq!(fmt_value(gear, -1000.0), "R");
        assert_eq!(fmt_value(&PLOTS[0].series[0], 82.4), "82 km/h");
        assert_eq!(fmt_value(&PLOTS[2].series[0], -12.34), "-12.3 deg");
        assert_eq!(fmt_value(&PLOTS[2].series[1], -0.3), "0 deg/s");
        assert_eq!(fmt_value(&PLOTS[2].series[0], -0.04), "0.0 deg");
    }
}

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
//! A reset (any move of the car: `SimCar::resets`) is a gap in the recording, passed in both
//! directions. The two sides can be kilometres apart, so what is kept round the car (the
//! render origin, the scene's chunks, the world's bricks) is kept round the car shown
//! ([`Rewind::place`]), and play waits at a place whose ground is still being read. Another
//! car or another scene starts the recording again, and the replay says so ([`Cut`]).
//!
//! The HUD camera's viewport ends at the top of the panel, so the 3D view's image and the
//! Bevy UI HUD (laid out in that viewport) sit above it; egui draws on its own overlay
//! camera over the whole window.

use crate::car_view::iso_to_transform;
use crate::controls::driver::in_use;
use crate::controls::players::players;
use crate::controls::{bindings, Function};
use crate::keymap::fixed_label;
use crate::rewind::{self, ch, Frame, Playhead, Pose, Ring, View, NCH, NLINK};
use crate::sim::Sim;
use crate::{SimRes, UiCapture, UiFlags};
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
                .after(crate::input::act),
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

/// The car recorded and replayed: player 1's. (One buffer for now: a later step of the
/// split screen gives each car its own.)
pub const RECORDED_CAR: usize = 0;

/// How long play waits at a place for its ground to be read, and the return to the live car
/// for that car's [s], before they go on over the far field. Assumed, not measured: long
/// enough for a slow machine's chunks; a brick that cannot be fetched must not stop the
/// replay for good.
const GROUND_WAIT: f64 = 10.0;
/// How far the live car may be moved while it waits for its ground before its new place
/// has the whole wait [m]. Design choice, assumed: a waiting car stands still, so any move
/// beyond a few centimetres of float is a Go, a jump or a reset.
const WAIT_MOVED_M: f64 = 1.0;

/// Why the recording starts where it does: what it cannot be replayed across.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// Another car: the frames before are another model's.
    Car,
    /// Another scene, or the scene read again: the frames before are another ground's.
    Scene,
}

impl Cut {
    /// "since the car changed".
    pub fn since(self) -> &'static str {
        match self {
            Cut::Car => "since the car changed",
            Cut::Scene => "since the scene changed",
        }
    }
}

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
    /// What the recording was started again for, while its start is still kept.
    cut: Option<Cut>,
    /// Replaying: the ground at the car shown is still being read, and how long play has
    /// waited for it [s].
    pub ground_missing: bool,
    waited: f64,
    /// `GROUND_WAIT` (a test's own).
    pub(crate) give_up: f64,
    /// Asked back to the live car: it is shown, and the game stays paused until the ground
    /// round it is there again (at once, unless the replay was shown far from it).
    leaving: bool,
    /// Where the live car's wait is for: moved from there (Go, a jump), the wait starts again.
    wait_at: Option<[f64; 3]>,
    /// The cursor was moved by the user (scrub / step) this frame.
    user_moved: bool,
    last_cursor: f64,
    last_resets: u32,
    last_scene: u32,
    /// The car the buffer was recorded on (`SimCar::car_gen`), and whether it drives its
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
            cut: None,
            ground_missing: false,
            waited: 0.0,
            wait_at: None,
            give_up: GROUND_WAIT,
            leaving: false,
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

    /// Car `i` as recorded, shown instead of the live one: `shown`, for the car the buffer
    /// was recorded on.
    pub fn shown_of(&self, i: usize) -> Option<&View> {
        self.shown().filter(|_| i == RECORDED_CAR)
    }

    /// Where the car shown is (world) and its velocity [m/s]: the replayed one's while
    /// replaying, else the live one's. What is drawn is kept round this place.
    pub fn place(&self, sim: &Sim) -> ([f64; 3], [f64; 3]) {
        if let Some(v) = self.shown() {
            return (v.world, v.vel.as_dvec3().to_array());
        }
        let car = &sim.cars[RECORDED_CAR].car;
        let (p, v) = (car.chassis_pose().translation.vector, car.velocity());
        ([p.x, p.y, p.z], [v.x, v.y, v.z])
    }

    /// Replayed sound follows the sample only when playing at 1x (and not while play waits
    /// for the ground).
    pub fn audible(&self) -> bool {
        self.active
            && self.head.playing
            && self.head.speed() == 1.0
            && self.view.is_some()
            && !self.waiting()
    }

    /// Play, or the live car, is held for the ground at the car shown.
    fn waiting(&self) -> bool {
        self.ground_missing && self.waited < self.give_up
    }

    /// Back to the live car (untouched while replaying): it is shown from now on, and
    /// driven once the ground round it is there.
    pub fn to_live(&mut self) {
        if !self.active || self.leaving {
            return;
        }
        self.leaving = true;
        self.waited = 0.0;
        self.wait_at = None;
        self.view = None;
        self.head.playing = false;
        self.snap_camera = true;
    }

    /// The live car is shown and waits for its ground.
    pub fn leaving(&self) -> bool {
        self.leaving
    }

    /// What the recording starts after, while its start is kept: the car or the scene
    /// changed there, and the replay goes no further back.
    pub fn starts_after(&self) -> Option<Cut> {
        self.cut
    }

    /// The cursor is at the recording's start (or nothing is recorded).
    pub fn at_start(&self) -> bool {
        self.ring.span().is_none_or(|(t0, _)| self.head.t <= t0)
    }

    /// The recording starts again: the frames so far cannot be shown any more.
    fn start_again(&mut self, why: Cut) {
        // (Nothing recorded: the run's own car and scene, chosen before the first frame.)
        if self.ring.span().is_some() || self.cut.is_some() {
            self.cut = Some(why);
        }
        self.ring.clear();
        self.view = None;
        self.ground_missing = false;
        self.waited = 0.0;
        self.head.playing = false;
        self.snap_camera = true;
    }

    /// Another car or another scene since the last frame, driving or paused (the drawer and
    /// the control channel change them in a pause too).
    fn follow_changes(&mut self, sim: &Sim) {
        let car = &sim.cars[RECORDED_CAR];
        if car.car_gen != self.last_car {
            self.last_car = car.car_gen;
            self.front_drive = car.car.params().drive.driven_axle == 0;
            self.start_again(Cut::Car);
        }
        if sim.scene_gen != self.last_scene {
            self.last_scene = sim.scene_gen;
            self.scene = sim.scene;
            self.start_again(Cut::Scene);
        }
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
    /// HUD keeps the whole screen), and so under a card's own pause (`esc::CardPause`: no replay
    /// was asked for). The panel's state before is kept for the resume either way.
    pub(crate) fn enter(&mut self, touch: bool) {
        self.active = true;
        self.leaving = false;
        self.waited = 0.0;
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
        let Some((t0, t1)) = self.ring.span().filter(|_| !self.leaving) else {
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
pub(crate) struct AutoRewind {
    at: Option<(u32, f64)>,
    frame: u32,
}

// ---------------------------------------------------------------------------------------
// Recording / replay systems

/// One frame of the live car.
fn capture(
    sim: &Sim,
    raw: &crate::controls::shaping::RawInput,
    links: &mut Vec<(
        m7_physics::nalgebra::Point3<f64>,
        m7_physics::nalgebra::Point3<f64>,
    )>,
) -> Frame {
    let car = &sim.cars[0].car;
    let t = car.telemetry();
    let pose = car.chassis_pose();
    let at = pose.translation.vector;
    let world = [at.x, at.y, at.z];
    // Measured from the chassis, not from the render origin: in the frame of a far reset the
    // origin is still kilometres away, where f32 has steps of millimetres.
    let near =
        |x: f64, y: f64, z: f64| Vec3::new((x - at.x) as f32, (y - at.y) as f32, (z - at.z) as f32);
    let chassis = Pose {
        p: Vec3::ZERO,
        q: iso_to_transform(&pose).rotation,
    };
    let v = car.velocity();
    let vel = Vec3::new(v.x as f32, v.y as f32, v.z as f32);
    let wheels: [Pose; 4] = std::array::from_fn(|i| {
        let w = car.wheel_pose(i);
        let p = w.translation.vector;
        Pose {
            p: near(p.x, p.y, p.z),
            q: iso_to_transform(&w).rotation,
        }
    });
    car.links(links);
    let l: Vec<(Vec3, Vec3)> = links
        .iter()
        .take(NLINK)
        .map(|(a, b)| (near(a.x, a.y, a.z), near(b.x, b.y, b.z)))
        .collect();
    let vb = pose.rotation.inverse() * v;
    let speed_h = (v.x * v.x + v.z * v.z).sqrt();
    let beta = body_slip_deg(vb.x, vb.z);
    let c = &sim.cars[0].controls;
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
    x[ch::CONTACT] = if sim.cars[0].stats.active > 0 {
        1.0
    } else {
        0.0
    };
    let road = sim.road_position(0);
    x[ch::ROAD] = road.map_or(f32::NAN, |r| r.0 as f32);
    x[ch::STATION] = road.map_or(f32::NAN, |r| r.1 as f32);
    x[ch::OFFSET] = road.map_or(f32::NAN, |r| r.2 as f32);
    x[ch::TRANSFER] = crate::transfer_lever::index(sim.cars[0].car.transfer_place()) as f32;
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
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_and_replay(
    time: Res<Time>,
    mut sim: ResMut<SimRes>,
    seat: Res<crate::controls::Seat>,
    mut flags: ResMut<UiFlags>,
    mut rw: ResMut<Rewind>,
    mut auto: ResMut<AutoRewind>,
    mode: Res<crate::touch_view::TouchMode>,
    // (A card's own pause, "Who's driving?", the records pane, the quit card: no replay
    // asked for, the plots stay as they were.)
    cards: crate::esc::CardPause,
    bricks: Option<Res<crate::world_view::WorldView>>,
    menu: Option<Res<crate::touch_menu::TouchMenu>>,
) {
    // Note mode: no recording, the play head stays where it is.
    if flags.frozen {
        return;
    }
    let rw = &mut *rw;
    rw.snap_camera = false;
    // (set again below while the live car waits for its ground)
    flags.waiting = false;
    auto.frame += 1;
    if let Some((at, back)) = auto.at {
        if auto.frame == at {
            flags.paused = true;
            rw.pending_back = Some(back);
        }
    }
    let there = |sim: &Sim, p| ground_there(sim, bricks.as_deref(), p);
    let dt = time.delta_secs_f64();
    rw.follow_changes(&sim.0);
    if flags.paused && !rw.active {
        rw.enter(mode.enabled || cards.ours());
    } else if rw.leaving && rw.waiting() && (!flags.paused || menu.is_some_and(|m| m.open)) {
        // P again, or the menu, while the live car waits: the replay is back, paused. (Only
        // while the wait holds the pause: a card held on after it lets go to the drive.)
        rw.leaving = false;
        rw.waited = 0.0;
        rw.user_moved = true;
        flags.paused = true;
    } else if !flags.paused {
        rw.to_live();
    }
    if rw.leaving {
        let (p, _) = rw.place(&sim.0);
        // (the live car moved while it waits, Go or a jump: its new place has the whole wait)
        if rw
            .wait_at
            .is_none_or(|q| (q[0] - p[0]).hypot(q[2] - p[2]) > WAIT_MOVED_M)
        {
            rw.waited = 0.0;
            rw.wait_at = Some(p);
        }
        rw.ground_missing = !there(&sim.0, p);
        // (the wait is a pause: the run's clock, the recorder and the sound hold with it;
        // a card open in it holds the pause on when the wait ends, `UiFlags::card_takes`,
        // the live car shown: the card closed, it drives at once, with no wait again)
        flags.waiting = rw.waiting();
        flags.paused = flags.waiting || cards.open();
        if flags.paused {
            if flags.waiting {
                rw.waited += dt;
            }
            read_round(&mut sim.0, p);
            return;
        }
        rw.leaving = false;
        rw.wait_at = None;
        rw.active = false;
        rw.panel_open = rw.panel_before;
        rw.snap_camera = true;
    }

    if !rw.active {
        rw.ground_missing = false;
        if sim.0.cars[0].resets != rw.last_resets {
            rw.last_resets = sim.0.cars[0].resets;
            rw.ring.mark_gap();
        }
        let t = sim.0.ticks as f64 * crate::sim::DT;
        if rw.ring.wants(t) {
            let f = capture(&sim.0, &seat.frame().raw, &mut rw.links);
            rw.ring.push(f);
            // (Full length: its start is where the oldest frames were let go.)
            if rw
                .ring
                .span()
                .is_some_and(|(t0, t1)| t1 - t0 > rewind::SECONDS - 1.0)
            {
                rw.cut = None;
            }
        }
        return;
    }

    let Some((t0, t1)) = rw.ring.span() else {
        rw.view = None;
        let (p, _) = rw.place(&sim.0);
        read_round(&mut sim.0, p);
        return;
    };
    // Play waits for the ground at the car shown (after a reset or a scrub to another place).
    // (Another place scrubbed to: its ground has the whole wait.)
    if rw.user_moved {
        rw.waited = 0.0;
    }
    let hold = rw.waiting();
    rw.head.advance(if hold { 0.0 } else { dt }, t0, t1);
    let (a, b) = (rw.last_cursor.min(rw.head.t), rw.last_cursor.max(rw.head.t));
    let crossed_gap = match (rw.ring.index_at(a), rw.ring.index_at(b)) {
        (Some(i), Some(j)) if j > i => rw.ring.frames().range(i + 1..=j).any(|f| f.gap),
        _ => false,
    };
    if rw.user_moved || crossed_gap || (rw.head.t - rw.last_cursor).abs() > SNAP_S {
        rw.snap_camera = true;
        rw.waited = 0.0;
    }
    rw.user_moved = false;
    rw.last_cursor = rw.head.t;
    rw.view = rw.ring.view_at(rw.head.t, crate::origin::get());
    let (p, _) = rw.place(&sim.0);
    read_round(&mut sim.0, p);
    rw.ground_missing = !there(&sim.0, p);
    if !rw.ground_missing {
        rw.waited = 0.0;
    } else if rw.head.playing {
        rw.waited += dt;
    }
}

/// The world's bricks read round the car shown, at `p` (world), and round the live one,
/// which can be reset or changed meanwhile: paused, the simulation asks for none.
fn read_round(sim: &mut Sim, p: [f64; 3]) {
    if let Some(w) = sim.world.clone() {
        let live = sim.ground_place();
        w.pump_round(&[[p[0], p[2]], live], &mut sim.layout);
    }
}

/// Whether the ground at `p` (world) is there to be seen: the world's bricks in memory and drawn; the lot's always is.
fn ground_there(
    sim: &Sim,
    bricks: Option<&crate::world_view::WorldView>,
    p: [f64; 3],
) -> bool {
    let at = [p[0], p[2]];
    match &sim.world {
        Some(w) => w.ready_near(at) && bricks.is_none_or(|b| b.there(w, at)),
        None => true,
    }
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
    if capture.keyboard {
        return;
    }
    if bindings::keyboard().fixed_pressed(&input, Function::Telemetry) {
        rw.panel_open = !rw.panel_open;
    }
    if !rw.active {
        return;
    }
    let keys = ReplayInput {
        input: &input,
        map: in_use(&wheel.keys, players()),
    };
    let mut acts = Vec::new();
    if keys.just_pressed(Function::ReplayPlay) {
        acts.push(Act::Toggle);
    }
    let dir =
        keys.pressed(Function::ReplayForward) as i32 - keys.pressed(Function::ReplayBack) as i32;
    if keys.just_pressed(Function::ReplayForward) || keys.just_pressed(Function::ReplayBack) {
        rw.hold = 0.0;
        acts.push(Act::Step(if keys.just_pressed(Function::ReplayForward) {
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
    if keys.just_pressed(Function::ReplayPrevSlide) {
        acts.push(Act::Slide(-1));
    }
    if keys.just_pressed(Function::ReplayNextSlide) {
        acts.push(Act::Slide(1));
    }
    if keys.just_pressed(Function::ReplayFaster) {
        acts.push(Act::Faster);
    }
    if keys.just_pressed(Function::ReplaySlower) {
        acts.push(Act::Slower);
    }
    if keys.just_pressed(Function::ReplayFirst) {
        acts.push(Act::Seek(f64::NEG_INFINITY));
    }
    if keys.just_pressed(Function::ReplayLast) {
        acts.push(Act::Seek(f64::INFINITY));
    }
    for a in acts {
        rw.apply(a);
    }
}

/// The keyboard as the replay sees it: its keys, less any a player has for Pause.
struct ReplayInput<'a> {
    input: &'a ButtonInput<KeyCode>,
    map: crate::keymap::KeyMap,
}

impl ReplayInput<'_> {
    fn pressed(&self, f: Function) -> bool {
        self.any_key(f, |k| self.input.pressed(k))
    }

    fn just_pressed(&self, f: Function) -> bool {
        self.any_key(f, |k| self.input.just_pressed(k))
    }

    /// Whether one of the keys that give `f` is `down`.
    fn any_key(&self, f: Function, down: impl Fn(KeyCode) -> bool) -> bool {
        let mut fixed = bindings::keyboard().fixed(f).iter().map(|b| b.key);
        fixed.any(|k| self.map.replay_uses(k) && down(k))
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
            "{} {:.0} m along its road, {:+.1} m",
            scene.key(),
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
    mut huds: Query<(&crate::views::ViewId, &mut Camera), With<crate::camera::HudCamera>>,
    mode: Res<crate::touch_view::TouchMode>,
    // (A card's own pause: no replayed-input panel under it, `esc::CardPause`.)
    cards: crate::esc::CardPause,
    ffb: Option<Res<crate::ffb::FfbRes>>,
) -> Result {
    // Force feedback on for an open wheel: its clipping share, for the header.
    let clip = ffb
        .filter(|f| f.status.device.is_some() && f.clip_shown)
        .map(|f| f.clip_share);
    let pause_hint = wheel.keys.hint(Function::Pause);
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
                        panel(
                            ui,
                            rw,
                            h,
                            &mut acts,
                            &mut pause,
                            &mut resume,
                            &pause_hint,
                            clip,
                        );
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
    let pause_only = cards.ours();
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

    // The views above the panel.
    let ppp = ctx.pixels_per_point();
    crate::views::lay_out(&mut huds, (panel_h * ppp).round() as u32);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn panel(
    ui: &mut egui::Ui,
    rw: &mut Rewind,
    h: f32,
    acts: &mut Vec<Act>,
    pause: &mut Option<Option<f64>>,
    resume: &mut bool,
    pause_hint: &str,
    clip: Option<f32>,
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
    let cut = rw.starts_after();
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
            let tip = |what: &str, f: Function| format!("{what} ({})", fixed_label(f));
            if ui
                .button("[ slide")
                .on_hover_text(tip("previous slide start", Function::ReplayPrevSlide))
                .clicked()
            {
                acts.push(Act::Slide(-1));
            }
            if ui
                .button("< frame")
                .on_hover_text(tip("one frame back", Function::ReplayBack))
                .clicked()
            {
                acts.push(Act::Step(-1));
            }
            let play = if rw.head.playing { "pause" } else { "play" };
            if ui
                .button(egui::RichText::new(play).strong())
                .on_hover_text(tip("play / pause", Function::ReplayPlay))
                .clicked()
            {
                acts.push(Act::Toggle);
            }
            if ui
                .button("frame >")
                .on_hover_text(tip("one frame forward", Function::ReplayForward))
                .clicked()
            {
                acts.push(Act::Step(1));
            }
            if ui
                .button("slide ]")
                .on_hover_text(tip("next slide start", Function::ReplayNextSlide))
                .clicked()
            {
                acts.push(Act::Slide(1));
            }
            ui.separator();
            for (i, sp) in rewind::SPEEDS.iter().enumerate() {
                if ui
                    .selectable_label(rw.head.speed_idx == i, format!("{sp}x"))
                    .on_hover_text(format!(
                        "play speed ({} / {})",
                        fixed_label(Function::ReplayFaster),
                        fixed_label(Function::ReplaySlower)
                    ))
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
            if rw.ground_missing {
                ui.label(egui::RichText::new("loading the ground").color(C_YEL).small());
            }
            // (pressed once: the live car waits for its ground)
            let resume_live =
                egui::Button::new(egui::RichText::new(format!("resume live{pause_hint}")).color(C_GREEN));
            if ui.add_enabled(!rw.leaving(), resume_live).clicked()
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
            let close = format!("close ({})", fixed_label(Function::Telemetry));
            if ui.button(close).clicked() {
                rw.panel_open = false;
            }
            if let Some(c) = clip {
                let warn = c > crate::ffb::CLIP_WARN;
                ui.label(
                    egui::RichText::new(format!("FFB clip {:.0} %", c * 100.0))
                        .color(if warn { C_ORANGE } else { DIM })
                        .small()
                        .monospace(),
                )
                .on_hover_text(format!(
                    "Force feedback: share of the last {:.0} s in which the car asked for more than \
                     the wheel's linear range (the soft limit shaped the force). If it stays high, \
                     lower the strength or raise the force limit (setup drawer, Controller tab).",
                    crate::ffb::CLIP_WINDOW_S
                ));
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
                        "{}:{:02} recorded{}, {:.1} MB",
                        (secs / 60.0) as u32,
                        (secs % 60.0) as u32,
                        cut.map_or(String::new(), |c| format!(" {}", c.since())),
                        rw.ring.bytes() as f64 / 1.0e6
                    ))
                    .color(DIM)
                    .small(),
                );
            }
        });
    });

    let Some((t0, t1)) = span else {
        let since = cut.map_or("yet", Cut::since);
        ui.label(egui::RichText::new(format!("nothing recorded {since}: drive!")).color(DIM));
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

/// The game's frames for the tests: the simulation's time, then the recorder and the
/// replay, as `main` runs them.
#[cfg(test)]
pub(crate) mod drive {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    /// A drawn frame's time [s].
    pub const FRAME: f64 = 1.0 / 60.0;

    /// The car as drawn live at a recorded moment: chassis (world), wheels and links from
    /// the chassis, gear, engine speed and road speed.
    #[derive(Clone, Debug)]
    pub struct Seen {
        pub t: f64,
        pub world: [f64; 3],
        pub q: Quat,
        pub wheels: [Pose; 4],
        pub links: Vec<(Vec3, Vec3)>,
        pub gear: f32,
        pub rpm: f32,
        pub speed: f32,
        /// `SimCar::resets` then.
        pub resets: u32,
    }

    pub fn world(sim: Sim) -> World {
        let mut w = World::new();
        w.insert_resource(SimRes(sim));
        w.init_resource::<crate::controls::Seat>();
        w.insert_resource(Time::<()>::default());
        w.insert_resource(Rewind::default());
        w.insert_resource(AutoRewind { at: None, frame: 0 });
        let screen = Vec2::new(1600.0, 900.0);
        let insets = crate::touch::Insets::default();
        w.insert_resource(crate::touch_view::TouchMode {
            enabled: false,
            visible: false,
            insets,
            layout: crate::touch::layout(screen, insets, false),
            scale: 1.0,
        });
        w.insert_resource(UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: false,
            waiting: false,
        });
        w
    }

    /// One drawn frame with `raw` held.
    pub fn frame(w: &mut World, raw: &crate::controls::shaping::RawInput) {
        w.resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f64(FRAME));
        if !w.resource::<UiFlags>().paused {
            w.resource_mut::<SimRes>().0.advance(FRAME, raw);
        }
        w.run_system_once(record_and_replay).unwrap();
    }

    /// The live car now, if this frame was recorded.
    pub fn seen(w: &World) -> Option<Seen> {
        let sim = &w.resource::<SimRes>().0;
        let t = sim.ticks as f64 * crate::sim::DT;
        if w.resource::<Rewind>().ring.span()?.1 != t {
            return None;
        }
        let sc = &sim.cars[0];
        let car = &sc.car;
        let pose = car.chassis_pose();
        let inv = pose.inverse();
        let v3 =
            |p: m7_physics::nalgebra::Vector3<f64>| Vec3::new(p.x as f32, p.y as f32, p.z as f32);
        let mut links = Vec::new();
        car.links(&mut links);
        let p = pose.translation.vector;
        let tel = car.telemetry();
        Some(Seen {
            t,
            world: [p.x, p.y, p.z],
            q: iso_to_transform(&pose).rotation,
            wheels: std::array::from_fn(|i| {
                let r = inv * car.wheel_pose(i);
                let q = r.rotation.quaternion();
                Pose {
                    p: v3(r.translation.vector),
                    q: Quat::from_xyzw(q.i as f32, q.j as f32, q.k as f32, q.w as f32),
                }
            }),
            links: links
                .iter()
                .map(|(a, b)| (v3((inv * a).coords), v3((inv * b).coords)))
                .collect(),
            gear: tel.gear as f32,
            rpm: tel.rpm as f32,
            speed: (tel.speed * 3.6) as f32,
            resets: sc.resets,
        })
    }

    /// `n` frames driven, and the car as seen in each recorded one.
    pub fn go(w: &mut World, raw: &crate::controls::shaping::RawInput, n: usize) -> Vec<Seen> {
        (0..n)
            .filter_map(|_| {
                frame(w, raw);
                seen(w)
            })
            .collect()
    }

    /// The replayed car is the car seen then, all of it: within the record's own steps
    /// (0.1 mm a coordinate; a wheel's angle 1e-3 rad).
    pub fn same(v: &View, s: &Seen) -> Result<(), String> {
        let inv = v.chassis.q.inverse();
        let rel = |p: Vec3| inv * (p - v.chassis.p);
        if v.world != s.world {
            return Err(format!("at {:?}, was at {:?}", v.world, s.world));
        }
        if v.chassis.q.angle_between(s.q) > 1e-3 {
            return Err("turned".into());
        }
        for i in 0..4 {
            let d = (rel(v.wheels[i].p) - s.wheels[i].p).length();
            let a = (inv * v.wheels[i].q).angle_between(s.wheels[i].q);
            if d > 5e-4 || a > 2e-3 {
                return Err(format!("wheel {i}: {d} m, {a} rad off"));
            }
        }
        for (k, (a, b)) in s.links.iter().enumerate() {
            let d = (rel(v.links[k].0) - *a)
                .length()
                .max((rel(v.links[k].1) - *b).length());
            if d > 5e-4 {
                return Err(format!("link {k}: {d} m off"));
            }
        }
        let c = [v.ch[ch::GEAR], v.ch[ch::RPM], v.ch[ch::SPEED]];
        if c != [s.gear, s.rpm, s.speed] {
            return Err(format!(
                "gear, rpm, km/h {c:?}, were {:?}",
                [s.gear, s.rpm, s.speed]
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is recorded of a car has its 4x4 lever's place.
    #[test]
    fn a_frame_has_the_levers_place() {
        let mut sim = crate::transfer_lever::tests::low_range_sim();
        for place in crate::transfer_lever::places(&sim.cars[0]).collect::<Vec<_>>() {
            sim.cars[0].car.set_transfer_place(place);
            let f = capture(&sim, &Default::default(), &mut Vec::new());
            assert_eq!(crate::transfer_lever::recorded(f.ch[ch::TRANSFER]), place);
        }
    }

    /// Every way the car can be put somewhere in the middle of a recording, and the
    /// rebuilds that leave it where it is: the replay passes it in both directions, every
    /// recorded frame on either side the car as it was, whole, with nothing between the
    /// two places, and the camera jumps with the car.
    #[test]
    fn a_replay_passes_every_reset_both_ways() {
        use crate::controls::shaping::RawInput;
        type Put = fn(&mut Sim);
        let kinds: [(&str, Put); 9] = [
            ("the reset key, reset_car", |s| s.reset_in_place(0)),
            ("back to the start", crate::input::back_to_start),
            ("a run's restart, R's safe spot", |s| {
                s.teleport(0, [60.0, 240.0], 1.0);
                s.reset_cones();
            }),
            ("a place", |s| {
                s.place(0, "offroad").unwrap();
            }),
            ("two resets at once", |s| {
                s.reset_in_place(0);
                s.reset_to_start(0);
            }),
            ("a geometry rebuild", |s| {
                let mut p = s.cars[0].car.params().clone();
                p.track_front += 0.002;
                s.cars[0].apply_params(p).unwrap();
            }),
            ("a rebuild, then a reset", |s| {
                let mut p = s.cars[0].car.params().clone();
                p.track_front += 0.002;
                s.cars[0].apply_params(p).unwrap();
                s.reset_in_place(0);
            }),
            ("another engine", crate::input::next_engine),
            ("a fault, then a reset", |s| {
                s.cars[0].fault = Some("scripted".into());
                s.reset_in_place(0);
            }),
        ];
        let raw = RawInput {
            throttle: 0.7,
            steer: 0.2,
            ..Default::default()
        };
        let mut failed = Vec::new();
        for (name, put) in kinds {
            let mut w = drive::world(Sim::new());
            let mut was = drive::go(&mut w, &raw, 90);
            let before = was.len();
            put(&mut w.resource_mut::<SimRes>().0);
            was.extend(drive::go(&mut w, &raw, 90));
            assert!(
                before > 80 && was.len() > before + 80,
                "{name}: {} frames",
                was.len()
            );
            let jumps = was[before].resets != was[before - 1].resets;
            w.resource_mut::<UiFlags>().paused = true;
            drive::frame(&mut w, &raw);
            let mut bad = |what: String| failed.push(format!("{name}: {what}"));
            // Back, frame by frame, then forward the same way.
            for (dir, list) in [
                ("back", was.iter().rev().collect::<Vec<_>>()),
                ("forward", was.iter().collect()),
            ] {
                for (k, s) in list.iter().enumerate() {
                    if k > 0 {
                        w.resource_mut::<Rewind>()
                            .apply(Act::Step(if dir == "back" { -1 } else { 1 }));
                        drive::frame(&mut w, &raw);
                    }
                    let rw = w.resource::<Rewind>();
                    match rw.shown() {
                        Some(v) => {
                            if let Err(e) = drive::same(v, s) {
                                bad(format!("{dir}, t {:.3}: {e}", s.t));
                                break;
                            }
                        }
                        None => {
                            bad(format!("{dir}, t {:.3}: nothing shown", s.t));
                            break;
                        }
                    }
                }
            }
            // Played across: the car is at every moment on one side or the other.
            let (a, b) = (&was[before - 1], &was[before]);
            {
                let mut rw = w.resource_mut::<Rewind>();
                rw.apply(Act::Seek(a.t - 0.2));
                rw.apply(Act::Toggle);
            }
            let mut snapped = false;
            for _ in 0..30 {
                drive::frame(&mut w, &raw);
                let rw = w.resource::<Rewind>();
                let v = rw.shown().unwrap();
                if jumps && rw.head.t > a.t && rw.head.t < b.t && v.world != a.world {
                    bad(format!("between the two places at {:?}", v.world));
                }
                snapped |= rw.snap_camera && rw.head.t >= b.t;
            }
            let rw = w.resource::<Rewind>();
            if rw.head.t <= b.t || !rw.head.playing {
                bad(format!(
                    "stopped at {:.3}, the reset at {:.3}",
                    rw.head.t, b.t
                ));
            }
            if jumps && !snapped {
                bad("the camera did not jump with the car".into());
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// The recording ends cleanly where it cannot be replayed across, driving or paused:
    /// it starts again and says after what, until that start is let go of.
    #[test]
    fn another_car_or_scene_starts_the_recording_again_and_says_so() {
        use crate::cars::CarKind;
        let raw = crate::controls::shaping::RawInput::default();
        for paused in [false, true] {
            let mut w = drive::world(Sim::new());
            drive::go(&mut w, &raw, 60);
            assert_eq!(w.resource::<Rewind>().starts_after(), None);
            w.resource_mut::<UiFlags>().paused = paused;
            drive::frame(&mut w, &raw);
            w.resource_mut::<SimRes>()
                .0
                .change_car_in_place(0, CarKind::Piera);
            drive::frame(&mut w, &raw);
            let rw = w.resource::<Rewind>();
            assert_eq!(rw.starts_after(), Some(Cut::Car), "paused {paused}");
            assert!(rw.shown().is_none(), "the old car's frame on the new car");
            assert_eq!(rw.active, paused);
            // Driven on and replayed: from the change, and the start says why.
            w.resource_mut::<UiFlags>().paused = false;
            let was = drive::go(&mut w, &raw, 60);
            w.resource_mut::<UiFlags>().paused = true;
            drive::frame(&mut w, &raw);
            assert!(!w.resource::<Rewind>().at_start());
            w.resource_mut::<Rewind>()
                .apply(Act::Seek(f64::NEG_INFINITY));
            drive::frame(&mut w, &raw);
            let rw = w.resource::<Rewind>();
            assert!(rw.at_start() && rw.shown().is_some());
            w.resource_mut::<Rewind>().apply(Act::Seek(was[0].t));
            drive::frame(&mut w, &raw);
            drive::same(w.resource::<Rewind>().shown().unwrap(), &was[0]).unwrap();
            w.resource_mut::<SimRes>().0.scene_gen += 1;
            drive::frame(&mut w, &raw);
            assert_eq!(w.resource::<Rewind>().starts_after(), Some(Cut::Scene));
        }
    }

    /// One recording with both: it goes back no further than the change of car, and from
    /// there plays on through the reset after it.
    #[test]
    fn a_replay_stops_at_the_change_of_car_and_crosses_the_reset_after_it() {
        use crate::cars::CarKind;
        let raw = crate::controls::shaping::RawInput {
            throttle: 0.7,
            ..Default::default()
        };
        let mut w = drive::world(Sim::new());
        let old = drive::go(&mut w, &raw, 90);
        w.resource_mut::<SimRes>()
            .0
            .change_car_in_place(0, CarKind::Piera);
        let mut was = drive::go(&mut w, &raw, 90);
        let before = was.len();
        w.resource_mut::<SimRes>().0.reset_in_place(0);
        was.extend(drive::go(&mut w, &raw, 90));
        assert_ne!(was[before].resets, was[before - 1].resets);
        w.resource_mut::<UiFlags>().paused = true;
        drive::frame(&mut w, &raw);
        // Asked for the old car's drive, then for the very start: the change, both times.
        for t in [old[0].t, f64::NEG_INFINITY] {
            w.resource_mut::<Rewind>().apply(Act::Seek(t));
            drive::frame(&mut w, &raw);
            let rw = w.resource::<Rewind>();
            assert!(rw.at_start(), "asked for {t}");
            assert_eq!(rw.starts_after(), Some(Cut::Car));
            // (the moment shown is the play head's)
            assert!(rw.shown().is_some() && rw.head.t > old.last().unwrap().t);
        }
        drive::same(w.resource::<Rewind>().shown().unwrap(), &was[0]).unwrap();
        // Played from there: both sides of the reset are shown, up to the last of the drive.
        w.resource_mut::<Rewind>().apply(Act::Toggle);
        let (mut near, mut far) = (0, 0);
        for _ in 0..was.len() + 60 {
            drive::frame(&mut w, &raw);
            let rw = w.resource::<Rewind>();
            assert!(rw.shown().is_some());
            let t = rw.head.t;
            near += (t < was[before].t) as u32;
            far += (t >= was[before].t) as u32;
        }
        assert!(near > 60 && far > 60, "{near} frames before, {far} after");
        let end = was.last().unwrap();
        drive::same(w.resource::<Rewind>().shown().unwrap(), end).unwrap();
    }

    /// A car put down in a made-up world.
    fn in_a_world() -> Sim {
        use crate::lot_brick::{here, open, settle, world_sim};
        let mut sim = world_sim(&std::sync::Arc::new(open(here())));
        settle(&mut sim);
        sim
    }

    /// While the live car waits for its ground after a replay: P or the menu brings the
    /// replay back, paused where it was; the ground there, the drive goes on. And a place
    /// scrubbed to has the whole wait, whatever was waited for elsewhere.
    #[test]
    fn the_wait_for_the_ground_is_a_pause_the_player_can_take_back() {
        let raw = crate::controls::shaping::RawInput::default();
        let mut w = drive::world(in_a_world());
        w.init_resource::<crate::touch_menu::TouchMenu>();
        let was = drive::go(&mut w, &raw, 60);
        // (a view of the world that never shows a chunk)
        w.insert_resource(crate::world_view::WorldView::default());
        w.resource_mut::<UiFlags>().paused = true;
        drive::frame(&mut w, &raw);
        w.resource_mut::<Rewind>().apply(Act::Seek(was[20].t));
        drive::frame(&mut w, &raw);
        let waits = |w: &mut World| {
            w.resource_mut::<UiFlags>().paused = false;
            for _ in 0..5 {
                drive::frame(w, &raw);
                let rw = w.resource::<Rewind>();
                assert!(rw.active && rw.leaving() && rw.ground_missing && rw.shown().is_none());
                assert!(w.resource::<UiFlags>().paused, "held");
            }
        };
        let back = |w: &World| {
            let rw = w.resource::<Rewind>();
            assert!(rw.active && !rw.leaving() && w.resource::<UiFlags>().paused);
            assert_eq!(rw.shown().unwrap().world, was[20].world);
        };
        // P in the wait.
        waits(&mut w);
        w.resource_mut::<UiFlags>().paused = false;
        drive::frame(&mut w, &raw);
        back(&w);
        // The menu in the wait: closed again, the replay stays.
        waits(&mut w);
        w.resource_mut::<crate::touch_menu::TouchMenu>().open = true;
        drive::frame(&mut w, &raw);
        w.resource_mut::<crate::touch_menu::TouchMenu>().open = false;
        drive::frame(&mut w, &raw);
        back(&w);
        // Played: it waits its time, goes on; a scrub starts the wait anew.
        w.resource_mut::<Rewind>().give_up = 0.2;
        w.resource_mut::<Rewind>().apply(Act::Toggle);
        for _ in 0..8 {
            drive::frame(&mut w, &raw);
        }
        assert_eq!(w.resource::<Rewind>().head.t, was[20].t, "waiting");
        for _ in 0..10 {
            drive::frame(&mut w, &raw);
        }
        assert!(w.resource::<Rewind>().head.t > was[20].t, "given up");
        w.resource_mut::<Rewind>().apply(Act::Seek(was[5].t));
        for _ in 0..5 {
            drive::frame(&mut w, &raw);
        }
        assert_eq!(w.resource::<Rewind>().head.t, was[5].t, "waiting again");
        // Resumed and never there: the drive goes on after the wait.
        w.resource_mut::<UiFlags>().paused = false;
        for _ in 0..20 {
            drive::frame(&mut w, &raw);
        }
        assert!(!w.resource::<Rewind>().active && !w.resource::<UiFlags>().paused);
    }

    /// A card opened while the live car waits for its ground after a replay holds the
    /// pause: the car does not run on under it when the ground comes, only once it closes;
    /// and a card closed in the wait (Go in the records pane closes it so) leaves the wait
    /// as it was, not taken for P and the replay back.
    #[test]
    fn a_card_opened_in_the_wait_for_the_ground_holds_the_pause() {
        use crate::records_pane::RecordsPane;
        let raw = crate::controls::shaping::RawInput::default();
        let mut w = drive::world(in_a_world());
        w.init_resource::<RecordsPane>();
        let was = drive::go(&mut w, &raw, 60);
        w.insert_resource(crate::world_view::WorldView::default());
        let open = |w: &mut World| {
            w.resource_scope(|w, mut pane: Mut<RecordsPane>| {
                pane.open(&mut w.resource_mut::<UiFlags>())
            })
        };
        let close = |w: &mut World| {
            w.resource_scope(|w, mut pane: Mut<RecordsPane>| {
                pane.close(&mut w.resource_mut::<UiFlags>())
            })
        };
        // A replay far back, resumed: the live car waits.
        let wait = |w: &mut World| {
            w.resource_mut::<UiFlags>().paused = true;
            drive::frame(w, &raw);
            w.resource_mut::<Rewind>().apply(Act::Seek(was[20].t));
            drive::frame(w, &raw);
            w.resource_mut::<UiFlags>().paused = false;
            for _ in 0..3 {
                drive::frame(w, &raw);
            }
            assert!(w.resource::<Rewind>().leaving() && w.resource::<UiFlags>().waiting);
        };
        // The pane opened in the wait, the wait given up: still paused, until it closes.
        wait(&mut w);
        open(&mut w);
        assert!(
            w.resource::<RecordsPane>().pause_is_ours(),
            "the card's pause"
        );
        w.resource_mut::<Rewind>().give_up = 0.1;
        for _ in 0..20 {
            drive::frame(&mut w, &raw);
            assert!(w.resource::<UiFlags>().paused, "held by the card");
        }
        // (the live car still shown, its wait over: no replay entered under the card)
        let rw = w.resource::<Rewind>();
        assert!(rw.leaving() && !rw.waiting() && rw.shown().is_none());
        // Closed: the car drives on the next frame, with no new wait (a wait begun again
        // would hold it `give_up`, 6 frames here).
        close(&mut w);
        drive::frame(&mut w, &raw);
        let rw = w.resource::<Rewind>();
        assert!(
            !rw.active && !w.resource::<UiFlags>().paused,
            "live, driving at once"
        );
        // Moved in the wait (Go, a jump): the new place has the whole wait.
        w.resource_mut::<Rewind>().give_up = 10.0;
        wait(&mut w);
        for _ in 0..30 {
            drive::frame(&mut w, &raw);
        }
        assert!(w.resource::<Rewind>().waited > 0.3);
        let (p, _) = w.resource::<Rewind>().place(&w.resource::<SimRes>().0);
        w.resource_mut::<SimRes>()
            .0
            .teleport(0, [p[0] + 50.0, p[2]], 0.0);
        drive::frame(&mut w, &raw);
        let rw = w.resource::<Rewind>();
        assert!(rw.leaving() && rw.waited < 0.1, "waited {}", rw.waited);
        w.resource_mut::<Rewind>().give_up = 0.1;
        for _ in 0..20 {
            drive::frame(&mut w, &raw);
        }
        assert!(!w.resource::<UiFlags>().paused);
        // Closed in the wait: the wait goes on, then the drive (no replay back).
        w.resource_mut::<Rewind>().give_up = 10.0;
        wait(&mut w);
        open(&mut w);
        drive::frame(&mut w, &raw);
        close(&mut w);
        drive::frame(&mut w, &raw);
        let rw = w.resource::<Rewind>();
        assert!(
            rw.leaving() && rw.shown().is_none(),
            "still the live car's wait"
        );
        assert!(w.resource::<UiFlags>().paused);
        w.resource_mut::<Rewind>().give_up = 0.1;
        for _ in 0..20 {
            drive::frame(&mut w, &raw);
        }
        let rw = w.resource::<Rewind>();
        assert!(
            !rw.active && !w.resource::<UiFlags>().paused,
            "live, driving"
        );
    }

    /// The place everything drawn is kept round is the shown car's: the replayed one's
    /// either side of a reset, the live one's again on resume; the render origin follows.
    #[test]
    fn the_place_is_the_shown_car_s() {
        let raw = crate::controls::shaping::RawInput::default();
        let mut w = drive::world(Sim::new());
        w.resource_mut::<SimRes>()
            .0
            .teleport(0, [3000.0, 40.0], 0.0);
        let was = drive::go(&mut w, &raw, 30);
        crate::input::back_to_start(&mut w.resource_mut::<SimRes>().0);
        let now = drive::go(&mut w, &raw, 30);
        let place = |w: &World| {
            let p = w.resource::<Rewind>().place(&w.resource::<SimRes>().0).0;
            (
                p,
                crate::origin::target(true, p[0], p[2], [0.0, 0.0], false),
            )
        };
        assert_eq!(place(&w).0, now.last().unwrap().world);
        w.resource_mut::<UiFlags>().paused = true;
        drive::frame(&mut w, &raw);
        w.resource_mut::<Rewind>().apply(Act::Seek(was[3].t));
        drive::frame(&mut w, &raw);
        assert_eq!(place(&w), (was[3].world, Some([3072.0, 0.0])));
        // A jump from the globe, which holds the game still: the live car's place at once.
        w.resource_mut::<UiFlags>().frozen = true;
        w.resource_mut::<Rewind>().to_live();
        drive::frame(&mut w, &raw);
        assert_eq!(place(&w).0, now.last().unwrap().world);
        // (the globe closed: driven on by itself)
        w.resource_mut::<UiFlags>().frozen = false;
        drive::frame(&mut w, &raw);
        assert!(!w.resource::<UiFlags>().paused);
        let (p, o) = place(&w);
        assert!((p[0] - now[0].world[0]).abs() < 1.0 && o.is_none(), "{p:?}");
    }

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

/// The body slip angle [deg] from the velocity in the car's frame, `fwd` along it and
/// `right` across it [m/s]: the angle between where the car points and where it goes,
/// positive with the velocity to the right, wrapping at +-180 when it goes backwards; 0
/// below 1 m/s, where it means nothing.
pub fn body_slip_deg(fwd: f64, right: f64) -> f64 {
    if (fwd * fwd + right * right).sqrt() > 1.0 {
        let b = right.atan2(fwd.abs()).to_degrees();
        if fwd < 0.0 {
            (180.0 - b.abs()) * b.signum()
        } else {
            b
        }
    } else {
        0.0
    }
}

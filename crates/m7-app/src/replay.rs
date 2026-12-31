//! The replay: the recording of the drive ([`Ring`]), the cursor in it and what holds it. Paused,
//! the car shown is the recorded one at the cursor ([`Rewind::shown`]); the live car stays untouched.
//!
//! The simulation's own part, without a key, a picture or a panel: `telemetry` records into it, moves
//! it on and draws the plots; whatever shows the car asks it which one to show.

use crate::rewind::{Playhead, Ring, View, SPEEDS};
use crate::sim::Sim;

/// A cursor move larger than this re-initialises the chase camera instead of easing [s].
pub(crate) const SNAP_S: f64 = 0.25;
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
pub(crate) const WAIT_MOVED_M: f64 = 1.0;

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

/// The recording, and the replay's cursor and state. What only the plots know (open, how tall, which
/// window of time) is `telemetry::Panel`. The recorder's system (`telemetry::record_and_replay`)
/// moves it on, once a drawn frame.
#[derive(bevy::prelude::Resource)]
pub struct Rewind {
    pub ring: Ring,
    pub head: Playhead,
    /// Replaying (the sim is paused).
    pub active: bool,
    /// The car at the cursor while replaying (`None` when live or nothing is recorded).
    pub view: Option<View>,
    /// The camera should jump to the shown car this frame instead of easing.
    pub snap_camera: bool,
    /// What the recording was started again for, while its start is still kept.
    pub(crate) cut: Option<Cut>,
    /// Replaying: the ground at the car shown is still being read, and how long play has
    /// waited for it [s].
    pub ground_missing: bool,
    pub(crate) waited: f64,
    /// `GROUND_WAIT` (a test's own).
    pub(crate) give_up: f64,
    /// Asked back to the live car: it is shown, and the game stays paused until the ground
    /// round it is there again (at once, unless the replay was shown far from it).
    pub(crate) leaving: bool,
    /// Where the live car's wait is for: moved from there (Go, a jump), the wait starts again.
    pub(crate) wait_at: Option<[f64; 3]>,
    /// The cursor was moved by the user (scrub / step) this frame.
    pub(crate) user_moved: bool,
    pub(crate) last_cursor: f64,
    pub(crate) last_resets: u32,
    last_scene: u32,
    /// The car the buffer was recorded on (`SimCar::car_gen`), and whether it drives its
    /// front wheels (the slip-ratio plot then shows those).
    last_car: u32,
    pub(crate) front_drive: bool,
    /// The world the buffer was recorded in.
    pub scene: crate::scene::SceneId,
    pub(crate) links: Vec<(
        m7_physics::nalgebra::Point3<f64>,
        m7_physics::nalgebra::Point3<f64>,
    )>,
    /// Seek to this many seconds before the end once replay starts (CLI).
    pub(crate) pending_back: Option<f64>,
}

impl Default for Rewind {
    fn default() -> Self {
        Rewind {
            ring: Ring::default(),
            head: Playhead::default(),
            active: false,
            view: None,
            snap_camera: false,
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
            links: Vec::new(),
            pending_back: None,
        }
    }
}

impl Rewind {
    /// The render origin moved, to `origin`: the recorded positions are world coordinates and stay;
    /// the car shown is placed again for the new origin (exactly, not shifted in f32).
    pub fn rebased(&mut self, origin: [f64; 2]) {
        if self.view.is_some() {
            self.view = self.ring.view_at(self.head.t, origin);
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
    pub(crate) fn waiting(&self) -> bool {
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
    pub(crate) fn follow_changes(&mut self, sim: &Sim) {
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

    /// Enters replay at the pause point.
    pub(crate) fn enter(&mut self) {
        self.active = true;
        self.leaving = false;
        self.waited = 0.0;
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
            Act::Speed(i) => self.head.speed_idx = i.min(SPEEDS.len() - 1),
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

//! Replay buffer for pause / rewind: one compact snapshot per rendered frame (up to
//! 60 Hz, last 5 minutes), enough to redraw the car exactly (chassis pose, wheel poses,
//! suspension link end points) plus the telemetry channels the panel plots and the driver
//! inputs. Plain Rust on Bevy's math types (no ECS); `replay` keeps the
//! recording and the cursor in it, and `telemetry` records and draws the plots.
//!
//! The chassis position is stored in world coordinates (f64), so recorded frames survive
//! moves of the render origin unchanged: the car shown is placed at (world - origin) at
//! the time it is drawn, exactly like the live car. Wheel poses and link end points are
//! stored in the chassis frame, quantised to i16 (0.1 mm, unit quaternions to 1/32767),
//! which keeps one frame at about 670 bytes and the whole 5 minutes at under 13 MB.

use bevy::math::{Quat, Vec3};
use std::collections::VecDeque;

/// Recording rate cap [Hz] and the shortest spacing accepted between frames [s].
pub const RATE_HZ: f64 = 60.0;
pub const MIN_SPACING: f64 = 0.9 / RATE_HZ;
/// Length kept [s].
pub const SECONDS: f64 = 300.0;
/// Hard cap on the number of frames (in case the clock misbehaves).
pub const MAX_FRAMES: usize = (SECONDS * RATE_HZ) as usize + 600;
/// Suspension / steering links and springs drawn by `car_view` (`Car::links`): the
/// roadster has 18, the hatchback 4x4 20, the city car 28, the cup hatchback 22, the saloon 20,
/// the minibus 28, the open 4x4 18.
pub const NLINK: usize = 28;
/// Slides closer together than this merge into one range [s].
pub const SLIDE_MERGE: f64 = 0.25;
/// A frame whose chassis moved further than this from the previous one starts a new
/// segment (teleport, reset) [m].
pub const JUMP_M: f32 = 3.0;

/// Position quantum for chassis-relative points [m] (range +-3.27 m).
const QP: f32 = 1.0e-4;
const QQ: f32 = 32767.0;

/// Telemetry channels stored per frame (index constants below).
pub mod ch {
    pub const SPEED: usize = 0; // km/h, signed (negative reversing)
    pub const GEAR: usize = 1;
    pub const RPM: usize = 2;
    pub const THR: usize = 3; // shaped controls sent to the physics, 0..1
    pub const BRK: usize = 4;
    pub const STEER: usize = 5; // -1..1, positive right
    pub const HB: usize = 6;
    pub const RAW_THR: usize = 7; // driver inputs before shaping
    pub const RAW_BRK: usize = 8;
    pub const RAW_STEER: usize = 9;
    pub const RAW_HB: usize = 10;
    pub const LAT_G: usize = 11;
    pub const LONG_G: usize = 12;
    pub const YAW: usize = 13; // deg/s
    pub const BETA: usize = 14; // body slip angle, deg (wraps at +-180)
    pub const FZ: usize = 15; // 4 wheels FL FR RL RR, N
    pub const KAPPA: usize = 19; // 4 slip ratios
    pub const ALPHA: usize = 23; // 4 slip angles, deg
    pub const SLIDING: usize = 27; // 4 sliding fractions 0..1
    pub const THR_ACTUAL: usize = 31; // engine throttle 0..1
    pub const SPEED_H: usize = 32; // horizontal speed of the CG, m/s
    pub const TWIST: usize = 33; // frame twist, deg
    pub const UNDERBODY: usize = 34; // underbody ground force, N
    pub const CONTACT: usize = 35; // 1 while touching a kerb / wall
                                   // Road scene (NaN on the lot): road index, station along it [m], offset from its centre
                                   // line [m, positive right]. The position itself is the frame's chassis pose.
    pub const ROAD: usize = 36;
    pub const STATION: usize = 37;
    pub const OFFSET: usize = 38;
    pub const TRANSFER: usize = 39; // the 4x4 lever's place (`transfer_lever::index`), 0 without one
    pub const TURBO: usize = 40; // turbocharger's rotor, rpm, and pressure before the throttle above the ambient, Pa
    pub const BOOST: usize = 41; // (both 0 without one: the engine's sound in a replay)
    pub const NCH: usize = 42;
}
pub use ch::NCH;

/// A pose in world space (unpacked).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub p: Vec3,
    pub q: Quat,
}

/// What the physics has a tyre bent by, in the world: how far from the wheel's centre the road's
/// plane lies, and where the contact patch stands against the rim, forward and to the right along
/// the road [m].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TyreState {
    pub road: f32,
    pub along: f32,
    pub across: f32,
    /// The road's.
    pub normal: Vec3,
}

/// A tyre high in the air: round. (As far as a recorded frame can say: `QP`.)
impl Default for TyreState {
    fn default() -> TyreState {
        TyreState { road: 3.2, along: 0.0, across: 0.0, normal: Vec3::Y }
    }
}

impl TyreState {
    pub fn of(w: &m7_physics::WheelTelemetry) -> TyreState {
        let high = TyreState::default().road;
        TyreState {
            // (The ground over a wheel that touches nothing, a deck it is under say, is no road.)
            road: if w.road <= 0.0 && w.fz <= 0.0 { high } else { (w.road as f32).min(high) },
            along: w.carcass[0] as f32,
            across: w.carcass[1] as f32,
            normal: Vec3::new(w.normal.x as f32, w.normal.y as f32, w.normal.z as f32).normalize_or(Vec3::Y),
        }
    }
    /// Kept in QP and QQ units. (The normal by x and z alone: a road's points up.)
    fn packed(&self) -> [i16; 5] {
        let [p, x, y] = qpos(Vec3::new(self.road, self.along, self.across));
        let n = |v: f32| (v * QQ).round() as i16;
        [p, x, y, n(self.normal.x), n(self.normal.z)]
    }
    fn unpacked(v: [i16; 5]) -> TyreState {
        let p = dpos([v[0], v[1], v[2]]);
        let (x, z) = (v[3] as f32 / QQ, v[4] as f32 / QQ);
        let normal = Vec3::new(x, (1.0 - x * x - z * z).max(0.0).sqrt(), z);
        TyreState { road: p.x, along: p.y, across: p.z, normal }
    }
    fn mix(a: TyreState, b: TyreState, s: f32) -> TyreState {
        let m = |a: f32, b: f32| a + (b - a) * s;
        TyreState {
            road: m(a.road, b.road),
            along: m(a.along, b.along),
            across: m(a.across, b.across),
            normal: a.normal.lerp(b.normal, s).normalize_or(Vec3::Y),
        }
    }
}

/// One recorded frame.
#[derive(Clone, Debug)]
pub struct Frame {
    /// Sim time [s].
    pub t: f64,
    /// The car jumped between the previous frame and this one (reset, teleport, new
    /// recording after a clear): no interpolation or lines across.
    pub gap: bool,
    /// Rear sliding (the HUD's "SLIDE" condition).
    pub sliding: bool,
    /// Chassis position in world coordinates.
    pub chassis_w: [f64; 3],
    pub chassis_q: [f32; 4],
    /// World velocity of the CG [m/s] (chase camera).
    pub vel: [f32; 3],
    /// Wheels in the chassis frame: position (QP units) and rotation (xyzw, QQ units).
    pub wheels: [[i16; 7]; 4],
    /// Link end points in the chassis frame (QP units), `a` then `b` for each link.
    pub links: [[i16; 3]; 2 * NLINK],
    /// The tyres (`TyreState::packed`).
    pub tyres: [[i16; 5]; 4],
    pub ch: [f32; NCH],
}

fn qpos(v: Vec3) -> [i16; 3] {
    let f = |x: f32| (x / QP).round().clamp(-32767.0, 32767.0) as i16;
    [f(v.x), f(v.y), f(v.z)]
}
fn dpos(v: [i16; 3]) -> Vec3 {
    Vec3::new(v[0] as f32 * QP, v[1] as f32 * QP, v[2] as f32 * QP)
}
fn qrot(q: Quat) -> [i16; 4] {
    let q = q.normalize();
    let f = |x: f32| (x * QQ).round().clamp(-QQ, QQ) as i16;
    [f(q.x), f(q.y), f(q.z), f(q.w)]
}
fn drot(v: [i16; 4]) -> Quat {
    Quat::from_xyzw(
        v[0] as f32 / QQ,
        v[1] as f32 / QQ,
        v[2] as f32 / QQ,
        v[3] as f32 / QQ,
    )
    .normalize()
}

impl Frame {
    /// Pack a frame from render-space poses (`chassis`, `wheels`, `links`, all relative to
    /// the same origin) and the chassis' world position.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        t: f64,
        chassis: Pose,
        world: [f64; 3],
        vel: Vec3,
        wheels: [Pose; 4],
        links: &[(Vec3, Vec3)],
        ch: [f32; NCH],
        sliding: bool,
    ) -> Frame {
        let inv = chassis.q.inverse();
        let rel = |p: Vec3| inv * (p - chassis.p);
        let wheels = wheels.map(|w| {
            let p = qpos(rel(w.p));
            let q = qrot(inv * w.q);
            [p[0], p[1], p[2], q[0], q[1], q[2], q[3]]
        });
        let mut l = [[0i16; 3]; 2 * NLINK];
        for (k, (a, b)) in links.iter().take(NLINK).enumerate() {
            l[2 * k] = qpos(rel(*a));
            l[2 * k + 1] = qpos(rel(*b));
        }
        Frame {
            t,
            gap: false,
            sliding,
            chassis_w: world,
            chassis_q: chassis.q.normalize().to_array(),
            vel: vel.to_array(),
            wheels,
            links: l,
            tyres: [TyreState::default().packed(); 4],
            ch,
        }
    }

    /// The same with its tyres bent so.
    pub fn with_tyres(mut self, tyres: [TyreState; 4]) -> Frame {
        self.tyres = tyres.map(|t| t.packed());
        self
    }

    /// The chassis pose in render space for the render origin `o` (world x, z).
    pub fn chassis(&self, o: [f64; 2]) -> Pose {
        Pose {
            p: render(self.chassis_w, o),
            q: Quat::from_array(self.chassis_q),
        }
    }
}

/// World point to render space for origin `o` (the same arithmetic as
/// `origin::to_render`).
pub fn render(w: [f64; 3], o: [f64; 2]) -> Vec3 {
    Vec3::new((w[0] - o[0]) as f32, w[1] as f32, (w[2] - o[1]) as f32)
}

/// The car as drawn at one instant (interpolated), in render space; `world` is the
/// chassis position in world coordinates.
#[derive(Clone, Debug)]
pub struct View {
    pub chassis: Pose,
    pub world: [f64; 3],
    pub vel: Vec3,
    pub wheels: [Pose; 4],
    pub links: [(Vec3, Vec3); NLINK],
    pub tyres: [TyreState; 4],
    pub ch: [f32; NCH],
    pub sliding: bool,
}

impl View {
    /// Wheel `i`'s contact with the ground in the world, for a wheel of `radius` [m]: the
    /// replayed wheel's centre (the chassis' world position plus the wheel's offset from
    /// it) `radius` below it (the ground under a replayed wheel: its sound, the HUD's word).
    pub fn wheel_contact(&self, i: usize, radius: f64) -> [f64; 3] {
        let d = self.wheels[i].p - self.chassis.p;
        [
            self.world[0] + d.x as f64,
            self.world[1] + d.y as f64 - radius,
            self.world[2] + d.z as f64,
        ]
    }
}

/// Shortest-arc normalised interpolation of unit quaternions (q and -q are the same
/// rotation, so the hemisphere is matched first).
pub fn slerp(a: Quat, b: Quat, s: f32) -> Quat {
    let b = if a.dot(b) < 0.0 { -b } else { b };
    a.slerp(b, s).normalize()
}

/// Interpolate angles in degrees the short way round (e.g. 179 -> -179 passes 180).
pub fn lerp_angle_deg(a: f32, b: f32, s: f32) -> f32 {
    let d = (b - a + 180.0).rem_euclid(360.0) - 180.0;
    let x = a + d * s;
    (x + 180.0).rem_euclid(360.0) - 180.0
}

/// Mix two frames: `s` = 0 gives `a`, 1 gives `b`; in render space for origin `o`.
pub fn mix(a: &Frame, b: &Frame, s: f32, o: [f64; 2]) -> View {
    let s = s.clamp(0.0, 1.0);
    let (ca, cb) = (a.chassis(o), b.chassis(o));
    // Interpolated in world coordinates (f64), then made relative to the origin.
    let world: [f64; 3] =
        std::array::from_fn(|k| a.chassis_w[k] + (b.chassis_w[k] - a.chassis_w[k]) * s as f64);
    let chassis = Pose {
        p: render(world, o),
        q: slerp(ca.q, cb.q, s),
    };
    let to_world = |p: Vec3| chassis.p + chassis.q * p;
    let wheels: [Pose; 4] = std::array::from_fn(|i| {
        let (wa, wb) = (&a.wheels[i], &b.wheels[i]);
        let pa = dpos([wa[0], wa[1], wa[2]]);
        let pb = dpos([wb[0], wb[1], wb[2]]);
        let qa = drot([wa[3], wa[4], wa[5], wa[6]]);
        let qb = drot([wb[3], wb[4], wb[5], wb[6]]);
        Pose {
            p: to_world(pa.lerp(pb, s)),
            q: (chassis.q * slerp(qa, qb, s)).normalize(),
        }
    });
    let links: [(Vec3, Vec3); NLINK] = std::array::from_fn(|k| {
        let la = dpos(a.links[2 * k]).lerp(dpos(b.links[2 * k]), s);
        let lb = dpos(a.links[2 * k + 1]).lerp(dpos(b.links[2 * k + 1]), s);
        (to_world(la), to_world(lb))
    });
    let mut chs = [0f32; NCH];
    for i in 0..NCH {
        chs[i] = match i {
            ch::GEAR | ch::CONTACT | ch::ROAD | ch::TRANSFER => {
                if s < 0.5 {
                    a.ch[i]
                } else {
                    b.ch[i]
                }
            }
            ch::BETA => lerp_angle_deg(a.ch[i], b.ch[i], s),
            _ => a.ch[i] + (b.ch[i] - a.ch[i]) * s,
        };
    }
    View {
        chassis,
        world,
        vel: Vec3::from_array(a.vel).lerp(Vec3::from_array(b.vel), s),
        wheels,
        links,
        tyres: std::array::from_fn(|i| TyreState::mix(TyreState::unpacked(a.tyres[i]), TyreState::unpacked(b.tyres[i]), s)),
        ch: chs,
        sliding: if s < 0.5 { a.sliding } else { b.sliding },
    }
}

/// Ring buffer of frames plus the rear-slide time ranges found in them.
#[derive(Default)]
pub struct Ring {
    frames: VecDeque<Frame>,
    /// Rear-slide ranges [t0, t1] in sim time, oldest first.
    slides: VecDeque<(f64, f64)>,
    /// The next frame starts a new segment.
    break_next: bool,
}

impl Ring {
    pub fn frames(&self) -> &VecDeque<Frame> {
        &self.frames
    }
    pub fn slides(&self) -> &VecDeque<(f64, f64)> {
        &self.slides
    }
    /// First and last recorded time.
    pub fn span(&self) -> Option<(f64, f64)> {
        Some((self.frames.front()?.t, self.frames.back()?.t))
    }
    /// Approximate memory used by the frames [bytes].
    pub fn bytes(&self) -> usize {
        self.frames.capacity() * std::mem::size_of::<Frame>()
    }

    pub fn clear(&mut self) {
        self.frames.clear();
        self.slides.clear();
        self.break_next = false;
    }

    /// Mark a discontinuity: the next frame is not joined to the previous one.
    pub fn mark_gap(&mut self) {
        self.break_next = true;
    }

    /// Whether a frame at `t` would be kept (time moved on by at least `MIN_SPACING`).
    pub fn wants(&self, t: f64) -> bool {
        self.frames
            .back()
            .is_none_or(|f| t >= f.t + MIN_SPACING || t < f.t)
    }

    /// Append a frame (dropped when it is too soon after the last). Time going backwards
    /// clears the buffer. Drops frames older than `SECONDS`.
    pub fn push(&mut self, mut f: Frame) -> bool {
        if let Some(last) = self.frames.back() {
            if f.t < last.t {
                self.clear();
            } else if f.t < last.t + MIN_SPACING {
                return false;
            }
        }
        if let Some(last) = self.frames.back() {
            let jump = (0..3)
                .map(|k| (f.chassis_w[k] - last.chassis_w[k]).powi(2))
                .sum::<f64>()
                .sqrt();
            if self.break_next || !(jump <= JUMP_M as f64) {
                f.gap = true;
            }
        }
        self.break_next = false;
        if self.frames.capacity() < MAX_FRAMES {
            // One allocation of the final size (growing by doubling would overshoot to
            // 32 k frames).
            self.frames.reserve_exact(MAX_FRAMES - self.frames.len());
        }
        if f.sliding {
            let t = f.t;
            match self.slides.back_mut() {
                Some(r) if !f.gap && t - r.1 <= SLIDE_MERGE => r.1 = t,
                _ => self.slides.push_back((t, t)),
            }
        }
        self.frames.push_back(f);
        let newest = self.frames.back().map(|f| f.t).unwrap_or(0.0);
        while self.frames.len() > MAX_FRAMES
            || self.frames.front().is_some_and(|f| f.t < newest - SECONDS)
        {
            self.frames.pop_front();
        }
        if let Some(first) = self.frames.front() {
            let t0 = first.t;
            while self.slides.front().is_some_and(|r| r.1 < t0) {
                self.slides.pop_front();
            }
            if let Some(r) = self.slides.front_mut() {
                r.0 = r.0.max(t0);
            }
        }
        true
    }

    /// Index of the last frame at or before `t` (clamped to the buffer).
    pub fn index_at(&self, t: f64) -> Option<usize> {
        if self.frames.is_empty() {
            return None;
        }
        let n = self.frames.partition_point(|f| f.t <= t);
        Some(n.saturating_sub(1))
    }

    /// The car at time `t` in render space for origin `o`: interpolated between the
    /// frames around it, except across a gap (then the earlier frame is held until the
    /// later one starts).
    pub fn view_at(&self, t: f64, o: [f64; 2]) -> Option<View> {
        let i = self.index_at(t)?;
        let a = &self.frames[i];
        match self.frames.get(i + 1) {
            Some(b) if !b.gap && t > a.t => {
                let s = ((t - a.t) / (b.t - a.t).max(1e-9)) as f32;
                Some(mix(a, b, s, o))
            }
            _ => Some(mix(a, a, 0.0, o)),
        }
    }

    /// Time of the neighbouring frame: the first one after `t` (`dir` > 0) or the last one
    /// before it; clamps at the ends.
    pub fn step_time(&self, t: f64, dir: i32) -> Option<f64> {
        let (t0, t1) = self.span()?;
        const EPS: f64 = 1e-6;
        if dir > 0 {
            let n = self.frames.partition_point(|f| f.t <= t + EPS);
            Some(self.frames.get(n).map(|f| f.t).unwrap_or(t1))
        } else {
            let n = self.frames.partition_point(|f| f.t < t - EPS);
            Some(if n == 0 { t0 } else { self.frames[n - 1].t })
        }
    }

    /// Start of the next slide after `t` (`dir` > 0) or of the previous one (a press
    /// inside a slide goes to that slide's start first, then further back).
    pub fn slide_start(&self, t: f64, dir: i32) -> Option<f64> {
        const EPS: f64 = 1e-3;
        if dir > 0 {
            self.slides.iter().find(|r| r.0 > t + EPS).map(|r| r.0)
        } else {
            self.slides
                .iter()
                .rev()
                .find(|r| r.0 < t - EPS)
                .map(|r| r.0)
        }
    }
}

/// Play speeds.
pub const SPEEDS: [f64; 3] = [0.25, 0.5, 1.0];

/// Replay cursor over the buffer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playhead {
    /// Sim time shown.
    pub t: f64,
    pub playing: bool,
    pub speed_idx: usize,
}

impl Default for Playhead {
    fn default() -> Self {
        Playhead {
            t: 0.0,
            playing: false,
            speed_idx: SPEEDS.len() - 1,
        }
    }
}

impl Playhead {
    pub fn speed(&self) -> f64 {
        SPEEDS[self.speed_idx.min(SPEEDS.len() - 1)]
    }
    pub fn faster(&mut self) {
        self.speed_idx = (self.speed_idx + 1).min(SPEEDS.len() - 1);
    }
    pub fn slower(&mut self) {
        self.speed_idx = self.speed_idx.saturating_sub(1);
    }
    /// Move to `t`, clamped to [t0, t1].
    pub fn seek(&mut self, t: f64, t0: f64, t1: f64) {
        // (Home and End ask for the infinities: the recording's two ends)
        self.t = if t.is_nan() {
            t1
        } else {
            t.clamp(t0, t1.max(t0))
        };
    }
    /// Play / pause; playing from the very end restarts at the start.
    pub fn toggle(&mut self, t0: f64, t1: f64) {
        if !self.playing && self.t >= t1 - 1e-6 {
            self.t = t0;
        }
        self.playing = !self.playing;
    }
    /// Advance by `dt` real seconds at the current speed while playing; stops at the end.
    pub fn advance(&mut self, dt: f64, t0: f64, t1: f64) {
        if self.playing {
            self.seek(self.t + dt.max(0.0) * self.speed(), t0, t1);
            if self.t >= t1 {
                self.playing = false;
            }
        } else {
            self.seek(self.t, t0, t1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every car's links (arms, struts, rods, springs) fit the replay record, so a paused
    /// replay draws all of them.
    #[test]
    fn every_cars_links_fit_the_record() {
        for kind in crate::cars::CarKind::ALL {
            let car = crate::sim_car::built(kind.params());
            let mut links = Vec::new();
            car.links(&mut links);
            println!("{}: {} links", kind.label(), links.len());
            assert!(
                links.len() <= NLINK,
                "{}: {} links",
                kind.label(),
                links.len()
            );
        }
    }

    const O: [f64; 2] = [0.0, 0.0];

    fn frame(t: f64, x: f32, sliding: bool) -> Frame {
        let chassis = Pose {
            p: Vec3::new(x, 0.3, 0.0),
            q: Quat::from_rotation_y(0.0),
        };
        let w = Pose {
            p: Vec3::new(x + 1.0, 0.27, 0.7),
            q: Quat::IDENTITY,
        };
        let mut c = [0f32; NCH];
        c[ch::SPEED] = x;
        Frame::new(
            t,
            chassis,
            [x as f64, 0.3, 0.0],
            Vec3::X,
            [w; 4],
            &[(Vec3::new(x, 0.2, 0.3), Vec3::new(x + 0.5, 0.25, 0.6)); NLINK],
            c,
            sliding,
        )
    }

    #[test]
    fn frame_is_compact_and_round_trips() {
        assert!(
            std::mem::size_of::<Frame>() <= 672,
            "{}",
            std::mem::size_of::<Frame>()
        );
        let chassis = Pose {
            p: Vec3::new(10.0, 0.3, -4.0),
            q: Quat::from_rotation_y(2.0) * Quat::from_rotation_x(0.05),
        };
        let wq = chassis.q * Quat::from_rotation_y(0.3) * Quat::from_rotation_z(1.2);
        let wp = chassis.p + chassis.q * Vec3::new(1.2, -0.03, 0.72);
        let f = Frame::new(
            1.0,
            chassis,
            [10.0, 0.3, -4.0],
            Vec3::ZERO,
            [Pose { p: wp, q: wq }; 4],
            &[(wp, chassis.p); NLINK],
            [0.0; NCH],
            false,
        );
        let bent = TyreState { road: 0.2197, along: -0.011, across: 0.039, normal: Vec3::new(0.1, 1.0, -0.05).normalize() };
        let f = f.with_tyres([bent; 4]);
        let v = mix(&f, &f, 0.0, [0.0, 0.0]);
        let t = v.tyres[3];
        assert!((t.road - bent.road).abs() < 1e-4 && (t.along - bent.along).abs() < 1e-4, "{t:?}");
        assert!((t.across - bent.across).abs() < 1e-4 && (t.normal - bent.normal).length() < 1e-3, "{t:?}");
        assert!((v.wheels[2].p - wp).length() < 5e-4);
        assert!(v.wheels[2].q.angle_between(wq) < 1e-3);
        assert!(
            (v.links[17].0 - wp).length() < 5e-4 && (v.links[17].1 - chassis.p).length() < 5e-4
        );
    }

    #[test]
    fn ring_spacing_capacity_and_time_mapping() {
        let mut r = Ring::default();
        assert!(r.index_at(1.0).is_none() && r.view_at(1.0, O).is_none());
        assert!(r.push(frame(0.0, 0.0, false)));
        // Too soon (120 fps) is skipped; 60 fps kept.
        assert!(!r.push(frame(1.0 / 120.0, 0.0, false)));
        assert!(r.push(frame(1.0 / 60.0, 0.1, false)));
        assert_eq!(r.frames().len(), 2);
        // Time -> index: clamped below and above, last frame at or before t.
        assert_eq!(r.index_at(-5.0), Some(0));
        assert_eq!(r.index_at(0.01), Some(0));
        assert_eq!(r.index_at(1.0 / 60.0), Some(1));
        assert_eq!(r.index_at(99.0), Some(1));
        // 6 minutes at 60 Hz: only the last 5 minutes stay.
        let mut r = Ring::default();
        for k in 0..(360 * 60) {
            r.push(frame(k as f64 / 60.0, 0.0, false));
        }
        let (t0, t1) = r.span().unwrap();
        assert!((t1 - t0 - SECONDS).abs() < 0.02, "{t0} {t1}");
        assert!(r.frames().len() <= MAX_FRAMES && r.frames().len() >= 17_990);
        assert!(r.bytes() < 13_000_000, "{} bytes", r.bytes());
        // Time going backwards (new session) clears.
        r.push(frame(1.0, 0.0, false));
        assert_eq!(r.frames().len(), 1);
    }

    #[test]
    fn interpolation_and_gaps() {
        let mut r = Ring::default();
        r.push(frame(0.0, 0.0, false));
        r.push(frame(0.1, 1.0, false));
        let v = r.view_at(0.025, O).unwrap();
        assert!((v.chassis.p.x - 0.25).abs() < 1e-5);
        assert!((v.ch[ch::SPEED] - 0.25).abs() < 1e-5);
        assert!((v.wheels[0].p.x - 1.25).abs() < 1e-3);
        // A teleport (> 3 m) is a gap: hold the earlier frame, no blend across.
        r.push(frame(0.2, 50.0, false));
        assert!(r.frames()[2].gap);
        assert!((r.view_at(0.19, O).unwrap().chassis.p.x - 1.0).abs() < 1e-5);
        assert!((r.view_at(0.2, O).unwrap().chassis.p.x - 50.0).abs() < 1e-5);
        // An explicit gap (reset in place) as well.
        r.mark_gap();
        r.push(frame(0.3, 50.5, false));
        assert!(r.frames()[3].gap);
        r.push(frame(0.4, 51.0, false));
        assert!(!r.frames()[4].gap);
        // Clamped outside the buffer.
        assert!((r.view_at(-1.0, O).unwrap().chassis.p.x - 0.0).abs() < 1e-5);
        assert!((r.view_at(9.0, O).unwrap().chassis.p.x - 51.0).abs() < 1e-5);
    }

    #[test]
    fn angle_wrap() {
        // Body slip crossing +-180 during a spin goes the short way.
        assert!((lerp_angle_deg(179.0, -179.0, 0.5).abs() - 180.0).abs() < 1e-3);
        assert!((lerp_angle_deg(170.0, -170.0, 0.25) - 175.0).abs() < 1e-3);
        assert!((lerp_angle_deg(-10.0, 10.0, 0.5)).abs() < 1e-4);
        // Heading crossing +-180 deg: the chassis turns 2 deg, not 358.
        let a = Quat::from_rotation_y(179f32.to_radians());
        let b = Quat::from_rotation_y(-179f32.to_radians());
        let m = slerp(a, b, 0.5);
        assert!(m.angle_between(Quat::from_rotation_y(std::f32::consts::PI)) < 1e-3);
        // Opposite-sign quaternions (same rotation) do not spin the car round.
        let m = slerp(a, -a, 0.5);
        assert!(m.angle_between(a) < 1e-3);
        // Through frames, including BETA in the channels.
        let mut fa = frame(0.0, 0.0, false);
        let mut fb = frame(0.1, 0.0, false);
        fa.ch[ch::BETA] = 178.0;
        fb.ch[ch::BETA] = -178.0;
        fa.chassis_q = a.to_array();
        fb.chassis_q = (-b).to_array();
        // The 4x4 lever is in a place or in another, never between two.
        (fa.ch[ch::TRANSFER], fb.ch[ch::TRANSFER]) = (2.0, 0.0);
        assert_eq!([0.4, 0.6].map(|s| mix(&fa, &fb, s, O).ch[ch::TRANSFER]), [2.0, 0.0]);
        let v = mix(&fa, &fb, 0.5, O);
        assert!((v.ch[ch::BETA].abs() - 180.0).abs() < 1e-3);
        assert!(
            v.chassis
                .q
                .angle_between(Quat::from_rotation_y(std::f32::consts::PI))
                < 1e-3
        );
    }

    #[test]
    fn slide_ranges() {
        let mut r = Ring::default();
        let pattern =
            |k: usize| (60..120).contains(&k) || (125..130).contains(&k) || (300..330).contains(&k);
        for k in 0..400 {
            r.push(frame(k as f64 / 60.0, 0.0, pattern(k)));
        }
        // 60..120 and 125..130 are 5 frames (83 ms) apart: one range; then 300..330.
        let s: Vec<_> = r.slides().iter().copied().collect();
        assert_eq!(s.len(), 2, "{s:?}");
        assert!((s[0].0 - 1.0).abs() < 1e-9 && (s[0].1 - 129.0 / 60.0).abs() < 1e-9);
        assert!((s[1].0 - 5.0).abs() < 1e-9 && (s[1].1 - 329.0 / 60.0).abs() < 1e-9);
        // Next / previous slide start.
        assert_eq!(r.slide_start(0.0, 1), Some(1.0));
        assert_eq!(r.slide_start(1.0, 1), Some(5.0));
        assert_eq!(r.slide_start(6.0, 1), None);
        assert_eq!(r.slide_start(6.0, -1), Some(5.0));
        assert_eq!(r.slide_start(5.0, -1), Some(1.0));
        assert_eq!(r.slide_start(1.0, -1), None);
        // A gap splits a slide.
        let mut r = Ring::default();
        r.push(frame(0.0, 0.0, true));
        r.mark_gap();
        r.push(frame(0.1, 0.0, true));
        assert_eq!(r.slides().len(), 2);
        // Old ranges leave with their frames.
        let mut r = Ring::default();
        for k in 0..(320 * 60) {
            r.push(frame(k as f64 / 60.0, 0.0, k < 30 * 60));
        }
        let (t0, _) = r.span().unwrap();
        assert!(r.slides().iter().all(|s| s.0 >= t0), "{:?}", r.slides());
        assert!(r.slides().len() <= 1);
    }

    #[test]
    fn frame_stepping() {
        let mut r = Ring::default();
        for k in 0..10 {
            r.push(frame(k as f64 * 0.1, 0.0, false));
        }
        assert!((r.step_time(0.3, 1).unwrap() - 0.4).abs() < 1e-9);
        assert!((r.step_time(0.35, 1).unwrap() - 0.4).abs() < 1e-9);
        assert!((r.step_time(0.35, -1).unwrap() - 0.3).abs() < 1e-9);
        assert!((r.step_time(0.3, -1).unwrap() - 0.2).abs() < 1e-9);
        // Clamped at both ends.
        assert!((r.step_time(0.9, 1).unwrap() - 0.9).abs() < 1e-9);
        assert!((r.step_time(0.0, -1).unwrap() - 0.0).abs() < 1e-9);
    }

    #[test]
    fn playhead() {
        let (t0, t1) = (10.0, 20.0);
        for (idx, speed) in SPEEDS.iter().enumerate() {
            let mut p = Playhead {
                t: 12.0,
                playing: true,
                speed_idx: idx,
            };
            p.advance(1.0, t0, t1);
            assert!(
                (p.t - (12.0 + speed)).abs() < 1e-9,
                "speed {speed}: {}",
                p.t
            );
            // Paused: does not move.
            p.playing = false;
            p.advance(1.0, t0, t1);
            assert!((p.t - (12.0 + speed)).abs() < 1e-9);
        }
        // Runs into the end: clamps and stops.
        let mut p = Playhead {
            t: 19.9,
            playing: true,
            speed_idx: 2,
        };
        p.advance(1.0, t0, t1);
        assert_eq!((p.t, p.playing), (20.0, false));
        // Play from the end restarts at the start.
        p.toggle(t0, t1);
        assert_eq!((p.t, p.playing), (10.0, true));
        // Seeking clamps at both ends; the buffer shrinking under the cursor clamps too.
        p.seek(-100.0, t0, t1);
        assert_eq!(p.t, 10.0);
        p.seek(100.0, t0, t1);
        assert_eq!(p.t, 20.0);
        p.playing = false;
        p.t = 5.0;
        p.advance(0.016, t0, t1);
        assert_eq!(p.t, 10.0);
        p.seek(f64::NAN, t0, t1);
        assert_eq!(p.t, 20.0);
        // Speed steps clamp.
        let mut p = Playhead::default();
        assert_eq!(p.speed(), 1.0);
        p.faster();
        assert_eq!(p.speed(), 1.0);
        p.slower();
        p.slower();
        p.slower();
        assert_eq!(p.speed(), 0.25);
    }

    /// Record a drive far from the world origin across several render-origin rebases,
    /// then scrub back before them: the replayed chassis is at (world - origin) of the
    /// current origin to the bit, interpolated frames too, and so are the skid marks
    /// (rebuilt for the new origin). The old bookkeeping (render-space f32 positions
    /// shifted at each rebase) is measured for comparison.
    #[test]
    fn replay_and_skids_across_rebase() {
        use crate::origin::{snapped, REBASE_AT};
        use bevy::math::DVec3;
        let mut r = Ring::default();
        let mut o = snapped(15_000.0, -2_000.0);
        let mut old: Vec<Vec3> = Vec::new();
        let mut worlds: Vec<[f64; 3]> = Vec::new();
        let mut skids: Vec<crate::ground_mark::Mark> = Vec::new();
        let mut rebases = 0;
        let mut before_first = None;
        for k in 0..(60 * 90) {
            let t = k as f64 / 60.0;
            // 50 m/s on a curve, far from the world origin, odd fractions everywhere.
            let a = t * 0.05;
            let w = [
                15_000.123_456_7 + 1000.0 * a.sin() * 2.0,
                12.345_678 + 0.1 * a,
                -2_000.765_432_1 + 1000.0 * (1.0 - a.cos()),
            ];
            if (w[0] - o[0]).abs().max((w[2] - o[1]).abs()) >= REBASE_AT {
                let n = snapped(w[0], w[2]);
                let d = Vec3::new((o[0] - n[0]) as f32, 0.0, (o[1] - n[1]) as f32);
                for p in &mut old {
                    *p += d;
                }
                o = n;
                rebases += 1;
                if before_first.is_none() {
                    before_first = Some(t - 1.0);
                }
            }
            let q = Quat::from_rotation_y(a as f32);
            let chassis = Pose { p: render(w, o), q };
            let wheel = Pose {
                p: chassis.p + q * Vec3::new(1.3, -0.2, 0.75),
                q,
            };
            r.push(Frame::new(
                t,
                chassis,
                w,
                Vec3::X,
                [wheel; 4],
                &[(wheel.p, chassis.p); NLINK],
                [0.0; NCH],
                false,
            ));
            old.push(render(w, o));
            worlds.push(w);
            if k % 30 == 0 {
                let c = DVec3::from_array(w);
                skids.push(crate::ground_mark::Mark {
                    a: c,
                    b: c + DVec3::Z,
                    half: 0.1,
                    colour: [0.02, 0.02, 0.02, 0.5],
                    lines: if k % 60 == 0 { 3 } else { 1 },
                    print: k % 60 == 0,
                });
            }
        }
        assert!(rebases >= 3, "{rebases} rebases");
        // Every recorded frame, replayed now (the cursor scrubbed back over the rebases).
        let mut old_err = 0f32;
        for (k, f) in r.frames().iter().enumerate() {
            let v = r.view_at(f.t, o).unwrap();
            let want = render(worlds[k], o);
            assert_eq!(
                v.chassis.p.to_array().map(f32::to_bits),
                want.to_array().map(f32::to_bits),
                "frame {k}"
            );
            assert_eq!(v.world, worlds[k]);
            let wheel_w = want + v.chassis.q * Vec3::new(1.3, -0.2, 0.75);
            assert!((v.wheels[0].p - wheel_w).length() < 5e-4);
            old_err = old_err.max((old[k] - want).abs().max_element());
        }
        // Between frames: the f64 interpolation, then (world - origin).
        let t0 = before_first.unwrap();
        let i = r.index_at(t0).unwrap();
        let (fa, fb) = (&r.frames()[i], &r.frames()[i + 1]);
        let tm = 0.5 * (fa.t + fb.t);
        let wm: [f64; 3] =
            std::array::from_fn(|j| fa.chassis_w[j] + (fb.chassis_w[j] - fa.chassis_w[j]) * 0.5);
        let v = r.view_at(tm, o).unwrap();
        assert_eq!(
            v.chassis.p.to_array().map(f32::to_bits),
            render(wm, o).to_array().map(f32::to_bits)
        );
        // Skid marks laid before and after the rebases, drawn for the current origin and
        // for an origin that moves again.
        for oo in [o, [o[0] + 256.0, o[1] - 512.0]] {
            let mut got: Vec<[u32; 3]> = [false, true]
                .into_iter()
                .flat_map(|prints| crate::effects::skid_builder(skids.iter(), oo, prints).pos)
                .map(|p| p.map(f32::to_bits))
                .collect();
            let mut want: Vec<[u32; 3]> = Vec::new();
            for m in &skids {
                m.corners(|q| {
                    for (a, b, c) in [(0, 1, 2), (0, 2, 3)] {
                        for j in [a, b, c] {
                            want.push(render(q[j].to_array(), oo).to_array().map(f32::to_bits));
                        }
                    }
                });
            }
            got.sort();
            want.sort();
            assert_eq!(got, want);
        }
        eprintln!("replay across {rebases} rebases: {} frames, chassis exact to the bit; the old f32 shifting was off by up to {:.1e} m", r.frames().len(), old_err);
    }
}

//! The ghost: the best timed run recorded, kept, and driven again beside the driver.
//!
//! While the clock of a timed run goes the car is recorded (`Recording`): its body, its
//! wheels and its steering, `RATE_HZ` times a second. A run that finishes and counts
//! (`course_run::Runs::finished`) is kept when it is faster than the ghost there is for the
//! same place, car and, on the coast road, set-up (`Key`): one file each, in `ghosts/`
//! beside the best times. Poses are kept, not inputs, so a ghost is drawn the same on every
//! machine.

use crate::car_view::{self, CarVisual, LinkRod, Look, Shown};
use crate::cars::CarKind;
use crate::controls::settings::Settings;
use crate::course_run::Runs;
use crate::courses::{tenths, Phase};
use crate::rewind::{slerp, Pose, View, JUMP_M};
use crate::sim_car::SimCar;
use crate::SimRes;
use bevy::math::{Quat, Vec3};
use bevy::prelude::*;
use std::sync::Arc;

/// Recorded frames a second (a choice): between two of them a car braking at 1 g is drawn
/// 1.4 mm from where it was (a t^2 / 8); a wheel's hop is smoothed.
const RATE_HZ: f64 = 30.0;
/// The units kept: times [s], lengths [m], quaternion and direction parts, angles [rad].
const UNIT_T: f64 = 1.0e-3;
const UNIT_M: f64 = 1.0e-4;
const UNIT_Q: f64 = 1.0 / 32767.0;
const UNIT_A: f64 = 1.0e-3;
/// The numbers of a frame: the time, the body's place (3) and turn (4), the wheels
/// (`WHEEL` each), the steering.
const N: usize = 1 + 3 + 4 + 4 * WHEEL + 1;
/// A wheel in the body's frame: its centre (3), its axle's direction forward and up (its
/// part to the right follows), how far it has rolled (it turns more than half round
/// between two frames, so the whole angle is kept).
const WHEEL: usize = 6;
/// The file's format; another one is not read.
const FORMAT: u64 = 1;
/// The longest run kept, an hour (a choice, three times the coast road's): a car left
/// standing with the clock going does not fill the memory.
const MAX_FRAMES: usize = 3600 * RATE_HZ as usize;

/// One moment of a run, in the units above.
type Frame = [i32; N];

/// What a ghost is the best of.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Key {
    pub place: String,
    pub car: String,
    /// The set-up where records are kept by it (the coast road), else empty.
    pub class: String,
    /// The course's version: a changed course has no ghost yet.
    pub course: String,
}

impl Key {
    fn file(&self) -> std::path::PathBuf {
        let mut h = crate::road_course::Fnv::default();
        h.str(&self.class);
        h.str(&self.course);
        let name = format!("{}-{}-{}.json", self.place, self.car, h.hex());
        crate::paths::dirs().data.join("ghosts").join(name)
    }

    /// Its ghosts: its file's, and those of files named by a key the car had earlier. (A file put under
    /// another run's name is not this one's.)
    fn read(&self) -> impl Iterator<Item = Ghost> + '_ {
        let earlier = crate::cars::CarKind::parse(&self.car).map(|k| k.earlier_keys()).unwrap_or_default();
        let earlier = earlier.into_iter().map(|k| Key { car: k.into(), ..self.clone() });
        let texts = std::iter::once(self.clone()).chain(earlier).filter_map(|k| crate::store::read_to_string(&k.file()).ok());
        texts.filter_map(|t| Ghost::from_json(&t)).filter(|g| g.is_of(self))
    }
}

/// A recorded run.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Ghost {
    /// Its result, whole, as the leaderboard keeps one (`course_run::Runs::result`): the
    /// ghost adds the recording and reads two things of it.
    pub entry: serde_json::Value,
    pub look: Look,
    frames: Vec<Frame>,
}

/// A run being recorded.
struct Recording {
    /// The start it began at [s of simulation]: another one is another run or lap.
    t0: f64,
    ghost: Ghost,
    /// How far each wheel has rolled [rad], and when that was [s].
    roll: [f64; 4],
    at: f64,
    /// Where the course's metres lie in the scene (the lot's deck at sea,
    /// `course_run::OnDeck`): the body is kept in the course's own, so a ghost of the lot
    /// drives on its deck and back. None: the scene's own.
    placed: Option<crate::lot_brick::Placement>,
}

/// The part of a wheel's turn in the body's frame that is its rolling: (the axle, the angle
/// about it).
fn axle_and_roll(q: Quat) -> (Vec3, f64) {
    let axle = q * Vec3::Z;
    let r = Quat::from_rotation_arc(Vec3::Z, axle).inverse() * q;
    (axle, 2.0 * (r.z as f64).atan2(r.w as f64))
}

impl Recording {
    fn new(car: &SimCar, t0: f64) -> Recording {
        Recording {
            t0,
            ghost: Ghost {
                look: Look::of(car),
                ..default()
            },
            roll: [0.0; 4],
            at: t0,
            placed: None,
        }
    }

    /// The car as it is at `now` [s of simulation]. The rolling is followed on every call,
    /// a frame kept at `RATE_HZ`, and at the run's `end`.
    fn take(&mut self, car: &SimCar, now: f64, end: bool) {
        let unit = |v: f64, u: f64| (v / u).round() as i32;
        let body = car.car.chassis_pose();
        let q = |r: &m7_physics::nalgebra::UnitQuaternion<f64>| {
            Quat::from_xyzw(r.i as f32, r.j as f32, r.k as f32, r.w as f32)
        };
        let mut f = [0; N];
        for i in 0..4 {
            let w = body.inverse() * car.car.wheel_pose(i);
            let (axle, angle) = axle_and_roll(q(&w.rotation));
            // Rolled on by about its speed's worth: the turn nearest to that which gives
            // this angle. (Rolling forward is negative about the axle.)
            let spin = car.car.telemetry().wheels[i].spin_speed;
            let guess = self.roll[i] - spin * (now - self.at);
            let round = std::f64::consts::TAU;
            self.roll[i] = angle + ((guess - angle) / round).round() * round;
            let p = w.translation.vector;
            let part = [
                unit(p.x, UNIT_M),
                unit(p.y, UNIT_M),
                unit(p.z, UNIT_M),
                unit(axle.x as f64, UNIT_Q),
                unit(axle.y as f64, UNIT_Q),
                unit(self.roll[i], UNIT_A),
            ];
            f[8 + i * WHEEL..][..WHEEL].copy_from_slice(&part);
        }
        self.at = now;
        if self.ghost.frames.len() >= MAX_FRAMES {
            return;
        }
        let t = now - self.t0;
        let last = self.ghost.frames.last();
        if !end && last.is_some_and(|l| t < l[0] as f64 * UNIT_T + 0.9 / RATE_HZ) {
            return;
        }
        f[0] = unit(t, UNIT_T);
        let mut p = body.translation.vector;
        if let Some(a) = self.placed {
            p -= m7_physics::nalgebra::Vector3::new(a.offset[0], a.lift, a.offset[1]);
        }
        for (k, v) in [p.x, p.y, p.z].into_iter().enumerate() {
            f[1 + k] = unit(v, UNIT_M);
        }
        for (k, v) in q(&body.rotation).to_array().into_iter().enumerate() {
            f[4 + k] = unit(v as f64, UNIT_Q);
        }
        f[N - 1] = unit(car.controls.steer, UNIT_Q);
        self.ghost.frames.push(f);
    }
}

impl Ghost {
    pub fn car(&self) -> &str {
        self.entry["class"]["car"].as_str().unwrap_or_default()
    }

    /// The run's time with its penalties [s].
    pub fn total(&self) -> f64 {
        self.entry["total_s"].as_f64().unwrap_or(f64::INFINITY)
    }

    /// The car `t` seconds after its start, for the render origin `o`; None past its finish.
    /// `view` for a course whose metres lie in the scene by `placed` (the lot's deck at
    /// sea, `course_run::OnDeck`; none: the scene's own).
    pub fn view_placed(
        &self,
        t: f64,
        o: [f64; 2],
        placed: Option<crate::lot_brick::Placement>,
    ) -> Option<View> {
        let Some(a) = placed else {
            return self.view(t, o);
        };
        let mut v = self.view(t, [o[0] - a.offset[0], o[1] - a.offset[1]])?;
        let up = Vec3::Y * a.lift as f32;
        v.chassis.p += up;
        for w in &mut v.wheels {
            w.p += up;
        }
        v.world = [
            v.world[0] + a.offset[0],
            v.world[1] + a.lift,
            v.world[2] + a.offset[1],
        ];
        Some(v)
    }

    pub fn view(&self, t: f64, o: [f64; 2]) -> Option<View> {
        let time = |f: &Frame| f[0] as f64 * UNIT_T;
        if t > time(self.frames.last()?) {
            return None;
        }
        let i = self.frames.partition_point(|f| time(f) <= t).max(1) - 1;
        let a = &self.frames[i];
        let b = self.frames.get(i + 1).unwrap_or(a);
        let dt = time(b) - time(a);
        let far = (1..4)
            .map(|k| ((b[k] as f64 - a[k] as f64) * UNIT_M).powi(2))
            .sum::<f64>()
            .sqrt();
        // (Put down elsewhere by a reset, faster than any car of ours drives: not a path.)
        let jump = far > JUMP_M as f64 + 100.0 * dt;
        let s = if jump || dt <= 0.0 {
            0.0
        } else {
            ((t - time(a)) / dt).clamp(0.0, 1.0)
        };
        let mix = |k: usize, u: f64| (a[k] as f64 + (b[k] as f64 - a[k] as f64) * s) * u;
        let turn = |f: &Frame| {
            Quat::from_array(std::array::from_fn(|k| (f[4 + k] as f64 * UNIT_Q) as f32)).normalize()
        };
        let world = std::array::from_fn(|k| mix(1 + k, UNIT_M));
        let body = Pose {
            p: crate::rewind::render(world, o),
            q: slerp(turn(a), turn(b), s as f32),
        };
        let wheels = std::array::from_fn(|i| {
            let k = 8 + i * WHEEL;
            let p = Vec3::from_array(std::array::from_fn(|j| mix(k + j, UNIT_M) as f32));
            let (x, y) = (mix(k + 3, UNIT_Q) as f32, mix(k + 4, UNIT_Q) as f32);
            let axle = Vec3::new(x, y, (1.0 - x * x - y * y).max(0.0).sqrt());
            let roll = mix(k + 5, UNIT_A) % std::f64::consts::TAU;
            Pose {
                p: body.p + body.q * p,
                q: body.q
                    * Quat::from_rotation_arc(Vec3::Z, axle)
                    * Quat::from_rotation_z(roll as f32),
            }
        });
        let mut ch = [0.0; crate::rewind::NCH];
        ch[crate::rewind::ch::STEER] = mix(N - 1, UNIT_Q) as f32;
        Some(View {
            chassis: body,
            world,
            vel: Vec3::ZERO,
            wheels,
            links: Default::default(),
            tyres: Default::default(),
            ch,
            sliding: false,
        })
    }

    /// The file: the result with one field more, `recording`: the car's look, the frames as
    /// differences from one to the next, compressed, as text (the browser's storage holds
    /// text alone).
    fn to_json(&self) -> String {
        let mut bytes = Vec::new();
        let mut last = [0i32; N];
        for f in &self.frames {
            for (v, l) in f.iter().zip(&mut last) {
                let d = v.wrapping_sub(*l);
                // (small either way: the sign in the lowest bit, seven bits to a byte)
                let mut z = ((d << 1) ^ (d >> 31)) as u32;
                while z >= 0x80 {
                    bytes.push(z as u8 | 0x80);
                    z >>= 7;
                }
                bytes.push(z as u8);
                *l = *v;
            }
        }
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&bytes, 6);
        let mut file = self.entry.clone();
        file["recording"] = serde_json::json!({
            "format": FORMAT,
            "paint": self.look.paint,
            "tyre": self.look.tyre.map(|(r, w)| [r, w]),
            "frames": to_base64(&packed),
        });
        file.to_string()
    }

    pub fn save(&self, path: &std::path::Path) {
        let dir = path.parent().unwrap_or(path);
        let _ = crate::store::create_dir_all(dir);
        // (The browser's storage is some megabytes for everything the game saves: one
        // ghost there, the last one.)
        #[cfg(target_arch = "wasm32")]
        for old in crate::store::list(dir) {
            let _ = crate::store::remove(&old);
        }
        // (Whole or not at all: the game may be closed while it is written.)
        #[cfg(not(target_arch = "wasm32"))]
        let done = {
            let part = path.with_extension("part");
            crate::store::write(&part, &self.to_json()).and_then(|_| std::fs::rename(&part, path))
        };
        #[cfg(target_arch = "wasm32")]
        let done = crate::store::write(path, &self.to_json());
        if let Err(e) = done {
            warn!("cannot save {}: {e}", path.display());
        }
    }

    /// Whether it sets out by `p` (x, z of its metres): within 25 m, the first frame kept
    /// being a tenth of a second or so past the line and the street a few metres wide.
    fn sets_out_at(&self, p: [f64; 2]) -> bool {
        self.frames.first().is_some_and(|f| {
            (f[1] as f64 * UNIT_M - p[0]).hypot(f[3] as f64 * UNIT_M - p[1]) < 25.0
        })
    }

    /// Whether it is a run of this car, place and course, with a time that can be beaten.
    fn is_of(&self, key: &Key) -> bool {
        self.car() == key.car
            && self.entry["challenge"] == key.place.as_str()
            && self.entry["version"] == key.course.as_str()
            && self.total() > 0.0
    }

    fn from_json(text: &str) -> Option<Ghost> {
        let mut entry: serde_json::Value = serde_json::from_str(text).ok()?;
        let v = entry.as_object_mut()?.remove("recording")?;
        let car = crate::cars::key_today(entry["class"]["car"].as_str()?).to_string();
        entry["class"]["car"] = car.into();
        entry["total_s"].as_f64()?;
        if v["format"].as_u64() != Some(FORMAT) {
            return None;
        }
        let packed = from_base64(v["frames"].as_str()?)?;
        // (No number takes more than five bytes.)
        let most = MAX_FRAMES * N * 5;
        let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&packed, most).ok()?;
        let mut bytes = bytes.into_iter();
        let mut frames = Vec::new();
        let mut last = [0i32; N];
        while !bytes.as_slice().is_empty() {
            for l in &mut last {
                let (mut z, mut shift) = (0u32, 0);
                loop {
                    let b = bytes.next()?;
                    z |= ((b & 0x7f) as u32).checked_shl(shift)?;
                    shift += 7;
                    if b < 0x80 {
                        break;
                    }
                }
                *l = l.wrapping_add((z >> 1) as i32 ^ -((z & 1) as i32));
            }
            // (A turn of no length, or time standing still, is no frame of ours.)
            let before = frames.last().is_some_and(|f: &Frame| f[0] >= last[0]);
            if before || last[4..8] == [0; 4] {
                return None;
            }
            frames.push(last);
        }
        let size = |k: usize| v["tyre"][k].as_f64().map(|x| x as f32);
        Some(Ghost {
            entry,
            look: Look {
                paint: v["paint"].as_u64()? as usize,
                tyre: size(0).zip(size(1)),
            },
            frames,
        })
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base 64 without padding.
fn to_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for k in 0..=c.len() {
            out.push(BASE64[(n >> (18 - 6 * k)) as usize & 63] as char);
        }
    }
    out
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for c in text.as_bytes().chunks(4) {
        let mut n = 0u32;
        for b in c {
            n = n << 6 | BASE64.iter().position(|x| x == b)? as u32;
        }
        n <<= 6 * (4 - c.len());
        out.extend_from_slice(&n.to_be_bytes()[1..c.len()]);
    }
    Some(out)
}

/// Which ghost drives along: `Runs::ghost`, chosen in the records pane's header.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Choice {
    None,
    /// The car's own best.
    #[default]
    Own,
    /// The best of any car in the place (the car's own while that one has no ghost).
    Place,
}

impl Choice {
    pub const ALL: [Choice; 3] = [Choice::None, Choice::Own, Choice::Place];

    pub fn label(self) -> &'static str {
        match self {
            Choice::None => "none",
            Choice::Own => "this car's best",
            Choice::Place => "the best of any car",
        }
    }

    /// The choice saved with the view settings.
    pub fn saved() -> Choice {
        let s = crate::quality::saved_setting(&crate::quality::file(), "ghost");
        let is = |c: &Choice| s.as_deref() == Some(c.label());
        Choice::ALL.into_iter().find(is).unwrap_or_default()
    }

    pub fn save(self) {
        crate::quality::save_setting(&crate::quality::file(), "ghost", self.label());
    }
}

/// What a ghost looks like. It is lit, never lights: a glow of its own would blind at
/// night, when the exposure opens.
pub struct Skin {
    /// How solid one surface is. The road ahead is seen through several (tail, seats,
    /// screen), so the whole car is more solid than this: 0.15 through four is 0.48.
    pub opacity: f32,
    pub tint: [f32; 3],
    /// How much light passes through, as through frosted glass: its shaded side is pale too.
    pub through: f32,
}

impl Default for Skin {
    /// (Choices, by eye: seen against road and sky, and the road seen through it.)
    fn default() -> Self {
        Skin {
            opacity: 0.15,
            tint: [0.8, 0.92, 1.0],
            through: 0.5,
        }
    }
}

/// The recorder and the ghosts there are for the run.
#[derive(Resource, Default)]
pub struct Ghosts {
    /// Saved to files (game runs; a tool run only reads them).
    persist: bool,
    skin: Skin,
    recording: Option<Recording>,
    /// The ghost of the driver's own car.
    own: Slot,
    /// The ghost of the place's best, where that is another car's and asked for.
    rival: Slot,
    /// The run's phase, the choice and the car when the ghosts were last looked for (None:
    /// look again).
    seen: Option<(Option<Phase>, Choice, u32)>,
}

/// The ghost kept under a key, read once.
#[derive(Default)]
struct Slot {
    key: Option<Key>,
    ghost: Option<Arc<Ghost>>,
}

impl Slot {
    /// `out`: where the run sets out (`Runs::sets_out`), for a ghost kept in the scene's
    /// metres. One that sets out elsewhere was recorded in other metres (scene packs before
    /// 6) and is no ghost here.
    fn fetch(&mut self, key: Option<Key>, out: Option<[f64; 2]>) {
        if self.key != key {
            let here = |g: &Ghost| out.is_none_or(|p| g.sets_out_at(p));
            let ghosts = key.iter().flat_map(Key::read).filter(here);
            self.ghost = ghosts.min_by(|a, b| a.total().total_cmp(&b.total())).map(Arc::new);
            self.key = key;
        }
    }
}

impl Ghosts {
    #[cfg(test)]
    pub fn best(&self) -> Option<&Arc<Ghost>> {
        self.own.ghost.as_ref()
    }

    #[cfg(test)]
    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// The ghost here written to its file, as `keep` does.
    #[cfg(test)]
    pub fn save(&self) {
        let (k, b) = (
            self.own.key.as_ref().unwrap(),
            self.own.ghost.as_ref().unwrap(),
        );
        b.save(&k.file());
        println!("the ghost: {}", k.file().display());
    }

    /// The ghost to race: the rival's only where it is the faster one (the place's best
    /// may be older than its car's ghost).
    fn wanted(&self, choice: Choice) -> Option<&Arc<Ghost>> {
        let (own, rival) = (self.own.ghost.as_ref(), self.rival.ghost.as_ref());
        match choice {
            Choice::None => None,
            Choice::Own => own,
            Choice::Place => rival
                .filter(|r| own.is_none_or(|o| r.total() < o.total()))
                .or(own),
        }
    }

    /// The run recorded finished and counts: kept if no ghost of its key is as fast, as the
    /// game's own bests are: by the clock's tenths, the coast road's records exactly.
    fn keep(&mut self, key: Key, entry: serde_json::Value, out: Option<[f64; 2]>) {
        let recorded = self.recording.take().map(|r| r.ghost);
        let Some(ghost) = recorded.filter(|g| g.frames.len() < MAX_FRAMES) else {
            return;
        };
        let ghost = Ghost { entry, ..ghost };
        let exact = !key.class.is_empty();
        self.own.fetch(Some(key), out);
        let beaten = |g: &Arc<Ghost>| match exact {
            true => ghost.total() < g.total(),
            false => tenths(ghost.total()) < tenths(g.total()),
        };
        if !self.own.ghost.as_ref().is_none_or(beaten) {
            return;
        }
        let ghost = Arc::new(ghost);
        self.own.ghost = Some(ghost.clone());
        // (The class can have become the record's on the way: the aid switched.)
        if self.rival.key == self.own.key {
            self.rival.ghost = Some(ghost.clone());
        }
        let Some(path) = self
            .own
            .key
            .as_ref()
            .map(Key::file)
            .filter(|_| self.persist)
        else {
            return;
        };
        // (Beside the frame: a coast run is some megabytes to pack.)
        let save = async move { ghost.save(&path) };
        bevy::tasks::IoTaskPool::get().spawn(save).detach();
    }
}

fn follow(mut ghosts: ResMut<Ghosts>, mut runs: ResMut<Runs>, sim: Res<SimRes>) {
    step(&mut ghosts, &mut runs, &sim.0);
}

/// The run followed: recorded while its clock goes, kept when it finishes and counts, and
/// the ghost of the place and car brought in before the start.
pub fn step(g: &mut Ghosts, runs: &mut Runs, sim: &crate::sim::Sim) {
    let car = &sim.cars[0];
    let now = sim.ticks as f64 * crate::sim::DT;
    if let Some((key, entry)) = runs.finished.take() {
        if let Some(r) = g.recording.as_mut() {
            r.take(car, now, true);
        }
        g.keep(key, entry, runs.sets_out());
        g.seen = None;
    }
    let run = runs.run.as_ref().map(|r| &r.1);
    let seen = Some((run.map(|r| r.phase), runs.ghost, car.car_gen));
    if seen != g.seen {
        g.seen = seen;
        let out = runs.sets_out();
        g.own.fetch(runs.ghost_key(sim), out);
        let best = Some(runs.place_best_key()).filter(|_| runs.ghost == Choice::Place);
        g.rival
            .fetch(best.flatten().filter(|k| Some(k) != g.own.key.as_ref()), out);
    }
    let Some(run) = run.filter(|r| r.phase == Phase::Running) else {
        g.recording = None;
        return;
    };
    if g.recording.as_ref().is_none_or(|r| r.t0 != run.t0) {
        let mut r = Recording::new(car, run.t0);
        r.placed = runs.placed();
        g.recording = Some(r);
    }
    if let Some(r) = g.recording.as_mut().filter(|r| now > r.at) {
        r.take(car, now, false);
    }
}

/// It fades out as it comes this near the driver's car, middle to middle [m]: from a car's
/// length and a half to where the two would be drawn into each other (choices).
const FADE: [f32; 2] = [6.0, 3.0];

/// The ghost as drawn, on its root.
#[derive(Component)]
struct Drawn {
    ghost: Arc<Ghost>,
    material: Handle<StandardMaterial>,
}

/// The ghost of the run under way where it was at this time of its own run; none with the
/// clock standing. (Replaying: where it was at the time shown.)
#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    ghosts: Res<Ghosts>,
    runs: Res<Runs>,
    sim: Res<SimRes>,
    rewind: Res<crate::replay::Rewind>,
    drawn_as: Res<car_view::DrawnAs>,
    mut drawn: Query<(Entity, &mut Drawn, &mut Shown)>,
    parts: Query<(Entity, &CarVisual)>,
    mut visible: Query<(&CarVisual, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let run = runs.run.as_ref().map(|r| &r.1);
    let want = ghosts.wanted(runs.ghost);
    let want = want.filter(|_| run.is_some_and(|r| r.phase != Phase::Idle));
    let mut there = false;
    for (root, mut d, mut shown) in &mut drawn {
        // (A new best of the same car drives in the car drawn already.)
        let like = |w: &&Arc<Ghost>| w.car() == d.ghost.car() && w.look == d.ghost.look;
        let Some(w) = want.filter(like) else {
            car_view::despawn(&mut commands, root, &parts);
            continue;
        };
        if !Arc::ptr_eq(w, &d.ghost) {
            d.ghost = w.clone();
        }
        there = true;
        let now = match rewind.active {
            true => rewind.head.t,
            false => sim.0.ticks as f64 * crate::sim::DT,
        };
        let running = run.filter(|r| r.phase == Phase::Running && now >= r.t0);
        let placed = runs.placed();
        let view = running.and_then(|r| {
            d.ghost
                .view_placed(now - r.t0, crate::origin::get(), placed)
        });
        let car = &sim.0.cars[0];
        let mut opacity = 0.0;
        if let Some(v) = view {
            let own = rewind.shown().map_or_else(
                || car_view::iso_to_transform(&car.car.chassis_pose()).translation,
                |v| v.chassis.p,
            );
            let far = (v.chassis.p.distance(own) - FADE[1]) / (FADE[0] - FADE[1]);
            opacity = ghosts.skin.opacity * far.clamp(0.0, 1.0);
            shown.view = v;
        }
        let [r, g, b] = ghosts.skin.tint;
        let colour = Color::srgba(r, g, b, opacity);
        if materials
            .get(&d.material)
            .is_some_and(|m| m.base_color != colour)
        {
            if let Some(mut m) = materials.get_mut(&d.material) {
                m.base_color = colour;
            }
        }
        let vis = if opacity > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for (_, mut v) in visible.iter_mut().filter(|(of, _)| of.0 == root) {
            v.set_if_neq(vis);
        }
    }
    let Some(ghost) = want.filter(|_| !there) else {
        return;
    };
    let Some(kind) = CarKind::all().find(|k| k.key() == ghost.car()) else {
        return;
    };
    // (The driver's own car is the pattern where it is the same one. Another kind's takes
    // about 0.3 s to build, once, as a rule while the car stands in the start box. It is
    // only drawn: the frozen figures, as for the model exports.)
    let other;
    let like = if sim.0.cars[0].kind == kind {
        &sim.0.cars[0]
    } else {
        other = SimCar::new(kind, sim.0.terrain.clone(), Settings::fixture());
        &other
    };
    let (look, files) = (ghost.look, drawn_as.files);
    let root = car_view::spawn_kind(
        &mut commands,
        like,
        look,
        files,
        &mut meshes,
        &mut materials,
    );
    commands.entity(root).insert(Drawn {
        ghost: ghost.clone(),
        material: materials.add(StandardMaterial {
            base_color: Color::NONE,
            alpha_mode: AlphaMode::Blend,
            diffuse_transmission: ghosts.skin.through,
            perceptual_roughness: 0.9,
            ..default()
        }),
    });
}

/// A ghost's parts as they come: its one see-through material in place of the car's paint
/// (which is in the meshes' colours), no shadow, and no suspension links (they are not
/// recorded).
#[allow(clippy::type_complexity)]
fn dress(
    mut commands: Commands,
    drawn: Query<&Drawn>,
    mut new: Query<(Entity, &mut Mesh3d, Option<&CarVisual>, Has<LinkRod>), Added<Mesh3d>>,
    parents: Query<&ChildOf>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for (e, mut mesh, top, link) in &mut new {
        let root = top.map_or_else(|| parents.root_ancestor(e), |t| t.0);
        let Ok(d) = drawn.get(root) else {
            continue;
        };
        if link {
            commands.entity(e).despawn();
            continue;
        }
        if let Some(mut plain) = meshes.get(&mesh.0).cloned() {
            plain.remove_attribute(Mesh::ATTRIBUTE_COLOR);
            mesh.0 = meshes.add(plain);
        }
        commands.entity(e).insert((
            MeshMaterial3d(d.material.clone()),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    }
}

pub struct GhostPlugin {
    pub persist: bool,
}

impl Plugin for GhostPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Ghosts {
            persist: self.persist,
            ..default()
        })
        .add_systems(
            Update,
            follow
                .in_set(crate::Stage::Physics)
                .after(crate::course_run::update_runs),
        )
        .add_systems(
            Update,
            (draw, dress)
                .chain()
                .after(crate::Stage::Physics)
                .before(crate::Stage::View),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rewind::render;
    use serde_json::json;

    /// The entry of a run under `key`, as far as a ghost reads it: it names its place, its
    /// course and its car, as a saved one does (`course_run::Runs::result`).
    fn result(key: &Key, total: f64) -> serde_json::Value {
        json!({
            "challenge": key.place,
            "version": key.course,
            "class": { "car": key.car },
            "total_s": total,
        })
    }

    /// A car driven off the lot's start with some steering and stopped short of the wall:
    /// recorded at every `nth` of 60 looks a second, and its poses [s, world place, body,
    /// wheels] at every look.
    #[allow(clippy::type_complexity)]
    fn drive(
        kind: CarKind,
        seconds: f64,
        nth: u32,
    ) -> (Ghost, Vec<(f64, [f64; 3], Quat, [Pose; 4])>) {
        let mut sim = crate::sim::Sim::new();
        sim.set_car(0, kind);
        for _ in 0..500 {
            sim.tick(&Default::default());
        }
        let t0 = sim.ticks as f64 * crate::sim::DT;
        let mut r = Recording::new(&sim.cars[0], t0);
        let mut seen = Vec::new();
        for look in 0..(seconds * 60.0) as u32 {
            let raw = crate::controls::shaping::RawInput {
                throttle: if look < 420 { 1.0 } else { 0.0 },
                brake: if look < 420 { 0.0 } else { 0.5 },
                steer: (look as f64 * 0.02).sin() * 0.4,
                ..Default::default()
            };
            sim.advance(1.0 / 60.0, &raw);
            let now = sim.ticks as f64 * crate::sim::DT;
            if look % nth == 0 {
                r.take(&sim.cars[0], now, false);
            }
            let pose = |p: &m7_physics::nalgebra::Isometry3<f64>| {
                let (v, q) = (p.translation.vector, p.rotation);
                Pose {
                    p: render([v.x, v.y, v.z], [0.0; 2]),
                    q: Quat::from_xyzw(q.i as f32, q.j as f32, q.k as f32, q.w as f32),
                }
            };
            let car = &sim.cars[0].car;
            let v = car.chassis_pose().translation.vector;
            let body = pose(&car.chassis_pose()).q;
            let wheels = std::array::from_fn(|i| pose(&car.wheel_pose(i)));
            seen.push((now - t0, [v.x, v.y, v.z], body, wheels));
        }
        let key = Key {
            car: kind.key().into(),
            ..default()
        };
        r.ghost.entry = result(&key, seconds);
        (r.ghost, seen)
    }

    /// The ghost is where the car was, at the frames kept and between them.
    #[test]
    fn a_ghost_goes_where_the_car_went() {
        for kind in CarKind::ALL {
            let (g, seen) = drive(kind, 12.0, 1);
            assert!(
                g.frames.len() < seen.len() * 6 / 10,
                "{kind:?}: 30 a second"
            );
            for (t, at, body, wheels) in &seen[..seen.len() - 2] {
                let v = g.view(*t, [0.0; 2]).unwrap();
                let off = v.chassis.p.distance(render(*at, [0.0; 2]));
                assert!(off < 0.01, "{kind:?} {t:.2} s: {off} m off");
                assert!(v.chassis.q.angle_between(*body) < 0.01, "{kind:?} {t:.2} s");
                for (i, (a, b)) in v.wheels.iter().zip(wheels).enumerate() {
                    assert!(a.p.distance(b.p) < 0.02, "{kind:?} {t:.2} s, wheel {i}");
                    let turn = a.q.angle_between(b.q);
                    assert!(turn < 0.15, "{kind:?} {t:.2} s, wheel {i}: {turn} rad off");
                }
            }
            assert!(g.view(13.0, [0.0; 2]).is_none(), "gone past its finish");
        }
    }

    /// The wheels roll on the right way and as far as they did, also where they turn more
    /// than half round from one frame to the next (here with 15 looks a second, from 50 km/h;
    /// with 30 from 100).
    #[test]
    fn a_ghosts_fast_wheels_roll_as_they_did() {
        let (g, seen) = drive(CarKind::Scheggia, 9.0, 4);
        let roll = |f: &Frame| f[8 + 5] as f64 * UNIT_A;
        let most = g
            .frames
            .windows(2)
            .map(|w| (roll(&w[1]) - roll(&w[0])).abs());
        let most = most.fold(0.0, f64::max);
        assert!(most > 3.3, "never past half a turn: {most} rad");
        for (t, _, _, wheels) in &seen[..seen.len() - 8] {
            let v = g.view(*t, [0.0; 2]).unwrap();
            for (i, (a, b)) in v.wheels.iter().zip(wheels).enumerate() {
                let turn = a.q.angle_between(b.q);
                assert!(turn < 0.2, "{t:.2} s, wheel {i}: {turn} rad off");
            }
        }
    }

    /// The file gives back the run bit for bit and is small; a damaged one, or another
    /// format's, is no ghost.
    #[test]
    fn a_ghost_survives_its_file() {
        let (mut g, _) = drive(CarKind::Peperina, 20.0, 1);
        // (A field of the leaderboard's that this game does not know comes back too.)
        g.entry["driver"] = json!("Ann \"é\"");
        g.entry["later"] = json!([1, null]);
        let text = g.to_json();
        assert_eq!(Ghost::from_json(&text), Some(g));
        println!("a ghost's file: {} bytes a second", text.len() / 20);
        assert!(text.len() < 20 * 3000, "{} bytes", text.len());
        assert_eq!(Ghost::from_json(&text[..text.len() / 2]), None);
        assert_eq!(
            Ghost::from_json(&text.replace("\"frames\":\"", "\"frames\":\"AAAA")),
            None
        );
        assert_eq!(
            Ghost::from_json(&text.replace("\"format\":1", "\"format\":2")),
            None
        );
        assert_eq!(Ghost::from_json(&text.replace("total_s", "score")), None);
        for n in 0..20u8 {
            let bytes: Vec<u8> = (0..n).map(|k| k.wrapping_mul(83)).collect();
            assert_eq!(from_base64(&to_base64(&bytes)).unwrap(), bytes);
        }
    }

    /// A reset's jump on the way is not driven through.
    #[test]
    fn a_ghost_jumps_where_the_car_was_put_down() {
        let at = |t: i32, x: i32| {
            let mut f = [0; N];
            (f[0], f[1], f[7]) = (t, x, 32767);
            f
        };
        let g = Ghost {
            frames: vec![at(0, 0), at(1000, 200_000), at(1033, 900_000)],
            ..default()
        };
        let x = |t: f64| g.view(t, [0.0; 2]).unwrap().chassis.p.x;
        assert_eq!((x(0.5), x(1.02), x(1.033)), (10.0, 20.0, 90.0));
    }

    /// A finished run is kept when it beats the ghost there is, a slower one or a tie not.
    #[test]
    fn the_faster_run_is_the_ghost() {
        let terrain = crate::sim::Sim::new().terrain.clone();
        let car = SimCar::new(CarKind::Scheggia, terrain, Settings::fixture());
        let mut g = Ghosts::default();
        let key = |car: &str| Key {
            car: car.into(),
            ..default()
        };
        let mut finish = |k: &str, total: f64| {
            g.recording = Some(Recording::new(&car, 0.0));
            g.keep(key(k), result(&key(k), total), None);
            g.best().map(|b| b.total())
        };
        assert_eq!(finish("a", 60.0), Some(60.0));
        assert_eq!(finish("a", 61.0), Some(60.0));
        assert_eq!(finish("a", 59.98), Some(60.0), "the same on the clock");
        assert_eq!(finish("a", 58.0), Some(58.0));
        assert_eq!(finish("b", 90.0), Some(90.0), "another car's");
    }

    /// A file is the ghost of the run it names, not of the name it was put under.
    #[test]
    fn a_ghost_is_of_its_own_run() {
        let key = |car: &str, place: &str, course: &str| Key {
            car: car.into(),
            place: place.into(),
            course: course.into(),
            ..default()
        };
        let of = |total: f64| Ghost {
            entry: result(&key("berta", "yard", "v"), total),
            ..default()
        };
        assert!(of(60.0).is_of(&key("berta", "yard", "v")));
        assert!(!of(60.0).is_of(&key("paciosa", "yard", "v")));
        assert!(!of(60.0).is_of(&key("berta", "circuit", "v")));
        assert!(!of(60.0).is_of(&key("berta", "yard", "w")));
        assert!(!of(0.0).is_of(&key("berta", "yard", "v")), "never beaten");
    }

    /// A ghost kept in other metres than the scene's now does not set out at its start line.
    #[test]
    fn a_ghost_of_other_metres_does_not_set_out_here() {
        let (g, seen) = drive(CarKind::Scheggia, 1.0, 1);
        let p = seen[0].1;
        assert!(g.sets_out_at([p[0], p[2]]));
        assert!(!g.sets_out_at([p[0] + 200.0, p[2]]));
        assert!(!Ghost::default().sets_out_at([0.0; 2]), "nothing recorded");
    }

    /// The ghost in the game's own systems: none before the clock runs; then there with its
    /// own material on every part, no suspension links and the steps of its run; gone with
    /// the choice "none"; the driver's car untouched by all of it.
    #[test]
    fn a_ghost_is_drawn_beside_the_car() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_resource::<crate::replay::Rewind>();
        // (The renderer's own plugin does this in the game.)
        app.register_required_components::<Mesh3d, Visibility>();
        let mut sim = crate::sim::Sim::new();
        let mut runs = Runs::for_tests();
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
        crate::course_run::arm_here(&mut runs, &mut sim);
        app.insert_resource(SimRes(sim)).insert_resource(runs);
        app.add_plugins((car_view::CarViewPlugin, GhostPlugin { persist: false }));
        app.update();
        let count = |app: &mut App| {
            let w = app.world_mut();
            let ghost = w.query_filtered::<Entity, With<Drawn>>().iter(w).next();
            let all: Vec<_> = w
                .query::<(&CarVisual, &Visibility, Has<LinkRod>)>()
                .iter(w)
                .map(|(of, v, l)| (Some(of.0) == ghost, *v != Visibility::Hidden, l))
                .collect();
            let n = |g: bool| all.iter().filter(|p| p.0 == g && p.1).count();
            let links = all.iter().filter(|p| p.0 && p.2).count();
            (n(true), n(false), links)
        };
        let (_, own, _) = count(&mut app);
        assert!(own > 4);
        // A run of 2 s whose car stood 10 m off.
        let (mut g, _) = drive(CarKind::Piera, 2.0, 1);
        let at = app.world().resource::<SimRes>().0.cars[0]
            .car
            .chassis_pose()
            .translation;
        for f in &mut g.frames {
            f[1] = ((at.x + 10.0) / UNIT_M) as i32;
            f[3] = (at.z / UNIT_M) as i32;
        }
        app.world_mut().resource_mut::<Ghosts>().own.ghost = Some(Arc::new(g.clone()));
        app.update();
        app.update();
        assert_eq!(count(&mut app), (0, own, 0), "armed: not seen yet");
        let start = |app: &mut App, ago: f64| {
            let now = app.world().resource::<SimRes>().0.ticks as f64 * crate::sim::DT;
            let mut runs = app.world_mut().resource_mut::<Runs>();
            let run = &mut runs.run.as_mut().unwrap().1;
            (run.phase, run.t0) = (Phase::Running, now - ago);
            app.update();
        };
        start(&mut app, 1.0);
        let (seen, own2, links) = count(&mut app);
        assert!(
            seen > 4 && own2 == own && links == 0,
            "{seen} {own2} {links}"
        );
        let w = app.world_mut();
        let mine = w.query::<&Drawn>().single(w).unwrap().material.clone();
        let root = w.query_filtered::<Entity, With<Drawn>>().single(w).unwrap();
        let parts = w.query::<(Entity, &MeshMaterial3d<StandardMaterial>)>();
        let of = |mut e: Entity| {
            while let Some(up) = w.get::<ChildOf>(e) {
                e = up.parent();
            }
            w.get::<CarVisual>(e).map(|v| v.0)
        };
        let (mut dressed, mut other) = (0, 0);
        for (e, m) in parts.iter_manual(w) {
            assert_eq!(m.0 == mine, of(e) == Some(root));
            *(if m.0 == mine {
                &mut dressed
            } else {
                &mut other
            }) += 1;
        }
        assert!(dressed > 6 && other > 6, "{dressed} {other}");
        // A new best of the same car takes over the car drawn.
        g.entry["total_s"] = json!(1.0);
        app.world_mut().resource_mut::<Ghosts>().own.ghost = Some(Arc::new(g));
        app.update();
        let w = app.world_mut();
        let (again, d) = w.query::<(Entity, &Drawn)>().single(w).unwrap();
        assert!(again == root && d.ghost.total() == 1.0);
        start(&mut app, 3.0);
        assert_eq!(count(&mut app).0, 0, "past its finish");
        app.world_mut().resource_mut::<Runs>().ghost = Choice::None;
        app.update();
        app.update();
        let w = app.world_mut();
        assert_eq!(w.query::<&Drawn>().iter(w).count(), 0);
        assert_eq!(count(&mut app), (0, own, 0));
    }

    /// "The best of any car": the ghost of the car that holds the place's record, with the
    /// driver's own car another one; the own best while the record's car has no ghost.
    #[test]
    fn the_places_best_is_another_cars_ghost() {
        let mut sim = crate::sim::Sim::new();
        let mut runs = Runs::for_tests();
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
        crate::course_run::arm_here(&mut runs, &mut sim);
        let best = |total| crate::courses::Best {
            total: Some(total),
            ..default()
        };
        for (car, total) in [("scheggia", 60.0), ("berta", 50.0)] {
            runs.bests
                .rows
                .insert(("yard".into(), car.into()), best(total));
        }
        runs.ghost = Choice::Place;
        let mut g = Ghosts::default();
        step(&mut g, &mut runs, &sim);
        assert!(g.rival.ghost.is_none(), "the minibus has no ghost yet");
        let key = runs.place_best_key().unwrap();
        let berta = Ghost {
            entry: result(&key, 50.0),
            ..default()
        };
        berta.save(&key.file());
        // (Looked for once: found when the place is entered again.)
        let mut g = Ghosts::default();
        step(&mut g, &mut runs, &sim);
        let there = g.wanted(Choice::Place).unwrap().clone();
        assert_eq!(*there, berta);
        // The same one through the start and to the finish: not read or built again.
        for phase in [Phase::Armed, Phase::Running, Phase::Done] {
            runs.run.as_mut().unwrap().1.phase = phase;
            step(&mut g, &mut runs, &sim);
            assert!(Arc::ptr_eq(g.wanted(Choice::Place).unwrap(), &there));
        }
        // A quicker ghost of the driver's own is the one to race, also before the record
        // is known to be theirs; then the minibus is no rival.
        let mine = Ghost {
            entry: result(&runs.ghost_key(&sim).unwrap(), 48.0),
            ..berta.clone()
        };
        g.own.ghost = Some(Arc::new(mine));
        assert_eq!(g.wanted(Choice::Place).unwrap().total(), 48.0);
        let row = ("yard".into(), "scheggia".into());
        runs.bests.rows.insert(row, best(48.0));
        g.seen = None;
        step(&mut g, &mut runs, &sim);
        assert!(g.rival.ghost.is_none());
    }

    /// A player's folder with every shape of saved time there has been: runs of the coast road noted
    /// with the scene's name and fingerprint, on the course as it is and on an older version of it, best
    /// times and ghosts under the cars' keys of today and of before. What is shown of each was written down
    /// from the last build that drove on scene files, which gives the same lines on these same files: a row
    /// or a ghost belongs to its course by the course's version, never by the scene's fingerprint.
    #[test]
    fn a_players_older_files_are_read_as_ever() {
        use crate::challenges::Place;
        // The versions of today: the coast road's by its file, the circuit's by its course.
        let coast = crate::races::named("coast").unwrap().race.version.clone();
        let sim = crate::sim::Sim::new();
        let mut runs = Runs::for_tests();
        crate::course_run::step(&mut runs, &mut { sim }, false);
        let circuit = runs.courses.iter().find(|c| c.place == Place::Circuit).unwrap().version();
        assert_eq!((coast.as_str(), circuit.as_str()), ("17d1d01d", "ced83083"));
        // (the coast road's course before today's: its ghosts are still found under their old names)
        let before = "a2c12348".to_string();

        let dir = std::env::temp_dir().join(format!("m7-older-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, text: &str| {
            let p = dir.join(name);
            std::fs::write(&p, text).unwrap();
            p
        };
        let run = |version: &str, car: &str, name: &str, time: f64| {
            json!({"course": "tusa-cefalu", "start": "Lampare", "version": version, "scene": "tusa-cefalu 1a2b3c4d",
                "driver": "Ann", "car": car, "car_name": name, "fitted": "tyres road", "input_aid": false, "road": "",
                "time_s": time, "time": "", "resets": 1, "splits": [{"name": "Milianni", "m": 4750.0, "time_s": 290.5}],
                "date": "2026-12-20", "game": "0.4.0"})
        };
        let note = |version: &str| {
            json!({"version": version, "scene": "tusa-cefalu 1a2b3c4d", "start": "Lampare", "finish": "Cefalù",
                "length_m": 24129.0, "splits": [{"name": "Milianni", "m": 4750.0}], "first_seen": "2026-12-20"})
        };
        let records = json!({"about": "", "format": 1, "courses": [note("0ld0ld00"), note(&coast)], "runs": [
            run(&coast, "piera", "la Piera", 1300.0), run(&coast, "city-car", "City car", 1250.0),
            run("0ld0ld00", "piera", "la Piera", 1100.0)]});
        runs.records = crate::road_records::Records::load(&file("road_records.json", &records.to_string()));
        // (each car's old key, and today's beside it for one of them)
        let times = r#"{"yard": {"roadster": {"best_s": 90.5, "furthest": 9}, "scheggia": {"best_s": 88.0, "furthest": 9},
            "city-car": {"best_s": 107.3, "furthest": 9}, "saloon": {"best_s": 101.0, "furthest": 9}},
            "circuit": {"hatchback-4x4": {"best_s": 71.5, "furthest": 4, "driving_s": 61.5, "cones": 1, "missed": 0, "over": 0,
            "name": "Ann", "date": "2026-12-16"}, "cup-hatchback": {"best_s": 66.0, "furthest": 4}, "peperina": {"best_s": null, "furthest": 2}}}"#;
        runs.bests = crate::courses::Bests::load(&file("best_times.json", times));

        let list = crate::challenge_list::list();
        let mut shown = Vec::new();
        for id in ["coast", "yard", "circuit"] {
            let e = list.iter().find(|e| e.id == id).unwrap();
            for l in crate::road_board::fame(e, &runs, false) {
                shown.push(format!("{id}: {} ({}) {:.1}, {} splits, {}", l.rec.class.car, l.rec.class.car_label, l.rec.time, l.rec.splits.len(), l.setup));
            }
            shown.push(format!("{id}, the row's best: {:?}", ["piera", "scheggia", "peperina"].map(|c| crate::road_board::row(e, &runs, c).best)));
        }
        shown.extend(runs.records.courses.iter().map(|c| c.summary()));

        // Ghosts: each under the file name the game gives its key, and found by that key alone. The file is a fixed
        // text: two moments of a run, packed by another program after `to_json`'s description.
        const FRAMES: &str = "eJw7wbh88k7HD3rvF79TYmBg+Pef+QJ/P/MPLiD7EpRxgvEKlDWB+RqUdYNlu/gJxgkcDOjgBCOYmsAMpm6wMAAATq8ZNQ";
        let file = |k: &Key| {
            let mut v = result(k, 100.0);
            v["recording"] = json!({"format": 1, "paint": 2, "tyre": [0.25, 0.125], "frames": FRAMES});
            v.to_string()
        };
        // (the coast road's class, in the words of its record)
        let class = crate::course_run::class_words(&runs.records.runs[0].class);
        let key = |place: &str, car: &str, course: &str| Key {
            place: place.into(),
            car: car.into(),
            class: if place == "coast" { class.clone() } else { String::new() },
            course: course.into(),
        };
        let mut names = Vec::new();
        for (place, car, course) in [("coast", "piera", &before), ("coast", "city-car", &before), ("coast", "piera", &"0ld0ld00".to_string()),
            ("circuit", "camoscio", &circuit), ("circuit", "hatchback-4x4", &circuit)] {
            let k = key(place, car, course);
            crate::store::create_dir_all(k.file().parent().unwrap()).unwrap();
            crate::store::write(&k.file(), &file(&k)).unwrap();
            let found = |k: Key| {
                let mut s = Slot::default();
                s.fetch(Some(k), None);
                s.ghost
            };
            let g = found(k.clone()).unwrap_or_else(|| panic!("{k:?}"));
            assert_eq!((g.look.paint, g.look.tyre, g.frames.len()), (2, Some((0.25, 0.125)), 2));
            let (a, b) = (g.frames[0], g.frames[1]);
            assert_eq!((&a[..8], a[N - 1]), (&[100, -68_625_620, 3000, -36_555_000, 0, 0, 0, 32_767][..], -1500));
            assert_eq!((b[0], b[1], b[8 + 3 * WHEEL], b[8 + 3 * WHEEL + 5]), (200, -68_625_100, 1003, 600));
            assert!(found(key(place, car, "another")).is_none());
            names.push(k.file().file_name().unwrap().to_string_lossy().into_owned());
            let _ = std::fs::remove_file(k.file());
        }
        // La Berta's, driven while her key was `bus`: hers under today's.
        let (was, now) = (key("circuit", "bus", &circuit), key("circuit", "berta", &circuit));
        crate::store::write(&was.file(), &file(&was)).unwrap();
        let hers = || {
            let mut s = Slot::default();
            s.fetch(Some(now.clone()), None);
            let g = s.ghost.expect("the ghost of an earlier key");
            (g.car().to_string(), g.total())
        };
        assert_eq!(hers(), ("berta".into(), 100.0));
        // (Of two, the faster; one that cannot be read is passed over.)
        for (total, best) in [(110.0, 100.0), (90.0, 90.0)] {
            let mut v: serde_json::Value = serde_json::from_str(&file(&now)).unwrap();
            v["total_s"] = json!(total);
            crate::store::write(&now.file(), &v.to_string()).unwrap();
            assert_eq!(hers().1, best);
        }
        crate::store::write(&now.file(), "{").unwrap();
        assert_eq!(hers().1, 100.0);
        for k in [&was, &now] {
            let _ = std::fs::remove_file(k.file());
        }
        const SHOWN: [&str; 13] = [
            "coast: city-car (City car) 1250.0, 1 splits, tyres road, aids off",
            "coast: piera (la Piera) 1300.0, 1 splits, tyres road, aids off",
            "coast, the row's best: [\"21:40.0\", \"-\", \"-\"]",
            "yard: scheggia (la Scheggia) 88.0, 0 splits, -",
            "yard: roadster (roadster) 90.5, 0 splits, -",
            "yard: saloon (saloon) 101.0, 0 splits, -",
            "yard: city-car (city-car) 107.3, 0 splits, -",
            "yard, the row's best: [\"-\", \"1:28.0\", \"-\"]",
            "circuit: cup-hatchback (cup-hatchback) 66.0, 0 splits, -",
            "circuit: hatchback-4x4 (hatchback-4x4) 71.5, 0 splits, -",
            "circuit, the row's best: [\"-\", \"-\", \"-\"]",
            "Lampare to Cefalù, 24.13 km, 1 splits; scene tusa-cefalu 1a2b3c4d; first seen 2026-12-20",
            "Lampare to Cefalù, 24.13 km, 1 splits; scene tusa-cefalu 1a2b3c4d; first seen 2026-12-20",
        ];
        const NAMES: [&str; 5] = [
            "coast-piera-edde93d0.json",
            "coast-city-car-edde93d0.json",
            "coast-piera-df0e199f.json",
            "circuit-camoscio-adc76e6c.json",
            "circuit-hatchback-4x4-adc76e6c.json",
        ];
        assert_eq!(shown, SHOWN);
        assert_eq!(names, NAMES);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

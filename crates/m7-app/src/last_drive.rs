//! The last minute of the drive, kept in memory for a note (`notes`), and the place a recorded
//! drive starts from (`--replay`): the drive recorder's rows as they are written, with the
//! car's whole pose and motion in their last columns, so that a recording which begins in the
//! middle of a drive can be driven again from its first row.
//!
//! What is driven again is the inputs (open loop): the car is the recorded kind on its default
//! setup, and what its springs, tyres and hands were doing at the first row is not recorded.
//! It parts from the recorded car as time goes, soonest where the tyres slide.

use crate::cars::CarKind;
use crate::controls::shaping::RawInput;
use crate::scene::SceneId;
use crate::sim::Sim;
use crate::transfer_lever;
use m7_physics::TransferPlace;
use m7_physics::nalgebra::{Quaternion, UnitQuaternion, Vector3};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How much of the drive is kept [s of simulated time].
pub const KEPT_S: f64 = 60.0;

/// Columns appended to the drive recorder's row, after every other: the chassis' attitude
/// (quaternion), the centre of gravity's speed upwards in chassis axes [m/s] (`vx` and `vz` are
/// among the first columns), the angular velocity in chassis axes [rad/s], how often the
/// car has been put somewhere (a reset, a jump, a change of car or scene), the area of the
/// world scene whose metres the position is in (empty on the lot), and the 4x4 lever's place.
pub const HEADER: &str = "qw,qx,qy,qz,vy,wx,wy,wz,puts,area,lever";

/// The appended fields for one row (same order as [`HEADER`]).
pub fn fields(sim: &Sim) -> String {
    let car = &sim.cars[0].car;
    let rot = car.chassis_pose().rotation;
    let (q, v, w) = (rot.quaternion(), rot.inverse() * car.velocity(), car.angular_velocity());
    let area = sim.world.as_ref().map_or("", |w| w.area.as_str());
    format!(
        "{:.6},{:.6},{:.6},{:.6},{:.3},{:.4},{:.4},{:.4},{},{area},{}",
        q.w, q.i, q.j, q.k, v.y, w.x, w.y, w.z, sim.cars[0].resets, transfer_lever::key(car.transfer_place())
    )
}

/// The rows of the last `KEPT_S`.
#[derive(Default)]
pub struct Kept(VecDeque<(f64, String)>);

impl Kept {
    /// A row written at sim time `t`.
    pub fn push(&mut self, t: f64, row: &str) {
        self.0.push_back((t, row.to_string()));
        while self.0.front().is_some_and(|(first, _)| t - first > KEPT_S) {
            self.0.pop_front();
        }
    }

    /// How much is kept [s].
    pub fn seconds(&self) -> f64 {
        match (self.0.front(), self.0.back()) {
            (Some(a), Some(b)) => b.0 - a.0,
            _ => 0.0,
        }
    }

    /// The rows as a recording under `header`; `None` when nothing was driven.
    pub fn text(&self, header: &str) -> Option<String> {
        if self.0.len() < 2 {
            return None;
        }
        let mut s = format!("{header}\n");
        for (_, row) in &self.0 {
            s += row;
            s.push('\n');
        }
        Some(s)
    }
}

/// Where a recorded row has the car, and how it moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub car: CarKind,
    pub scene: SceneId,
    pub area: String,
    /// How often the car had been put somewhere.
    pub puts: u32,
    /// Centre of gravity [m].
    pub cg: Vector3<f64>,
    pub rot: UnitQuaternion<f64>,
    /// Speed and angular velocity in chassis axes [m/s, rad/s].
    pub v: Vector3<f64>,
    pub w: Vector3<f64>,
    pub lever: TransferPlace,
}

impl Pose {
    /// Whether the car was put here since `before`, not driven here.
    pub fn is_put(&self, before: &Pose) -> bool {
        let place = |p: &Pose| (p.puts, p.car, p.scene, p.area.clone());
        place(self) != place(before)
    }
}

/// The columns of a recording that say where the car was.
pub struct Columns {
    figures: [usize; 14],
    car: usize,
    scene: usize,
    puts: usize,
    area: usize,
    /// (None: a recording of before it was there; the lever is out.)
    lever: Option<usize>,
}

impl Columns {
    /// Those of a recording with this header; `None` for one of before they were recorded.
    pub fn of(header: &str) -> Option<Columns> {
        let head: Vec<&str> = header.split(',').map(str::trim).collect();
        let col = |n: &str| head.iter().position(|c| *c == n);
        let names = ["x", "y", "z", "qw", "qx", "qy", "qz", "vx", "vy", "vz", "wx", "wy", "wz", "t"];
        let mut at = [0; 14];
        for (a, n) in at.iter_mut().zip(names) {
            *a = col(n)?;
        }
        Some(Columns {
            figures: at,
            car: col("car")?,
            scene: col("scene")?,
            puts: col("puts")?,
            area: col("area")?,
            lever: col("lever"),
        })
    }

    pub fn pose(&self, line: &str) -> Option<Pose> {
        let c: Vec<&str> = line.split(',').map(str::trim).collect();
        let mut n = [0.0f64; 14];
        for (n, i) in n.iter_mut().zip(self.figures) {
            *n = c.get(i)?.parse().ok().filter(|v: &f64| v.is_finite())?;
        }
        let q = Quaternion::new(n[3], n[4], n[5], n[6]);
        Some(Pose {
            car: CarKind::saved(c.get(self.car)?)?,
            scene: SceneId::parse(c.get(self.scene)?)?,
            area: c.get(self.area)?.to_string(),
            puts: c.get(self.puts)?.parse().ok()?,
            cg: Vector3::new(n[0], n[1], n[2]),
            rot: UnitQuaternion::try_new(q, 0.5)?,
            v: Vector3::new(n[7], n[8], n[9]),
            w: Vector3::new(n[10], n[11], n[12]),
            lever: match self.lever {
                Some(i) => transfer_lever::by_key(c.get(i)?).ok()?,
                None => TransferPlace::High2,
            },
        })
    }
}

/// How long the ground round a place may take to be read [s] (a choice: a slow disk's).
const GROUND_S: u64 = 60;
/// How long the car stands with the recorded inputs for its hands and its gears [s] (a choice:
/// a change of a box without synchromesh takes the longest, about a second).
const READY_S: f64 = 8.0;

/// Waits until the ground round the car is read (the world scene), as the game does.
pub fn ground(sim: &mut Sim) -> Result<(), String> {
    let t0 = Instant::now();
    while sim.world.is_some() {
        // (no time passes in it: it reads round the car, and puts one that waits)
        sim.advance(0.0, &RawInput::default());
        if sim.world_place.is_none() && !sim.world_hold {
            break;
        }
        if t0.elapsed() > Duration::from_secs(GROUND_S) {
            return Err("the ground there could not be read".into());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

/// Ticks (a millisecond each) for the brakes to let go before the car is set moving: estimated,
/// and short, for the car may roll in them.
const RELEASE_TICKS: u32 = 300;

/// Puts the car where a row has it, in that row's `gear`, moving as it was. The gear it is
/// in then. (The engine turns with its wheels: a clutch that slipped in that row is closed.)
pub fn put(sim: &mut Sim, at: &Pose, gear: i32, raw: &RawInput) -> Result<i32, String> {
    if sim.scene != at.scene {
        let e = |e: String| format!("driven in {}, which cannot be opened here: {e}", at.scene.label());
        sim.set_scene(at.scene).map_err(e)?;
    }
    sim.set_car(0, at.car);
    let elsewhere = |w: &std::sync::Arc<crate::world_store::World>| w.area != at.area;
    if !at.area.is_empty() && sim.world.as_ref().is_some_and(elsewhere) {
        sim.set_world_area(&at.area)?;
    }
    let fwd = at.rot * Vector3::x();
    let yaw = (-fwd.z).atan2(fwd.x);
    sim.teleport_level(0, [at.cg.x, at.cg.z], yaw, at.cg.y);
    ground(sim)?;
    // Standing on the brakes until the gear is in and the hands have the recorded inputs (what a
    // key or a stick turns the wheel to goes by the speed too: that comes as the drive goes on).
    let stand = RawInput { throttle: 0.0, brake: 1.0, handbrake: 1.0, clutch: 0.0, ..*raw };
    let mut now = sim.cars[0].car.telemetry().gear;
    for tick in 0..(READY_S / crate::sim::DT) as u32 {
        // (one change at a time, each given a second)
        if tick % 1000 == 0 && now != gear {
            sim.cars[0].queue_shift(gear > now);
        }
        sim.tick(&stand);
        now = sim.cars[0].car.telemetry().gear;
        if now == gear && tick >= 1000 {
            break;
        }
    }
    // Off the pedals, so that no brake is still letting go when it moves.
    let free = RawInput { brake: 0.0, handbrake: 0.0, ..stand };
    (0..RELEASE_TICKS).for_each(|_| sim.tick(&free));
    let car = &mut sim.cars[0].car;
    let pose = car.chassis_pose();
    let cg = pose.rotation.inverse() * (car.cg_position().coords - pose.translation.vector);
    car.set_pose(at.cg - at.rot * cg, at.rot);
    car.set_transfer_place(at.lever);
    // (a car at rest keeps its engine at idle and its clutch open)
    if at.v.norm() > 0.5 {
        car.set_motion(at.v, at.w);
    }
    Ok(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_minute_is_kept() {
        let mut k = Kept::default();
        assert_eq!(k.text("t"), None);
        for i in 0..200 {
            k.push(i as f64, &format!("{i}"));
        }
        assert_eq!(k.seconds(), KEPT_S);
        let text = k.text("t").unwrap();
        assert!(text.starts_with("t\n139\n") && text.ends_with("\n199\n"), "{text}");
    }

    #[test]
    fn a_row_says_where_the_car_is() {
        let mut sim = Sim::new();
        sim.set_car(0, CarKind::Camoscio);
        sim.teleport(0, [12.0, -7.0], 0.8);
        let raw = RawInput { throttle: 0.6, direct_pedals: true, ..Default::default() };
        for _ in 0..2500 {
            sim.tick(&raw);
        }
        let header = crate::recorder::csv_header();
        let row = crate::recorder::recorded(&sim, &raw, [16.7, 1.0, 17.0]);
        assert_eq!(header.split(',').count(), row.split(',').count());
        let at = Columns::of(&header).unwrap().pose(&row).unwrap();
        let car = &sim.cars[0].car;
        assert_eq!((at.car, at.area.as_str()), (CarKind::Camoscio, ""));
        assert!((at.cg - car.cg_position().coords).norm() < 0.002);
        assert!(at.rot.angle_to(&car.chassis_pose().rotation) < 1e-4);
        assert!((at.rot * at.v - car.velocity()).norm() < 0.01 && at.v.x > 3.0, "{at:?}");
        // Driven on from there, or put where it stands.
        let row = |sim: &Sim| {
            let row = crate::recorder::recorded(sim, &raw, [16.7, 1.0, 17.0]);
            Columns::of(&header).unwrap().pose(&row).unwrap()
        };
        sim.tick(&raw);
        assert!(!row(&sim).is_put(&at));
        sim.reset_in_place(0);
        assert!(row(&sim).is_put(&at));
        // A recording of before these columns.
        assert!(Columns::of(header.split(",qw").next().unwrap()).is_none());
    }
}

//! The simulation: car physics + input shaping + contacts + cones, advanced in fixed 1 ms
//! ticks. Plain Rust (no Bevy), shared by the windowed app and the self-test.

use crate::cones::Cone;
use crate::contact::{static_contacts, CarKin, ContactForce};
use crate::layout::Layout;
use crate::shaping::{InputShaper, RawInput};
use m7_physics::nalgebra::{Point3, Vector3};
use m7_physics::{Car, CarParams, Composite, Controls, Terrain};
use std::sync::Arc;

/// Fixed physics tick [s].
pub const DT: f64 = 0.001;
/// Most physics time simulated per rendered frame; beyond this the sim slows down instead
/// of spiralling.
pub const MAX_CATCH_UP: f64 = 0.05;

#[derive(Clone, Copy, Debug, Default)]
pub struct ContactStats {
    /// Contacts active in the last tick.
    pub active: usize,
    /// Largest total static contact force seen since the last `clear` [N].
    pub peak_force: f64,
    /// Deepest static penetration since the last `clear` [m].
    pub peak_depth: f64,
}

pub struct Sim {
    pub car: Car,
    pub layout: Layout,
    /// Road surface built from `layout.ground` (also handed to the car).
    pub terrain: Arc<Composite>,
    pub cones: Vec<Cone>,
    pub shaper: InputShaper,
    /// Controls sent to the physics in the last tick.
    pub controls: Controls,
    pending_up: u32,
    pending_down: u32,
    pub stats: ContactStats,
    /// Ticks simulated since start.
    pub ticks: u64,
    /// Number of times the car state went non-finite and was reset (should stay 0).
    pub nan_resets: u32,
    contacts: Vec<ContactForce>,
    cone_forces: Vec<(Vector3<f64>, Point3<f64>)>,
    /// Physics-time accumulator for the windowed app.
    accumulator: f64,
    /// Optional 100 Hz drive log (control channel); off unless enabled.
    pub log: Option<Box<crate::drivelog::DriveLog>>,
    /// Steering-wheel torque from the tie rods [Nm], low-passed at `FFB_CUTOFF_HZ` (force
    /// feedback source; positive pushes the steering towards the right).
    pub steer_torque: f64,
    /// Steering rate [lock fractions / s], low-passed the same way (FFB damping).
    pub steer_rate: f64,
    /// Count of teleports / resets (FFB fades out across them).
    pub resets: u32,
}

/// Low-pass cutoff for the force-feedback signals [Hz].
pub const FFB_CUTOFF_HZ: f64 = 35.0;

impl Sim {
    pub fn new() -> Sim {
        let layout = Layout::parking_lot();
        let terrain = Arc::new(layout.terrain());
        let cones = layout.cones.iter().map(|&c| Cone::new(c, terrain.height(c[0], c[1]))).collect();
        let mut car = Car::new(CarParams::roadster());
        car.set_terrain(terrain.clone());
        let mut sim = Sim {
            car,
            layout,
            terrain,
            cones,
            shaper: InputShaper::default(),
            controls: Controls::default(),
            pending_up: 0,
            pending_down: 0,
            stats: ContactStats::default(),
            ticks: 0,
            nan_resets: 0,
            contacts: Vec::new(),
            cone_forces: Vec::new(),
            accumulator: 0.0,
            log: None,
            steer_torque: 0.0,
            steer_rate: 0.0,
            resets: 0,
        };
        sim.reset_to_start();
        sim
    }

    pub fn queue_shift(&mut self, up: bool) {
        if up {
            self.pending_up += 1;
        } else {
            self.pending_down += 1;
        }
    }

    pub fn reset_to_start(&mut self) {
        let (p, yaw) = self.layout.spawn;
        self.teleport(p, yaw);
    }

    /// Put the car back on its wheels where it is, same heading, stopped.
    pub fn reset_in_place(&mut self) {
        let pose = self.car.chassis_pose();
        let fwd = pose.rotation * Vector3::x();
        let yaw = (-fwd.z).atan2(fwd.x);
        let p = [pose.translation.x, pose.translation.z];
        self.teleport(p, yaw);
    }

    pub fn teleport(&mut self, p: [f64; 2], yaw: f64) {
        self.car.reset(Vector3::new(p[0], 0.0, p[1]), yaw);
        self.shaper.reset();
        self.pending_up = 0;
        self.pending_down = 0;
        self.controls = Controls::default();
        self.steer_torque = 0.0;
        self.steer_rate = 0.0;
        self.resets = self.resets.wrapping_add(1);
    }

    /// Replace the car parameters (setup change). The one place that depends on how the
    /// physics crate swaps parameters. Returns whether the car kept its motion. On error the
    /// car is unchanged.
    pub fn apply_params(&mut self, p: CarParams) -> Result<bool, String> {
        // In-place swap in the physics: the motion state carries over (geometry changes
        // rebuild the model, a brief hitch). On error the car is unchanged.
        self.car.apply_params(p)?;
        Ok(true)
    }

    /// Put all cones back where they started.
    pub fn reset_cones(&mut self) {
        self.cones = self.layout.cones.iter().map(|&c| Cone::new(c, self.terrain.height(c[0], c[1]))).collect();
    }

    pub fn car_is_finite(&self) -> bool {
        self.car.state().iter().all(|v| v.is_finite())
    }

    /// Advance one fixed tick.
    pub fn tick(&mut self, raw: &RawInput) {
        let t = self.car.telemetry();
        let rear_slip = t.wheels[2].kappa.max(t.wheels[3].kappa);
        let rear_alpha = 0.5 * (t.wheels[2].alpha + t.wheels[3].alpha);
        self.shaper.front_alpha = 0.5 * (t.wheels[0].alpha + t.wheels[1].alpha);
        self.shaper.full_lock_deg = 24.7 * self.car.params().steering.rack_travel / 0.050;
        let mut c = self.shaper.update(raw, t.speed, rear_slip, rear_alpha, DT);
        // Edge-triggered shifts: true for exactly one physics call each.
        if self.pending_up > 0 {
            c.shift_up = true;
            self.pending_up -= 1;
        } else if self.pending_down > 0 {
            c.shift_down = true;
            self.pending_down -= 1;
        }

        let kin = CarKin::of(&self.car);

        // Static world contacts.
        static_contacts(&kin, &self.layout, &mut self.contacts);
        let mut total = Vector3::zeros();
        for cf in &self.contacts {
            self.car.add_external_force(cf.force, cf.point);
            total += cf.force;
            self.stats.peak_depth = self.stats.peak_depth.max(cf.depth);
        }
        self.stats.active = self.contacts.len();
        self.stats.peak_force = self.stats.peak_force.max(total.norm());

        // Cones (they also push back on the car).
        self.cone_forces.clear();
        for cone in &mut self.cones {
            cone.step(DT, &kin, self.terrain.as_ref(), &mut self.cone_forces);
        }
        for (f, p) in &self.cone_forces {
            self.car.add_external_force(*f, *p);
        }

        self.car.step(DT, &c);
        let k = 1.0 - (-2.0 * std::f64::consts::PI * FFB_CUTOFF_HZ * DT).exp();
        let rate = (c.steer - self.controls.steer) / DT;
        self.steer_rate += (rate - self.steer_rate) * k;
        self.steer_torque += (self.car.telemetry().rack_torque - self.steer_torque) * k;
        self.controls = c;
        self.ticks += 1;
        if self.log.is_some() && self.ticks % 10 == 0 {
            let sample = self.sample(raw);
            if let Some(log) = self.log.as_mut() {
                log.push(sample);
            }
        }

        if !self.car_is_finite() {
            // Should never happen; keep the app alive and count it (the self-test fails on it).
            self.nan_resets += 1;
            self.reset_to_start();
        }
        for (i, cone) in self.cones.iter_mut().enumerate() {
            if !cone.is_finite() {
                let c = self.layout.cones[i];
                *cone = Cone::new(c, self.terrain.height(c[0], c[1]));
            }
        }
    }

    /// One drive-log sample of the current state (channel order: `drivelog::CHANNELS`).
    pub fn sample(&self, raw: &RawInput) -> crate::drivelog::Sample {
        let t = self.car.telemetry();
        let c = &self.controls;
        let pose = self.car.chassis_pose();
        let v = pose.rotation.inverse() * self.car.velocity();
        let speed = (v.x * v.x + v.z * v.z).sqrt();
        let beta = if speed > 1.0 {
            let b = v.z.atan2(v.x.abs()).to_degrees();
            if v.x < 0.0 { (180.0 - b.abs()) * b.signum() } else { b }
        } else {
            0.0
        };
        let w = &t.wheels;
        let d = f64::to_degrees;
        let vals: [f64; crate::drivelog::NCH] = [
            self.ticks as f64 * DT,
            t.speed * 3.6,
            t.gear as f64,
            t.rpm,
            c.throttle,
            c.brake,
            c.steer,
            c.handbrake,
            raw.throttle,
            raw.steer,
            t.lat_g,
            t.long_g,
            d(t.yaw_rate),
            beta,
            w[0].fz, w[1].fz, w[2].fz, w[3].fz,
            w[0].kappa, w[1].kappa, w[2].kappa, w[3].kappa,
            d(w[0].alpha), d(w[1].alpha), d(w[2].alpha), d(w[3].alpha),
            w[0].sliding, w[1].sliding, w[2].sliding, w[3].sliding,
            d(w[0].camber), d(w[1].camber), d(w[2].camber), d(w[3].camber),
            t.frame_twist_deg,
            t.lsd_torque,
            pose.translation.x,
            pose.translation.z,
        ];
        vals.map(|x| x as f32)
    }

    /// Advance by real elapsed time `dt` using the accumulator. Returns ticks run.
    pub fn advance(&mut self, dt: f64, raw: &RawInput) -> u32 {
        self.accumulator += dt.min(MAX_CATCH_UP);
        let mut n = 0;
        while self.accumulator >= DT {
            self.tick(raw);
            self.accumulator -= DT;
            n += 1;
        }
        n
    }
}


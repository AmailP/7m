//! Driveline: sequential gearbox with shift timing, clutch (auto or pedal), clutch-type
//! LSD, brakes, and the rotational dynamics of engine + 4 wheels.
//!
//! Clutch, LSD and brakes are saturated constraint torques: each computes the torque that
//! would bring its relative speed to zero over `constraint_tau` from the linear rotational
//! equations, clamped to its current capacity. The coupled set is solved by projected
//! Gauss–Seidel with a fixed number of sweeps (deterministic, continuous in the state).

use crate::engine::RPM_TO_RADS;

#[derive(Clone, Debug)]
pub struct DrivelineParams {
    /// Forward ratios 1..5.
    pub ratios: [f64; 5],
    pub reverse: f64,
    pub final_drive: f64,
    /// Mesh efficiency (gearbox × final drive) in indirect gears and in direct 4th.
    pub efficiency_indirect: f64,
    pub efficiency_direct: f64,
    /// Spin (churning/bearing) loss at the differential carrier [Nm per rad/s].
    pub spin_loss: f64,
    /// Clutch torque capacity [Nm].
    pub clutch_capacity: f64,
    /// Automatic clutch (pedal still overrides).
    pub auto_clutch: bool,
    /// Auto-clutch launch: capacity rises as ((rpm − bite)/(full − bite))².
    pub launch_bite_rpm: f64,
    pub launch_full_rpm: f64,
    /// Auto-clutch drive engagement on gearbox input speed (anti-stall below `lo`). It only
    /// applies once the clutch has synchronised (see [`Gearbox::clutch_locked`]).
    pub drive_lo_rpm: f64,
    pub drive_hi_rpm: f64,
    /// Engine-over-input slip below which the auto clutch counts as synchronised [rpm].
    pub sync_rpm: f64,
    /// Before synchronisation the drive engagement is taken up as (1 − slip/this)²: the
    /// clutch closes as the slip falls instead of being dumped at high slip [rpm].
    pub takeup_slip_rpm: f64,
    /// LSD preload [Nm] and ramp (locking torque per unit input torque).
    pub lsd_preload: f64,
    pub lsd_ramp: f64,
    /// Locking per unit input torque on the overrun (engine braking) side of the ramps.
    pub lsd_ramp_coast: f64,
    /// Viscous coupling across the differential (viscous LSD): transfer torque per unit
    /// wheel speed difference [Nm per rad/s], saturating at `lsd_viscous_max` [Nm]
    /// (T = max · tanh(c Δω / max)). 0 = none.
    pub lsd_viscous: f64,
    pub lsd_viscous_max: f64,
    /// Time constant used by saturated constraint torques [s].
    pub constraint_tau: f64,
    /// Upshift: torque cut / neutral time; downshift neutral (blip) time; re-engagement ramp.
    pub upshift_cut: f64,
    pub downshift_neutral: f64,
    pub engage_time: f64,
    pub auto_blip: bool,
    /// Upshift with the automatic clutch, as a driver lifting through an H-pattern change
    /// (or a robotised manual): fuel stays cut after the gear is selected until the clutch
    /// has pulled the engine down to the new gear's input speed (within `sync_rpm`), for at
    /// most this long [s]. 0 = flat shift (fuel back as soon as the gear is in).
    pub upshift_sync_cut: f64,
    /// Wheel spin inertias (wheel, tyre, hub, disc; rear includes half-shaft) [kg m²].
    pub wheel_inertia_front: f64,
    pub wheel_inertia_rear: f64,
}

impl DrivelineParams {
    pub fn roadster() -> DrivelineParams {
        DrivelineParams {
            ratios: [3.136, 1.888, 1.330, 1.000, 0.814],
            reverse: 3.2,
            final_drive: 3.92,
            efficiency_indirect: 0.92,
            efficiency_direct: 0.95,
            spin_loss: 0.04,
            clutch_capacity: 300.0,
            auto_clutch: true,
            launch_bite_rpm: 1300.0,
            launch_full_rpm: 3200.0,
            drive_lo_rpm: 1000.0,
            drive_hi_rpm: 1500.0,
            sync_rpm: 100.0,
            takeup_slip_rpm: 1500.0,
            lsd_preload: 25.0,
            lsd_ramp: 0.10,
            lsd_ramp_coast: 0.10,
            lsd_viscous: 0.0,
            lsd_viscous_max: 300.0,
            constraint_tau: 0.004,
            upshift_cut: 0.15,
            downshift_neutral: 0.08,
            engage_time: 0.20,
            auto_blip: true,
            upshift_sync_cut: 0.5,
            wheel_inertia_front: 0.55,
            wheel_inertia_rear: 0.75,
        }
    }

    /// Overall ratio (engine / carrier speed) for a gear (-1 reverse, 0 neutral).
    pub fn overall_ratio(&self, gear: i32) -> Option<f64> {
        match gear {
            -1 => Some(-self.reverse * self.final_drive),
            1..=5 => Some(self.ratios[(gear - 1) as usize] * self.final_drive),
            _ => None,
        }
    }

    pub fn gearbox_ratio(&self, gear: i32) -> f64 {
        match gear {
            -1 => -self.reverse,
            1..=5 => self.ratios[(gear - 1) as usize],
            _ => 0.0,
        }
    }

    pub fn efficiency(&self, gear: i32) -> f64 {
        if gear == 4 {
            self.efficiency_direct
        } else {
            self.efficiency_indirect
        }
    }
}

#[derive(Clone, Debug)]
pub struct BrakeParams {
    /// Maximum brake torque per front / rear wheel at full pedal [Nm].
    pub front_max: f64,
    pub rear_max: f64,
    /// Handbrake torque per rear wheel at full lever [Nm].
    pub handbrake_max: f64,
}

impl BrakeParams {
    pub fn roadster() -> BrakeParams {
        // Front share of total brake torque: 2·front/(2·front + 2·rear) = 0.62.
        BrakeParams { front_max: 1100.0, rear_max: 674.0, handbrake_max: 900.0 }
    }

    pub fn front_bias(&self) -> f64 {
        self.front_max / (self.front_max + self.rear_max)
    }
}

/// Shift phases of the sequential gearbox.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShiftPhase {
    Engaged,
    /// Gearbox in neutral while changing; `up` selects torque cut vs blip.
    Neutral { left: f64, up: bool },
    /// Clutch ramping back in over `total`.
    Engaging { t: f64, total: f64 },
}

/// Sequential gearbox state (updated once per step, outside the RK4 stages).
#[derive(Clone, Copy, Debug)]
pub struct Gearbox {
    pub gear: i32,
    pub target: i32,
    pub phase: ShiftPhase,
    /// Auto clutch closed and holding (latched at synchronisation, released when the
    /// gearbox input drops below the drive band, neutral is selected or the pedal is used).
    /// While open, only the launch (engine-speed) capacity acts, so the clutch takes up
    /// drive progressively instead of being dumped at high slip.
    pub clutch_locked: bool,
    /// Time left of the post-upshift fuel cut that lasts until the clutch synchronises [s].
    pub sync_cut: f64,
}

impl Gearbox {
    pub fn new(gear: i32) -> Gearbox {
        Gearbox { gear, target: gear, phase: ShiftPhase::Engaged, clutch_locked: false, sync_cut: 0.0 }
    }

    pub fn shift(&mut self, p: &DrivelineParams, up: bool) {
        let base = self.target;
        let next = if up { (base + 1).min(5) } else { (base - 1).max(-1) };
        if next == base {
            return;
        }
        self.target = next;
        self.sync_cut = if up && next > 1 { p.upshift_sync_cut } else { 0.0 };
        let left = if up { p.upshift_cut } else { p.downshift_neutral };
        self.phase = ShiftPhase::Neutral { left, up };
        self.gear = 0;
    }

    /// Straight to neutral from any gear, or from the middle of a change (no cut, no blip).
    pub fn neutral(&mut self) {
        self.gear = 0;
        self.target = 0;
        self.phase = ShiftPhase::Engaged;
        self.clutch_locked = false;
        self.sync_cut = 0.0;
    }

    pub fn update(&mut self, p: &DrivelineParams, dt: f64) {
        if !matches!(self.phase, ShiftPhase::Neutral { .. }) {
            self.sync_cut = (self.sync_cut - dt).max(0.0);
        }
        match self.phase {
            ShiftPhase::Engaged => {}
            ShiftPhase::Neutral { left, up } => {
                let left = left - dt;
                if left <= 0.0 {
                    self.gear = self.target;
                    self.phase = if self.gear == 0 {
                        ShiftPhase::Engaged
                    } else {
                        ShiftPhase::Engaging { t: 0.0, total: p.engage_time }
                    };
                } else {
                    self.phase = ShiftPhase::Neutral { left, up };
                }
            }
            ShiftPhase::Engaging { t, total } => {
                let t = t + dt;
                self.phase = if t >= total { ShiftPhase::Engaged } else { ShiftPhase::Engaging { t, total } };
            }
        }
    }

    /// Update the auto-clutch latch from engine and gearbox-input speeds [rad/s].
    pub fn update_clutch(&mut self, p: &DrivelineParams, engine_omega: f64, input_omega: f64, pedal: f64) {
        if self.target == 0 || pedal > 0.5 {
            self.clutch_locked = false;
            self.sync_cut = 0.0;
            return;
        }
        if matches!(self.phase, ShiftPhase::Neutral { .. }) {
            return; // keep the state through a gear change
        }
        let rpm_e = engine_omega / RPM_TO_RADS;
        let rpm_in = input_omega.abs() / RPM_TO_RADS;
        if rpm_e - rpm_in < p.sync_rpm {
            self.sync_cut = 0.0;
        }
        if rpm_in < p.drive_lo_rpm {
            self.clutch_locked = false;
        } else if rpm_e - rpm_in < p.sync_rpm {
            self.clutch_locked = true;
        }
    }

    /// Clutch engagement factor imposed by the shift sequence.
    pub fn clutch_factor(&self) -> f64 {
        match self.phase {
            ShiftPhase::Engaged => 1.0,
            ShiftPhase::Neutral { .. } => 0.0,
            ShiftPhase::Engaging { t, total } => (t / total).clamp(0.0, 1.0),
        }
    }

    /// Fuel factor (0 during an upshift torque cut and until the clutch synchronises).
    pub fn fuel(&self) -> f64 {
        match self.phase {
            ShiftPhase::Neutral { up: true, .. } => 0.0,
            _ if self.sync_cut > 0.0 => 0.0,
            _ => 1.0,
        }
    }

    /// During a downshift neutral phase: the gear being selected (for the auto-blip).
    pub fn blip_gear(&self) -> Option<i32> {
        match self.phase {
            ShiftPhase::Neutral { up: false, .. } if self.target != 0 => Some(self.target),
            _ => None,
        }
    }
}

/// Auto-clutch capacity fraction from engine speed, gearbox input speed and throttle.
pub fn auto_clutch_fraction(p: &DrivelineParams, engine_omega: f64, input_omega: f64, locked: bool) -> f64 {
    let launch = launch_fraction(p, engine_omega);
    let rpm_e = engine_omega / RPM_TO_RADS;
    let rpm_in = input_omega.abs() / RPM_TO_RADS;
    let drive = ((rpm_in - p.drive_lo_rpm) / (p.drive_hi_rpm - p.drive_lo_rpm)).clamp(0.0, 1.0);
    let drive = drive * drive * (3.0 - 2.0 * drive);
    // Anti-stall: never hold the clutch closed with the engine lugged below idle bite.
    let antistall = ((rpm_e - 0.9 * p.drive_lo_rpm) / (0.2 * p.drive_lo_rpm)).clamp(0.0, 1.0);
    let takeup = if locked {
        1.0
    } else {
        let g = (1.0 - (rpm_e - rpm_in) / p.takeup_slip_rpm).clamp(0.0, 1.0);
        g * g
    };
    launch.max(drive * antistall * takeup)
}

/// Launch (engine-speed) part of the auto-clutch capacity: ((rpm − bite)/(full − bite))².
fn launch_fraction(p: &DrivelineParams, engine_omega: f64) -> f64 {
    let l = ((engine_omega / RPM_TO_RADS - p.launch_bite_rpm) / (p.launch_full_rpm - p.launch_bite_rpm)).clamp(0.0, 1.0);
    l * l
}

/// Inputs to the rotational solve. Body order: engine, FL, FR, RL, RR.
#[derive(Clone, Copy, Debug, Default)]
pub struct RotInput {
    pub omega: [f64; 5],
    pub inertia: [f64; 5],
    /// External torques (engine net torque; tyre spin torques on wheels).
    pub torque: [f64; 5],
    /// Overall ratio engine/carrier if a gear is engaged.
    pub ratio: Option<f64>,
    pub clutch_capacity: f64,
    pub lsd_preload: f64,
    pub lsd_ramp: f64,
    pub lsd_ramp_coast: f64,
    pub lsd_viscous: f64,
    pub lsd_viscous_max: f64,
    pub brake_capacity: [f64; 4],
    pub tau: f64,
    /// Mesh efficiency in the engaged gear and carrier spin-loss coefficient.
    pub efficiency: f64,
    pub spin_loss: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RotOutput {
    pub domega: [f64; 5],
    /// Clutch torque on the engine (negative when driving).
    pub clutch: f64,
    /// LSD transfer torque (on RL; opposite on RR).
    pub lsd: f64,
    /// Brake torques on the wheels.
    pub brake: [f64; 4],
    /// Torque delivered by the half-shafts to RL, RR (incl. losses).
    pub halfshaft: [f64; 2],
    /// Clutch slip speed engine − gearbox input [rad/s].
    pub clutch_slip: f64,
}

const SWEEPS: usize = 16;

/// Solve the coupled saturated constraint torques by projected Gauss–Seidel.
pub fn solve_rotation(inp: &RotInput) -> RotOutput {
    #[derive(Clone, Copy)]
    struct Con {
        j: [f64; 5],
        lo: f64,
        hi: f64,
        target: f64,
        meff: f64,
        lambda: f64,
    }
    let inv: [f64; 5] = std::array::from_fn(|i| 1.0 / inp.inertia[i]);
    let mut cons = [Con { j: [0.0; 5], lo: 0.0, hi: 0.0, target: 0.0, meff: 1.0, lambda: 0.0 }; 7];
    let mut n = 0;
    let mut clutch_idx = None;
    let mut push = |j: [f64; 5], cap: f64, omega: &[f64; 5]| -> usize {
        let rel: f64 = (0..5).map(|k| j[k] * omega[k]).sum();
        let m: f64 = (0..5).map(|k| j[k] * j[k] * inv[k]).sum();
        cons[n] = Con { j, lo: -cap, hi: cap, target: -rel / inp.tau, meff: 1.0 / m, lambda: 0.0 };
        n += 1;
        n - 1
    };
    let mut clutch_slip = 0.0;
    if let Some(g) = inp.ratio {
        let j = [1.0, 0.0, 0.0, -0.5 * g, -0.5 * g];
        clutch_slip = (0..5).map(|k| j[k] * inp.omega[k]).sum();
        if inp.clutch_capacity > 0.0 {
            clutch_idx = Some(push(j, inp.clutch_capacity, &inp.omega));
        }
    }
    let lsd_idx = Some(push([0.0, 0.0, 0.0, 1.0, -1.0], inp.lsd_preload, &inp.omega));
    let mut brake_idx = [usize::MAX; 4];
    for w in 0..4 {
        if inp.brake_capacity[w] > 0.0 {
            let mut j = [0.0; 5];
            j[w + 1] = 1.0;
            brake_idx[w] = push(j, inp.brake_capacity[w], &inp.omega);
        }
    }
    let ratio = inp.ratio.unwrap_or(0.0);
    let mut ext = inp.torque;
    // Carrier spin loss (opposes carrier rotation), split over the rear wheels.
    let carrier = 0.5 * (inp.omega[3] + inp.omega[4]);
    let spin = inp.spin_loss * carrier;
    ext[3] -= 0.5 * spin;
    ext[4] -= 0.5 * spin;
    // Viscous coupling between the two output sides (from the faster to the slower wheel).
    if inp.lsd_viscous > 0.0 && inp.lsd_viscous_max > 0.0 {
        let tv = inp.lsd_viscous_max * (inp.lsd_viscous * (inp.omega[3] - inp.omega[4]) / inp.lsd_viscous_max).tanh();
        ext[3] -= tv;
        ext[4] += tv;
    }
    for pass in 0..2 {
        let mut acc: [f64; 5] = std::array::from_fn(|k| ext[k] * inv[k]);
        for c in cons.iter().take(n) {
            for k in 0..5 {
                acc[k] += c.j[k] * c.lambda * inv[k];
            }
        }
        for _ in 0..SWEEPS {
            for i in 0..n {
                if Some(i) == lsd_idx {
                    let tc = clutch_idx.map(|c| cons[c].lambda).unwrap_or(0.0);
                    // Clutch torque on the gearbox is −tc: positive when the engine drives.
                    let ramp = if tc <= 0.0 { inp.lsd_ramp } else { inp.lsd_ramp_coast };
                    let cap = inp.lsd_preload + ramp * (ratio * tc).abs();
                    cons[i].lo = -cap;
                    cons[i].hi = cap;
                }
                let c = cons[i];
                let jacc: f64 = (0..5).map(|k| c.j[k] * acc[k]).sum();
                let new = (c.lambda + (c.target - jacc) * c.meff).clamp(c.lo, c.hi);
                let d = new - c.lambda;
                cons[i].lambda = new;
                for k in 0..5 {
                    acc[k] += c.j[k] * d * inv[k];
                }
            }
        }
        if pass == 0 {
            // Load-dependent mesh loss: a fraction of the transmitted torque, opposing
            // carrier rotation, applied as an external torque for the second pass.
            if let Some(c) = clutch_idx {
                let mesh = (1.0 - inp.efficiency) * (ratio * cons[c].lambda).abs();
                let loss = mesh * (carrier / 1.0).tanh();
                ext[3] -= 0.5 * loss;
                ext[4] -= 0.5 * loss;
            } else {
                break;
            }
        }
    }
    let mut out = RotOutput { clutch_slip, ..Default::default() };
    let mut acc: [f64; 5] = std::array::from_fn(|k| ext[k] * inv[k]);
    for c in cons.iter().take(n) {
        for k in 0..5 {
            acc[k] += c.j[k] * c.lambda * inv[k];
        }
    }
    out.domega = acc;
    if let Some(c) = clutch_idx {
        out.clutch = cons[c].lambda;
    }
    if let Some(l) = lsd_idx {
        out.lsd = cons[l].lambda;
    }
    for w in 0..4 {
        if brake_idx[w] != usize::MAX {
            out.brake[w] = cons[brake_idx[w]].lambda;
        }
    }
    // Half-shaft torque = everything acting on the rear wheel except tyre and brake.
    for (s, k) in [(0usize, 3usize), (1, 4)] {
        out.halfshaft[s] = ext[k] - inp.torque[k] - 0.5 * ratio * out.clutch + if k == 3 { out.lsd } else { -out.lsd };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> RotInput {
        RotInput {
            omega: [100.0, 10.0, 10.0, 10.0, 10.0],
            inertia: [0.12, 0.55, 0.55, 0.75, 0.75],
            torque: [0.0; 5],
            ratio: None,
            clutch_capacity: 0.0,
            lsd_preload: 40.0,
            lsd_ramp: 0.35,
            lsd_ramp_coast: 0.35,
            lsd_viscous: 0.0,
            lsd_viscous_max: 0.0,
            brake_capacity: [0.0; 4],
            tau: 0.004,
            efficiency: 1.0,
            spin_loss: 0.0,
        }
    }

    #[test]
    fn brake_saturates_and_holds_at_zero_speed() {
        let mut i = base();
        i.brake_capacity = [500.0; 4];
        let o = solve_rotation(&i);
        // Spinning: full capacity opposing rotation.
        assert!((o.brake[0] + 500.0).abs() < 1e-9);
        // Stopped with an external torque below capacity: held exactly.
        i.omega = [100.0, 0.0, 0.0, 0.0, 0.0];
        i.torque = [0.0, 200.0, -300.0, 100.0, 100.0];
        let o = solve_rotation(&i);
        for w in 0..4 {
            assert!(o.domega[w + 1].abs() < 1e-9, "wheel {w} accel {}", o.domega[w + 1]);
        }
    }

    #[test]
    fn locked_clutch_and_open_diff_share_torque() {
        let mut i = base();
        let g = 3.136 * 3.92;
        i.ratio = Some(g);
        i.omega = [g * 10.0, 10.0, 10.0, 10.0, 10.0];
        i.clutch_capacity = 300.0;
        i.torque[0] = 150.0;
        let o = solve_rotation(&i);
        // Rigid: engine accel equals g × carrier accel.
        let carrier = 0.5 * (o.domega[3] + o.domega[4]);
        assert!((o.domega[0] - g * carrier).abs() < 1e-6 * o.domega[0].abs());
        // Effective inertia check: power balance T ω̇-consistent.
        let ieff = 0.12 * g * g + 2.0 * 0.75;
        assert!((carrier - 150.0 * g / ieff).abs() / carrier < 1e-6);
        assert!((o.halfshaft[0] - o.halfshaft[1]).abs() < 1e-6);
    }

    #[test]
    fn neutral_from_any_gear_and_mid_change() {
        let p = DrivelineParams::roadster();
        for start in [-1, 1, 3, 5] {
            let mut g = Gearbox::new(start);
            g.clutch_locked = true;
            g.neutral();
            g.update(&p, 0.001);
            assert_eq!((g.gear, g.target, g.phase), (0, 0, ShiftPhase::Engaged));
            assert!(!g.clutch_locked);
            // The next shift up from neutral is first gear.
            g.shift(&p, true);
            assert_eq!(g.target, 1);
        }
        let mut g = Gearbox::new(2);
        g.shift(&p, true);
        g.neutral();
        for _ in 0..500 {
            g.update(&p, 0.001);
        }
        assert_eq!((g.gear, g.target, g.phase), (0, 0, ShiftPhase::Engaged));
    }

    #[test]
    fn upshift_keeps_fuel_cut_until_the_clutch_synchronises() {
        let p = DrivelineParams::roadster();
        let w = |rpm: f64| rpm * RPM_TO_RADS;
        let mut g = Gearbox::new(1);
        g.clutch_locked = true;
        g.shift(&p, true);
        assert_eq!(g.fuel(), 0.0);
        // Through the neutral phase into engagement: still cut while the engine is above
        // the new gear's input speed.
        let mut t = 0.0;
        while t < p.upshift_cut + 0.01 {
            g.update(&p, 0.001);
            g.update_clutch(&p, w(7000.0), w(4200.0), 0.0);
            t += 0.001;
        }
        assert_eq!(g.gear, 2);
        assert_eq!(g.fuel(), 0.0);
        // Synchronised: fuel back.
        g.update(&p, 0.001);
        g.update_clutch(&p, w(4250.0), w(4200.0), 0.0);
        assert_eq!(g.fuel(), 1.0);
        // Never longer than the limit, even if it never synchronises.
        let mut g = Gearbox::new(1);
        g.shift(&p, true);
        for _ in 0..((p.upshift_cut + p.upshift_sync_cut) / 0.001) as usize + 2 {
            g.update(&p, 0.001);
            g.update_clutch(&p, w(7000.0), w(4200.0), 0.0);
        }
        assert_eq!(g.fuel(), 1.0);
    }

    #[test]
    fn auto_clutch_takes_up_drive_without_dumping() {
        let p = DrivelineParams::roadster();
        let w = |rpm: f64| rpm * RPM_TO_RADS;
        // Launch: engine at 2800 rpm, gearbox input at 1100 rpm, not yet synchronised →
        // only the engine-speed (launch) capacity, no step to full drive engagement.
        let launch = auto_clutch_fraction(&p, w(2800.0), w(1100.0), false);
        let expect = ((2800.0 - p.launch_bite_rpm) / (p.launch_full_rpm - p.launch_bite_rpm)).powi(2);
        assert!((launch - expect).abs() < 1e-12, "{launch} vs {expect}");
        // Take-up grows as the slip falls; full once synchronised and latched.
        let a = auto_clutch_fraction(&p, w(2600.0), w(2000.0), false);
        let b = auto_clutch_fraction(&p, w(2200.0), w(2000.0), false);
        assert!(a < b && b < 1.0, "{a} {b}");
        assert_eq!(auto_clutch_fraction(&p, w(2050.0), w(2000.0), true), 1.0);
        // Latch: closes at sync, opens below the drive band.
        let mut g = Gearbox::new(2);
        g.update_clutch(&p, w(3000.0), w(2000.0), 0.0);
        assert!(!g.clutch_locked);
        g.update_clutch(&p, w(2050.0), w(2000.0), 0.0);
        assert!(g.clutch_locked);
        g.update_clutch(&p, w(1200.0), w(1200.0), 0.0);
        assert!(g.clutch_locked);
        g.update_clutch(&p, w(950.0), w(900.0), 0.0);
        assert!(!g.clutch_locked);
    }
}

//! Engine: WOT torque table, closed-throttle friction/pumping, throttle → manifold lag,
//! idle controller and fuel-cut rev limiter.

use std::f64::consts::PI;

pub const RPM_TO_RADS: f64 = PI / 30.0;

#[derive(Clone, Debug)]
pub struct EngineParams {
    /// Stable short id used in setup files and control commands ("2.0", "1.6").
    pub id: &'static str,
    /// Display label.
    pub name: &'static str,
    /// Full-load (WOT) brake torque table: (rpm, Nm), ascending rpm.
    pub wot: Vec<(f64, f64)>,
    /// Friction/pumping torque at closed throttle: a + b ω + c ω² [Nm], ω in rad/s.
    pub friction: [f64; 3],
    /// Crank + flywheel + clutch rotating inertia [kg m²].
    pub inertia: f64,
    pub idle_rpm: f64,
    /// Manifold opening that holds idle against friction, and proportional gain per unit
    /// relative speed error.
    pub idle_base: f64,
    pub idle_gain: f64,
    pub idle_max: f64,
    /// Fuel cut begins at this speed and is complete `limiter_band` rpm above it.
    pub limiter_rpm: f64,
    pub limiter_band: f64,
    /// Throttle → manifold filling time constant [s].
    pub manifold_tau: f64,
    /// Part-throttle airflow: the engine's air demand at the limiter relative to the flow
    /// capacity of the fully open throttle (0 = legacy linear pedal → torque). With a
    /// butterfly (open area 1 − cos θ) the steady manifold pressure ratio is
    /// A / √(A² + (k n)²), n = rpm / limiter rpm, normalised to 1 at full throttle: most of
    /// the torque arrives in the first half of the pedal, more so at low rpm.
    pub throttle_flow_k: f64,
    /// Number of cylinders and the crank angle of each firing over one four-stroke cycle
    /// (0-720 deg), in firing order. Data for sound and feel: the torque model is a mean
    /// value over the cycle (no torque pulsation per firing).
    pub cylinders: u32,
    pub firing_deg: &'static [f64],
}

/// Firing angles of an in-line four with a flat (180 deg) crank: evenly every 180 deg.
pub const FIRING_I4: [f64; 4] = [0.0, 180.0, 360.0, 540.0];

impl EngineParams {
    /// 2.0 l four-cylinder, ≈180 bhp @ 7300 rpm, ≈194 Nm @ 6100 rpm.
    pub fn i4_2000() -> EngineParams {
        EngineParams {
            id: "2.0",
            name: "2.0 l / 180 bhp",
            wot: vec![
                (0.0, 60.0),
                (500.0, 95.0),
                (1000.0, 125.0),
                (1500.0, 140.0),
                (2000.0, 150.0),
                (2500.0, 156.0),
                (3000.0, 160.0),
                (3500.0, 166.0),
                (4000.0, 174.0),
                (4500.0, 181.0),
                (5000.0, 187.0),
                (5500.0, 191.0),
                (6100.0, 194.0),
                (6500.0, 191.0),
                (7000.0, 183.0),
                (7300.0, 176.5),
                (7600.0, 168.0),
                (8000.0, 150.0),
                (9000.0, 100.0),
            ],
            friction: [12.0, 0.025, 2.0e-5],
            inertia: 0.15,
            idle_rpm: 900.0,
            idle_base: 0.11,
            idle_gain: 0.6,
            idle_max: 0.35,
            limiter_rpm: 7600.0,
            limiter_band: 100.0,
            manifold_tau: 0.05,
            throttle_flow_k: 0.5,
            cylinders: 4,
            firing_deg: &FIRING_I4,
        }
    }

    /// 1.6 l four-cylinder with variable cam timing, ≈135 bhp @ 6800 rpm, ≈165 Nm @ 4100 rpm.
    pub fn i4_1600() -> EngineParams {
        EngineParams {
            id: "1.6",
            name: "1.6 l / 135 bhp",
            wot: vec![
                (0.0, 50.0),
                (500.0, 80.0),
                (1000.0, 105.0),
                (1500.0, 120.0),
                (2000.0, 132.0),
                (2500.0, 142.0),
                (3000.0, 152.0),
                (3500.0, 160.0),
                (4100.0, 165.0),
                (4500.0, 164.0),
                (5000.0, 161.0),
                (5500.0, 157.0),
                (6000.0, 152.0),
                (6500.0, 146.0),
                (6800.0, 141.5),
                (7000.0, 136.0),
                (7500.0, 118.0),
                (8000.0, 100.0),
                (9000.0, 70.0),
            ],
            friction: [10.0, 0.022, 1.8e-5],
            inertia: 0.10,
            idle_rpm: 900.0,
            idle_base: 0.11,
            idle_gain: 0.6,
            idle_max: 0.35,
            limiter_rpm: 7100.0,
            limiter_band: 100.0,
            manifold_tau: 0.05,
            throttle_flow_k: 0.5,
            cylinders: 4,
            firing_deg: &FIRING_I4,
        }
    }

    /// WOT brake torque at `rpm` (linear interpolation, clamped at the table ends).
    pub fn wot_torque(&self, rpm: f64) -> f64 {
        let t = &self.wot;
        if rpm <= t[0].0 {
            return t[0].1;
        }
        for w in t.windows(2) {
            if rpm <= w[1].0 {
                let f = (rpm - w[0].0) / (w[1].0 - w[0].0);
                return w[0].1 + f * (w[1].1 - w[0].1);
            }
        }
        t[t.len() - 1].1
    }

    /// Closed-throttle friction and pumping torque magnitude (opposes rotation).
    pub fn friction_torque(&self, omega: f64) -> f64 {
        let w = omega.abs();
        let mag = self.friction[0] + self.friction[1] * w + self.friction[2] * w * w;
        mag * (omega / 2.0).tanh()
    }

    /// Net torque on the crank: `m` is the manifold state (0..1), `fuel` 0..1 (shift cut).
    pub fn torque(&self, omega: f64, m: f64, fuel: f64) -> f64 {
        let rpm = omega.max(0.0) / RPM_TO_RADS;
        let fric = self.friction_torque(omega);
        let cut = ((self.limiter_rpm + self.limiter_band - rpm) / self.limiter_band).clamp(0.0, 1.0);
        let combustion = (self.wot_torque(rpm) + fric.max(0.0)) * m.clamp(0.0, 1.0) * fuel * cut;
        combustion - fric
    }

    /// Steady manifold filling (torque fraction) for a pedal position at engine speed `omega`.
    pub fn pedal_to_manifold(&self, pedal: f64, omega: f64) -> f64 {
        let pedal = pedal.clamp(0.0, 1.0);
        if self.throttle_flow_k <= 0.0 {
            return pedal;
        }
        let n = (omega / RPM_TO_RADS / self.limiter_rpm).clamp(0.05, 1.2);
        let kn = self.throttle_flow_k * n;
        let pr = |a: f64| a / (a * a + kn * kn).sqrt();
        let area = 1.0 - (pedal * PI / 2.0).cos();
        pr(area) / pr(1.0)
    }

    /// Idle-controller manifold demand.
    pub fn idle_demand(&self, omega: f64) -> f64 {
        let w_idle = self.idle_rpm * RPM_TO_RADS;
        (self.idle_base + self.idle_gain * (w_idle - omega) / w_idle).clamp(0.0, self.idle_max)
    }

    /// Manifold derivative for a manifold demand `demand` (0..1).
    pub fn manifold_rate(&self, m: f64, demand: f64) -> f64 {
        (demand.clamp(0.0, 1.0) - m) / self.manifold_tau
    }

    /// WOT brake power [W] at `rpm`.
    pub fn wot_power(&self, rpm: f64) -> f64 {
        self.wot_torque(rpm) * rpm * RPM_TO_RADS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_power_175_to_190_bhp_near_7300() {
        let e = EngineParams::i4_2000();
        let (mut best_rpm, mut best_p) = (0.0, 0.0);
        for i in 0..=9000 {
            let rpm = i as f64;
            // Use the full net torque model at WOT with fuel on, as the car sees it.
            let p = e.torque(rpm * RPM_TO_RADS, 1.0, 1.0) * rpm * RPM_TO_RADS;
            if p > best_p {
                best_p = p;
                best_rpm = rpm;
            }
        }
        let bhp = best_p / 745.7;
        assert!((175.0..=190.0).contains(&bhp), "peak {bhp} bhp");
        assert!((best_rpm - 7300.0).abs() <= 400.0, "peak at {best_rpm} rpm");
        let tmax = (0..=8000).map(|r| e.wot_torque(r as f64)).fold(0.0, f64::max);
        assert!((tmax - 194.0).abs() < 1.0);
    }

    #[test]
    fn limiter_cuts_fuel_and_idle_holds() {
        let e = EngineParams::i4_2000();
        assert!(e.torque(7800.0 * RPM_TO_RADS, 1.0, 1.0) < 0.0);
        // Idle equilibrium: manifold settles at the idle demand and torque balances near 900 rpm.
        let mut w = 700.0 * RPM_TO_RADS;
        let mut m = 0.0;
        let dt = 1e-3;
        for _ in 0..10000 {
            let d = e.idle_demand(w);
            m += e.manifold_rate(m, d) * dt;
            w += e.torque(w, m, 1.0) / e.inertia * dt;
        }
        let rpm = w / RPM_TO_RADS;
        assert!((rpm - 900.0).abs() < 80.0, "idle {rpm}");
    }

    #[test]
    fn small_engine_peak_power_is_about_135_bhp() {
        let e = EngineParams::i4_1600();
        let (mut best, mut at) = (0.0f64, 0.0);
        let mut rpm = 1000.0;
        while rpm <= 7100.0 {
            let bhp = e.wot_torque(rpm) * rpm * RPM_TO_RADS / 745.7;
            if bhp > best { best = bhp; at = rpm; }
            rpm += 50.0;
        }
        assert!((131.0..=139.0).contains(&best), "peak {best} bhp");
        assert!((6500.0..=7000.0).contains(&at), "peak at {at} rpm");
    }
}

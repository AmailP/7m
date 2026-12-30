//! Engine: WOT torque table, closed-throttle friction/pumping, throttle → manifold lag,
//! idle controller and fuel-cut rev limiter.

use crate::turbo::{Flow, Turbo};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub const RPM_TO_RADS: f64 = PI / 30.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineParams {
    /// Stable short id used in setup files and control commands ("2.0", "1.6").
    pub id: String,
    /// Display label.
    pub name: String,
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
    pub firing_deg: Vec<f64>,
    /// A turbocharger. `wot` is then the torque at the pressure its wastegate holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turbo: Option<Turbo>,
}

impl EngineParams {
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

    /// Net torque on the crank: `m` is the manifold state (0..1), `fuel` 0..1 (shift cut). With a turbocharger, at the pressure its
    /// wastegate holds.
    pub fn torque(&self, omega: f64, m: f64, fuel: f64) -> f64 {
        self.charged_torque(omega, m, fuel, 1.0)
    }

    /// As [`Self::torque`], with the pressure before the throttle `gauge` [Pa] above the ambient on an engine with a turbocharger.
    pub fn torque_blown(&self, omega: f64, m: f64, fuel: f64, gauge: f64) -> f64 {
        let charge = self.turbo.as_ref().map_or(1.0, |t| t.charge(omega.max(0.0) / RPM_TO_RADS, gauge));
        self.charged_torque(omega, m, fuel, charge)
    }

    fn charged_torque(&self, omega: f64, m: f64, fuel: f64, charge: f64) -> f64 {
        let rpm = omega.max(0.0) / RPM_TO_RADS;
        let fric = self.friction_torque(omega);
        let combustion = (self.wot_torque(rpm) + fric.max(0.0)) * m.clamp(0.0, 1.0) * fuel * self.limiter_cut(rpm) * charge;
        combustion - fric
    }

    /// Share of the fuel the limiter lets through.
    fn limiter_cut(&self, rpm: f64) -> f64 {
        ((self.limiter_rpm + self.limiter_band - rpm) / self.limiter_band).clamp(0.0, 1.0)
    }

    /// What the turbocharger does with the engine at this speed, throttle and fuel, its rotor at `rotor` [rad/s] and the pressure
    /// `gauge` [Pa] above the ambient; `None` without one.
    pub fn blow(&self, omega: f64, m: f64, fuel: f64, rotor: f64, gauge: f64) -> Option<Flow> {
        let rpm = omega.max(0.0) / RPM_TO_RADS;
        self.turbo.as_ref().map(|t| t.flow(rpm, m.clamp(0.0, 1.0), fuel * self.limiter_cut(rpm), rotor, gauge))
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

    /// One of the roadster's engines, from her file.
    fn engine(id: &str) -> EngineParams {
        crate::CarFile::of_the_repository("scheggia").engine(id).unwrap().clone()
    }

    #[test]
    fn peak_power_175_to_190_bhp_near_7300() {
        let e = engine("2.0");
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
        let e = engine("2.0");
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

    /// Without a turbocharger the pressure says nothing, to the bit; with one, the combustion follows it and the friction does not.
    #[test]
    fn the_torque_follows_the_charge() {
        let mut e = engine("2.0");
        let w = 4000.0 * RPM_TO_RADS;
        assert_eq!(e.torque_blown(w, 0.7, 1.0, 5e4).to_bits(), e.torque(w, 0.7, 1.0).to_bits());
        e.turbo = Some(crate::turbo::tests::turbo());
        let held = e.turbo.as_ref().unwrap().held(4000.0);
        let fric = e.friction_torque(w);
        let full = e.torque(w, 1.0, 1.0);
        assert!((e.torque_blown(w, 1.0, 1.0, held - crate::turbo::P0) - full).abs() < 1e-9);
        let none = e.torque_blown(w, 1.0, 1.0, 0.0);
        assert!((none - ((full + fric) * crate::turbo::P0 / held - fric)).abs() < 1e-9, "{none}");
        assert!((e.torque_blown(w, 0.0, 1.0, 5e4) + fric).abs() < 1e-9);
    }

    #[test]
    fn small_engine_peak_power_is_about_135_bhp() {
        let e = engine("1.6");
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

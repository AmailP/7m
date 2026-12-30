//! An exhaust-driven turbocharger: the rotor's speed and the pressure between compressor and throttle, as a mean over the
//! engine's cycle.
//!
//! The exhaust drives the turbine, the turbine the compressor on the same shaft, and the compressor fills the volume the engine
//! breathes from. The rotor has to be brought up to speed by the exhaust it helps to make: that is the lag, and it comes out of
//! the law. A wastegate lets exhaust past the turbine so that the pressure stays at the one named for the engine's speed.
//!
//! A car's file writes sizes; what is the same for every small radial machine stands here as constants: worked out where it
//! says so, from a published source where it names one, and else estimates typical of small radial machines and petrol engines. Left out:
//! the pulses of single cylinders, what the exhaust's pressure takes from the engine while the boost builds (in steady running it is in the
//! file's torque), the little air a shut throttle lets by, surge as an oscillation, heat stored in the cooler, air thinner than at sea level.

use crate::integrate::rk4_step;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Ambient air: pressure [Pa] and temperature [K].
pub const P0: f64 = 101_325.0;
pub const T0: f64 = 293.0;

/// Gas constant of air, taken for the exhaust too, and the heat capacities of air and exhaust [J/kg K].
const R: f64 = 287.0;
const CP: f64 = 1005.0;
const CPG: f64 = 1148.0;

/// Compressor: ideal head over the tip speed's square with no flow, and what is lost of it over the inlet speed's square (estimates).
const HEAD: f64 = 0.60;
const LOSS: f64 = 2.5;
/// Its work over the tip speed's square: the slip of twelve blades (1 - 0.63 pi / 12), less with the flow as the blades are swept
/// back (estimate); never below `WORK_LEAST` (estimate).
const SLIP: f64 = 0.835;
const SWEEP: f64 = 0.78;
const WORK_LEAST: f64 = 0.3;
/// Surge line: inlet speed over tip speed below which the wheel goes on churning that much air. What the engine does not take of it
/// flows back, through a recirculation valve or in surge (estimate).
const SURGE: f64 = 0.08;
/// Below this inlet speed [m/s] the flow goes over smoothly from forward to back.
const V_LOW: f64 = 15.0;

/// Turbine: best efficiency in a steady stream, and the tip speed over the jet's speed it has it at (estimates; published maps of truck
/// turbines have 0.67 to 0.70 at 0.65 to 0.7).
const ETA: f64 = 0.65;
const BEST: f64 = 0.68;
/// The share of that efficiency on an engine of four cylinders, at full throttle: (rpm, share), straight between and flat outside. The mean
/// of nine set-ups of a two-litre four, three turbines with wheels of 47 mm and three manifolds, the wastegate welded shut (a university
/// thesis, read off its figures). There it is the factor that brings a simulation with the cylinders' pulses to the measured speed of the
/// rotor; that it holds in this mean over the cycle, for a larger wheel and, flat, above 1800 rpm is assumed.
const PULSES: [(f64, f64); 7] =
    [(1000.0, 0.90), (1300.0, 0.75), (1400.0, 0.75), (1500.0, 0.79), (1600.0, 0.87), (1700.0, 0.92), (1800.0, 0.98)];
/// Its nozzle's effective area over the throat's: the middle of 0.60 to 0.73, worked out from the flow of the same three turbines.
const NOZZLE: f64 = 0.665;
/// The open wastegate's effective area over its bore's (estimate).
const VALVE: f64 = 0.7;
/// Choked flow x sqrt(R T) / (area x pressure) of exhaust.
const CONE: f64 = 0.673;

/// Exhaust before the turbine at full throttle: (rpm, K), the middle of the same nine set-ups (740 to 900, 910 to 1085, 1030 to
/// 1165 K). From the last of them it goes straight to the file's `exhaust_temp`, which it has from `T_FULL_AT` rpm on: assumed.
const WARMING: [(f64, f64); 3] = [(1000.0, 820.0), (1500.0, 998.0), (1800.0, 1098.0)];
const T_FULL_AT: f64 = 3000.0;
/// Air to fuel at full load; exhaust with no load and with the fuel cut [K] (estimates).
const MIXTURE: f64 = 13.0;
const T_IDLE: f64 = 750.0;
const T_CUT: f64 = 500.0;

/// A turbocharger with its engine's breathing. SI units, pressures absolute.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turbo {
    /// Both wheels and the shaft about their axis [kg m²].
    pub rotor_inertia: f64,
    pub compressor: Compressor,
    pub turbine: Turbine,
    pub wastegate: Wastegate,
    /// Between compressor and throttle, with the cooler [m³].
    pub intake_volume: f64,
    /// Swept by all cylinders [m³].
    pub displacement: f64,
    /// Share of the displacement filled at the manifold's pressure and temperature.
    pub filling: f64,
    /// Air after the cooler, or after the compressor where there is none [K].
    pub charge_temp: f64,
    /// Exhaust before the turbine at full load, from 3000 rpm on [K]; below, the law has it cooler.
    pub exhaust_temp: f64,
    /// Torque of the bearings' oil per rad/s of the rotor [N m s].
    pub bearing_drag: f64,
}

/// The compressor wheel's diameters where the air enters and where it leaves [m].
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compressor {
    pub inlet: f64,
    pub outlet: f64,
}

/// The turbine wheel's outer diameter [m] and the narrowest section of its housing [m²].
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turbine {
    pub wheel: f64,
    pub throat: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wastegate {
    /// The valve's diameter [m].
    pub valve: f64,
    /// The pressure held: (rpm, Pa), by rising rpm, straight between and flat outside. The engine's `wot` is its torque at this
    /// pressure.
    pub boost: Vec<(f64, f64)>,
    /// From shut to fully open, half below and half above the pressure held [Pa].
    pub band: f64,
}

/// What the turbocharger does at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flow {
    /// The rotor's acceleration [rad/s²].
    pub rotor: f64,
    /// Rise of the pressure before the throttle [Pa/s].
    pub pressure: f64,
    /// Air through the compressor and into the engine [kg/s].
    pub air_in: f64,
    pub air_out: f64,
    /// Air that goes back round the compressor, through a valve or in surge [kg/s].
    pub air_back: f64,
    /// Exhaust that goes round the turbine by the wastegate [kg/s].
    pub spilled: f64,
    /// Pressure before the turbine [Pa].
    pub back_pressure: f64,
    /// How far the wastegate is open, 0 to 1.
    pub gate: f64,
    /// The turbine's, the compressor's and the bearings' power [W].
    pub turbine: f64,
    pub compressor: f64,
    pub bearings: f64,
}

/// The value at `x` of points by rising x: straight between, flat outside.
fn between(points: &[(f64, f64)], x: f64) -> f64 {
    let (first, last) = (points[0], points[points.len() - 1]);
    if x <= first.0 {
        return first.1;
    }
    points.windows(2).find(|w| x <= w[1].0).map_or(last.1, |w| w[0].1 + (x - w[0].0) / (w[1].0 - w[0].0) * (w[1].1 - w[0].1))
}

/// The pressure `gauge` above the ambient [Pa]. However hard they draw, the cylinders leave some.
fn absolute(gauge: f64) -> f64 {
    (P0 + gauge).max(0.1 * P0)
}

impl Turbo {
    /// The pressure the wastegate holds at an engine speed [Pa].
    pub fn held(&self, rpm: f64) -> f64 {
        between(&self.wastegate.boost, rpm)
    }

    /// Exhaust before the turbine with the throttle open at an engine speed [K].
    fn full_load_exhaust(&self, rpm: f64) -> f64 {
        let [a, b, c] = WARMING;
        between(&[a, b, c, (T_FULL_AT, self.exhaust_temp)], rpm).min(self.exhaust_temp)
    }

    /// The charge the engine gets, over that of its full-load torque: the pressure `gauge` [Pa] above the ambient over the one held.
    pub fn charge(&self, rpm: f64, gauge: f64) -> f64 {
        absolute(gauge) / self.held(rpm)
    }

    /// The rotor's inertia by its wheels' diameters [kg m2]: a measured rotor's (compressor 52 mm, turbine with shaft 43 mm; published) by
    /// their fifth power.
    pub fn inertia_by_size(&self) -> f64 {
        6.4e-6 * (self.compressor.outlet / 0.052).powi(5) + 10.6e-6 * (self.turbine.wheel / 0.043).powi(5)
    }

    /// The pressure it settles at with the throttle open at an engine speed [Pa], stepped by `h` [s] for ten seconds from a rotor that
    /// turns at half its speed.
    pub fn settled(&self, rpm: f64, h: f64) -> f64 {
        let mut x = [5000.0, 0.0];
        for _ in 0..(10.0 / h) as usize {
            rk4_step(&mut x, h, |s, d| {
                let f = self.flow(rpm, 1.0, 1.0, s[0], s[1]);
                (d[0], d[1]) = (f.rotor, f.pressure);
            });
        }
        P0 + x[1]
    }

    /// The inlet's area of the compressor [m²].
    fn inlet_area(&self) -> f64 {
        PI / 4.0 * self.compressor.inlet.powi(2)
    }

    /// At an engine speed, a throttle state `m` (0..1) and a share `burn` of the fuel (0..1), with the rotor at `rotor` [rad/s]
    /// and the pressure before the throttle `gauge` [Pa] above the ambient.
    pub fn flow(&self, rpm: f64, m: f64, burn: f64, rotor: f64, gauge: f64) -> Flow {
        let p2 = absolute(gauge);
        // (the rotor turns one way)
        let w = rotor.max(0.0);
        let held = self.held(rpm);
        let air_out = self.filling * m * p2 / (R * self.charge_temp) * self.displacement * rpm.max(0.0) / 120.0;

        // Compressor: the speed of the air at its inlet for the head it has to give.
        let radius = 0.5 * self.compressor.outlet;
        let tip = w * radius;
        let ideal = CP * T0 * ((p2 / P0).powf(R / CP) - 1.0);
        let spare = (HEAD * tip * tip - ideal) / LOSS;
        let v = spare / (spare * spare + V_LOW.powi(4)).sqrt().sqrt();
        let air_in = P0 / (R * T0) * self.inlet_area() * v;
        let work = if tip > 0.0 { (SLIP - SWEEP * v / tip).clamp(WORK_LEAST, SLIP) } else { SLIP };
        let churned = (P0 / (R * T0) * self.inlet_area() * SURGE * tip).max(air_in.abs());
        let compressor = churned * work * radius * radius * w;

        // Exhaust: from the turbine's nozzle and the open wastegate, side by side, to the ambient.
        let exhaust = air_out * (1.0 + burn / MIXTURE);
        // (by the throttle: the temperatures at full throttle were measured with the pressure each speed gave)
        let burning = T_IDLE + (self.full_load_exhaust(rpm) - T_IDLE) * m.clamp(0.0, 1.0);
        let t3 = T_CUT + (burning - T_CUT) * burn;
        let gate = (0.5 + (P0 + gauge - held) / self.wastegate.band).clamp(0.0, 1.0);
        let nozzle = NOZZLE * self.turbine.throat;
        let open = nozzle + VALVE * PI / 4.0 * self.wastegate.valve.powi(2) * gate;
        let p3 = (P0 * P0 + exhaust * exhaust * R * t3 / (CONE * open).powi(2)).sqrt();
        let jet = (2.0 * CPG * t3 * (1.0 - (P0 / p3).powf(R / CPG))).max(0.0).sqrt();
        // Power = flow x jet² / 2 x eta x (1 - (tip / jet / best - 1)²), over the speed: finite at rest.
        let k = 0.5 * self.turbine.wheel / BEST;
        let turbine = exhaust * nozzle / open * ETA * between(&PULSES, rpm) * k * (jet - 0.5 * w * k);

        let bearings = self.bearing_drag * w;
        Flow {
            rotor: (turbine - compressor - bearings) / self.rotor_inertia,
            pressure: R * self.charge_temp / self.intake_volume * (air_in - air_out),
            air_in,
            air_out,
            air_back: churned - air_in.max(0.0),
            spilled: exhaust * (1.0 - nozzle / open),
            back_pressure: p3,
            gate,
            turbine: turbine * w,
            compressor: compressor * w,
            bearings: bearings * w,
        }
    }

    /// The fastest the pressure can settle [1/s]: what the integration's step must be short enough for. The compressor's flow falls
    /// with the pressure the steepest where it is nothing: density x area / (density x loss x lowest speed) per Pa.
    pub fn stiffness(&self) -> f64 {
        R * self.charge_temp / self.intake_volume * self.inlet_area() / (LOSS * V_LOW)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A two-and-a-half litre four's, of the size of il Soffione's.
    pub(crate) fn turbo() -> Turbo {
        Turbo {
            rotor_inertia: 1.05e-4,
            compressor: Compressor { inlet: 0.0443, outlet: 0.066 },
            turbine: Turbine { wheel: 0.065, throat: 6.0e-4 },
            wastegate: Wastegate { valve: 0.038, boost: vec![(3000.0, 175e3), (5800.0, 152e3)], band: 6e3 },
            intake_volume: 0.009,
            displacement: 0.002479,
            filling: 0.84,
            charge_temp: 316.0,
            exhaust_temp: 1200.0,
            bearing_drag: 3e-6,
        }
    }

    /// Rotor and pressure after `t` seconds at one engine speed and throttle; `each` sees every step.
    fn after(t: &Turbo, from: [f64; 2], rpm: f64, m: f64, burn: f64, time: f64, h: f64, mut each: impl FnMut(f64, [f64; 2])) -> [f64; 2] {
        let mut x = from;
        for i in 0..(time / h).round() as usize {
            rk4_step(&mut x, h, |s, d| {
                let f = t.flow(rpm, m, burn, s[0], s[1]);
                (d[0], d[1]) = (f.rotor, f.pressure);
            });
            each((i + 1) as f64 * h, x);
        }
        x
    }

    fn steady(t: &Turbo, rpm: f64, m: f64) -> [f64; 2] {
        after(t, [5000.0, 0.0], rpm, m, 1.0, 40.0, 1e-3, |_, _| ())
    }

    /// Time from the throttle's opening (from a fifth) to 90 % of the rise [s].
    fn lag(t: &Turbo, rpm: f64) -> f64 {
        let (from, to) = (steady(t, rpm, 0.2), steady(t, rpm, 1.0));
        let mut at = f64::MAX;
        after(t, from, rpm, 1.0, 1.0, 20.0, 1e-3, |time, x| {
            if x[1] >= from[1] + 0.9 * (to[1] - from[1]) {
                at = at.min(time);
            }
        });
        at
    }

    #[test]
    fn the_wastegate_holds_the_pressure_named_for_the_speed() {
        let t = turbo();
        assert_eq!(t.held(1000.0), 175e3);
        assert_eq!(t.held(4400.0), 163.5e3);
        assert_eq!(t.held(7000.0), 152e3);
        for rpm in [3000.0, 4000.0, 5000.0, 5800.0, 6500.0] {
            let x = steady(&t, rpm, 1.0);
            let f = t.flow(rpm, 1.0, 1.0, x[0], x[1]);
            println!("{rpm} rpm: {:.0} Pa of {:.0}, rotor {:.0} rpm, gate {:.2}, before the turbine {:.0} Pa", P0 + x[1], t.held(rpm), x[0] * 9.5493, f.gate, f.back_pressure);
            assert!((P0 + x[1] - t.held(rpm)).abs() <= 0.5 * t.wastegate.band, "{rpm}: {}", P0 + x[1]);
            assert!(f.gate > 0.0 && f.gate < 1.0, "{rpm}: {}", f.gate);
        }
    }

    /// Single moments, worked out from the design note's law by a second program: building up, held by the wastegate, a light load
    /// with a slow rotor, the fuel cut with the throttle nearly shut, and full throttle at low revs.
    #[test]
    fn the_law_is_the_notes() {
        let t = turbo();
        // rpm, throttle, fuel, rotor, gauge: air in and out, before the turbine, gate, turbine, compressor [W], rotor [rad/s2]
        for (at, want) in [
            ([4000.0, 1.0, 1.0, 9000.0, 50e3], [0.153959, 0.115818, 290_810.0, 0.0, 19_956.0, 8_383.16, 11_989.3]),
            ([4000.0, 1.0, 1.0, 9200.0, 66e3], [0.11709, 0.128064, 171_739.0, 0.589881, 6_462.73, 7_263.63, -1_091.95]),
            ([3000.0, 0.3, 1.0, 4000.0, 3e3], [0.104869, 0.0179654, 107_635.0, 0.0, 185.98, 916.068, -1_852.59]),
            ([5000.0, 0.1, 0.0, 8000.0, 40e3], [0.131079, 0.0135206, 103_105.0, 0.0, -397.025, 5_723.26, -7_514.62]),
            ([1500.0, 1.0, 1.0, 5000.0, 20e3], [0.0298094, 0.0348215, 125_908.0, 0.0, 1_051.62, 616.077, 686.749]),
        ] {
            let f = t.flow(at[0], at[1], at[2], at[3], at[4]);
            for (got, want) in [f.air_in, f.air_out, f.back_pressure, f.gate, f.turbine, f.compressor, f.rotor].iter().zip(want) {
                assert!((got - want).abs() <= 1e-3 * want.abs(), "{at:?}: {got} {want}, {f:?}");
            }
        }
    }

    /// However low the pressure is drawn, the engine's charge and the air it takes are of one pressure, above nothing.
    #[test]
    fn the_charge_never_turns_negative() {
        let t = turbo();
        assert!(t.charge(3000.0, -2.0 * P0) > 0.0);
        let air = |gauge: f64| t.flow(3000.0, 1.0, 1.0, 5e3, gauge).air_out;
        assert!((t.charge(3000.0, -2.0 * P0) / t.charge(3000.0, 0.0) - air(-2.0 * P0) / air(0.0)).abs() < 1e-12);
    }

    #[test]
    fn the_charge_is_the_pressure_over_the_one_held() {
        let t = turbo();
        assert_eq!(t.charge(3000.0, 175e3 - P0), 1.0);
        assert_eq!(t.charge(3000.0, 0.0), P0 / 175e3);
    }

    #[test]
    fn at_low_speed_there_is_too_little_exhaust_for_the_pressure() {
        let t = turbo();
        let got = [800.0, 1000.0, 1200.0].map(|rpm| P0 + steady(&t, rpm, 1.0)[1]);
        println!("{got:.0?}");
        assert!(got.is_sorted() && got[0] > P0 && got[2] < 0.9 * t.held(1200.0), "{got:?}");
    }

    #[test]
    fn the_lag_shortens_with_the_engines_speed_and_grows_with_the_rotors_inertia() {
        let t = turbo();
        let lags = [2000.0, 2500.0, 3000.0, 4000.0, 5800.0].map(|rpm| lag(&t, rpm));
        println!("{lags:.2?}");
        // (the design note's figures, which a second program worked out from its law)
        for (lag, noted) in lags.iter().zip([2.31, 1.30, 0.86, 0.49, 0.24]) {
            assert!((lag / noted - 1.0).abs() < 0.03, "{lags:?}");
        }
        let mut heavy = turbo();
        heavy.rotor_inertia *= 2.0;
        let twice = lag(&heavy, 3000.0) / lags[2];
        assert!((1.8..2.05).contains(&twice), "{twice}");
    }

    /// In a steady state the turbine's power goes into the compressor and the bearings, and the compressor takes more than the
    /// ideal work for the pressure it makes.
    #[test]
    fn the_powers_balance_and_the_compressor_loses_some() {
        let t = turbo();
        for rpm in [2000.0, 3000.0, 4000.0, 5800.0] {
            let x = steady(&t, rpm, 1.0);
            let f = t.flow(rpm, 1.0, 1.0, x[0], x[1]);
            assert!((f.turbine / (f.compressor + f.bearings) - 1.0).abs() < 1e-3, "{f:?}");
            assert!((f.air_in / f.air_out - 1.0).abs() < 1e-3, "{f:?}");
            let ideal = f.air_in * 1005.0 * T0 * (((P0 + x[1]) / P0).powf(2.0 / 7.0) - 1.0);
            let efficiency = ideal / f.compressor;
            println!("{rpm} rpm: {:.3} kg/s, turbine {:.1} kW, efficiency {efficiency:.2}", f.air_in, f.turbine / 1e3);
            assert!((0.55..0.82).contains(&efficiency), "{efficiency}");
        }
    }

    #[test]
    fn a_shut_throttle_lets_the_pressure_fall_while_the_rotor_runs_on() {
        let t = turbo();
        let full = steady(&t, 4000.0, 1.0);
        let mut lowest = f64::MAX;
        let shut = after(&t, full, 4000.0, 0.05, 0.0, 1.0, 1e-3, |_, x| lowest = lowest.min(x[1]));
        println!("{full:?} {shut:?}");
        assert!(shut[0] < full[0] && shut[0] > 0.2 * full[0]);
        assert!(shut[1] < 0.8 * full[1] && lowest > -5e3, "{shut:?} {lowest}");
    }

    #[test]
    fn a_still_engine_and_rotor_stay_still() {
        assert_eq!(turbo().flow(0.0, 0.0, 1.0, 0.0, 0.0).rotor, 0.0);
        assert_eq!(turbo().flow(0.0, 0.0, 1.0, 0.0, 0.0).pressure, 0.0);
    }

    /// The game's step is short enough: a tenth of it gives the same run.
    #[test]
    fn a_step_of_a_millisecond_is_short_enough() {
        let t = turbo();
        assert!((100.0..2000.0).contains(&t.stiffness()), "{}", t.stiffness());
        let run = |h: f64| {
            let mut x = steady(&t, 3000.0, 0.2);
            let mut seen = Vec::new();
            for (rpm, m, burn, time) in [(3000.0, 1.0, 1.0, 2.0), (3000.0, 0.0, 0.0, 0.3), (6500.0, 1.0, 1.0, 1.0), (900.0, 0.1, 1.0, 1.0)] {
                x = after(&t, x, rpm, m, burn, time, h, |_, _| ());
                seen.push(x);
            }
            seen
        };
        let (coarse, fine) = (run(1e-3), run(1e-4));
        println!("{coarse:?}\n{fine:?}");
        for (a, b) in coarse.iter().zip(&fine) {
            assert!((a[0] / b[0] - 1.0).abs() < 1e-3 && (a[1] - b[1]).abs() < 100.0, "{a:?} {b:?}");
        }
    }
}

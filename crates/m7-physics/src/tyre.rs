//! Pacejka Magic Formula tyre (MF 5.2-style subset) with combined slip via cosine
//! weighting functions, camber thrust, pneumatic trail, rolling resistance, and a
//! transient carcass model that stays well-posed down to zero speed.
//!
//! Transient model: the contact patch is connected to the rim by a carcass spring/damper
//! (`c`, `d`) per direction, with deflection `e` (patch minus rim) as state. The massless
//! patch is in equilibrium between carcass force and ground friction, the latter given by
//! the steady-state Magic Formula evaluated at the patch slip velocity `V_s + ė`. The
//! friction law is linearised with its secant gain `g = F_ss / (-V_s) ≥ 0`, giving
//!
//! ```text
//!   ė = (F_ss(V_s) − c e) / (g + d),      F = c e + d ė
//! ```
//!
//! At speed this is the classic relaxation-length model (`σ = C_κ / c`, load dependent);
//! while sliding (`g → 0`) the force follows the friction law immediately; at standstill
//! (`g → C_κ / v_low`) the patch sticks and the carcass acts as a damped spring. All
//! eigenvalues stay bounded by `c/d` and `d/m`, so the model is non-stiff at 1 ms.

use serde::{Deserialize, Serialize};
use std::f64::consts::FRAC_PI_2;

/// What a tyre's inflation pressure [bar] sets.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inflation {
    /// The radial rate [N/m].
    pub radial: RadialLaw,
    /// The cornering stiffness, the carcass's lateral rate and the rolling resistance, on a
    /// tyre where they follow the pressure too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grip: Option<GripLaw>,
}

/// The radial rate by the pressure.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum RadialLaw {
    /// The air carries the load: `rate` [N/m] of a known tyre at its pressure `at` [bar],
    /// in proportion to the pressure, times `size`, this tyre's size against that one's.
    Air { rate: f64, at: f64, size: f64 },
    /// A stiff carcass carries a share: `rate` [N/m] at the pressure `at` [bar], of which
    /// `carcass` is there without air and `air` goes with the pressure.
    AirAndCarcass { rate: f64, at: f64, carcass: f64, air: f64 },
}

impl RadialLaw {
    /// The radial rate at `bar` [N/m].
    pub fn rate(&self, bar: f64) -> f64 {
        match *self {
            RadialLaw::Air { rate, at, size } => rate * bar / at * size,
            RadialLaw::AirAndCarcass { rate, at, carcass, air } => rate * (carcass + air * bar / at),
        }
    }

    /// The pressure at which the radial rate is `k` [bar].
    pub fn pressure(&self, k: f64) -> f64 {
        match self {
            RadialLaw::Air { .. } => k / self.rate(1.0),
            RadialLaw::AirAndCarcass { .. } => {
                let k0 = self.rate(0.0);
                (k - k0) / (self.rate(1.0) - k0)
            }
        }
    }
}

/// How cornering and rolling follow the pressure: each by a power of the pressure over
/// `reference`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GripLaw {
    /// The pressure the figures are for [bar].
    pub reference: f64,
    /// Cornering stiffness over load, per degree of slip, at the tyre's `fz0`.
    pub cornering: f64,
    pub cornering_exponent: f64,
    /// Relaxation length [m]: the cornering stiffness over the carcass's lateral rate.
    pub relaxation: f64,
    pub rolling: f64,
    pub rolling_exponent: f64,
    /// How a change of pressure on a fitted tyre is worked out. The two are one law and part
    /// in the last digits only; a car keeps the one its figures were made with.
    pub change: PressureChange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PressureChange {
    /// By the new pressure over the present one.
    FromPresent,
    /// By the new pressure's factor over the present one's, each against the reference.
    ThroughReference,
}

impl GripLaw {
    /// The factor of a change from `old` to `bar`, for this exponent.
    fn factor(&self, bar: f64, old: f64, exponent: f64) -> f64 {
        match self.change {
            PressureChange::FromPresent => (bar / old).powf(exponent),
            PressureChange::ThroughReference => (bar / self.reference).powf(exponent) / (old / self.reference).powf(exponent),
        }
    }
}

/// Tyre parameters (per axle).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TyreParams {
    /// Unloaded radius [m].
    pub radius: f64,
    /// Radial stiffness [N/m] and damping [N s/m].
    pub k_radial: f64,
    pub c_radial: f64,
    /// Nominal load [N].
    pub fz0: f64,
    // Longitudinal pure slip.
    pub cx: f64,
    pub mux: f64,
    /// Load sensitivity of μx per unit dfz (pDx2).
    pub mux_load: f64,
    pub ex: f64,
    /// Slip stiffness / Fz at nominal load [-] (pKx1).
    pub kx: f64,
    /// Exponential load dependence of slip stiffness (pKx3).
    pub kx_load: f64,
    // Lateral pure slip.
    pub cy: f64,
    pub muy: f64,
    pub muy_load: f64,
    pub ey: f64,
    /// Cornering stiffness peak / Fz0 [1/rad] (pKy1).
    pub ky1: f64,
    /// Load at cornering stiffness peak / Fz0 (pKy2).
    pub ky2: f64,
    /// Camber thrust per rad, as a fraction of Fz.
    pub camber_thrust: f64,
    /// Reduction of μy with camber² (pDy3).
    pub muy_camber: f64,
    // Combined slip (cosine weighting).
    pub rbx1: f64,
    pub rbx2: f64,
    pub rcx1: f64,
    pub rby1: f64,
    pub rby2: f64,
    pub rcy1: f64,
    // Aligning moment.
    /// Pneumatic trail at zero slip and nominal load [m].
    pub trail0: f64,
    /// Decay of trail with slip angle.
    pub trail_b: f64,
    /// Rolling-resistance coefficient.
    pub rolling_resistance: f64,
    // Transient carcass.
    pub carcass_kx: f64,
    pub carcass_ky: f64,
    pub carcass_dx: f64,
    pub carcass_dy: f64,
    /// Small reference speed keeping slip finite at standstill [m/s].
    pub v_low: f64,
    /// Tread width [m] (lateral extent of the enveloping contact, and the contact width
    /// on soil).
    pub width: f64,
    /// Tread factor on soil: the share of the contact over which the soil shears soil on
    /// soil (in the grooves and between the blocks) rather than sliding along the rubber
    /// (see `soil`). Set per tyre from its tread pattern, basis at each tyre: free
    /// estimates (racing slick 0, no grooves by design; semi-slick 0.10, road radial
    /// 0.30, mud-and-snow 0.60). What they do: the largest shear on the dry sand is 0.34,
    /// 0.36, 0.40 and 0.45 of the load (the mud-and-snow 15 % above the road radial, 27 %
    /// above the semi-slick, 32 % above the slick). Sanity
    /// bounds, none on our soils: on snow, groove width and groove angle moved a treaded
    /// tyre's traction by 3-11 % (measured 0.80 against 0.89 kN for narrow and wide
    /// grooves; 0.92-0.94 kN for straight, V and reverse-V grooves; Wong, Theory of
    /// Ground Vehicles, Tables 2.8 and 2.9, after its reference 2.71, where the book's
    /// prediction fell 25-35 % short of the measurements); on sand, lug and block
    /// treads pulled harder than smooth and rib treads from about 18 % slip (Shinone et
    /// al., Eng. Agric. Environ. Food 3 (2010) 61-66, figures only, no values read).
    /// So pattern details within one kind of tread move traction by about a tenth, and
    /// smooth against block treads by more, by how much unmeasured here: the 15-32 %
    /// spread is at the upper end of that and is flagged as an estimate.
    pub tread_soil: f64,
    /// What the inflation pressure sets, on a tyre whose pressure can be set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inflation: Option<Inflation>,
}

impl TyreParams {
    /// The inflation pressure [bar], read back from the radial rate, on a tyre whose
    /// pressure can be set.
    pub fn pressure(&self) -> Option<f64> {
        Some(self.inflation.as_ref()?.radial.pressure(self.k_radial))
    }

    /// Inflate the fitted tyre to `bar`: what the pressure sets follows, from the figures the
    /// tyre has now; the others stay.
    pub fn inflate(&mut self, bar: f64) {
        let Some(law) = &self.inflation else {
            return;
        };
        let old = law.radial.pressure(self.k_radial);
        if old <= 0.0 || bar <= 0.0 {
            return;
        }
        self.k_radial = law.radial.rate(bar);
        if let Some(g) = &law.grip {
            let k = g.factor(bar, old, g.cornering_exponent);
            self.ky1 *= k;
            self.carcass_ky *= k;
            self.rolling_resistance *= g.factor(bar, old, g.rolling_exponent);
        }
    }

    /// This tyre as new at `bar`: what the pressure sets is worked out afresh.
    pub fn at_pressure(&self, bar: f64) -> TyreParams {
        let mut t = self.clone();
        let Some(law) = &self.inflation else {
            return t;
        };
        t.k_radial = law.radial.rate(bar);
        if let Some(g) = &law.grip {
            let coef = g.cornering * (bar / g.reference).powf(g.cornering_exponent);
            t.ky1 = coef.to_degrees() / (2.0 * (1.0f64 / t.ky2).atan()).sin();
            t.carcass_ky = coef.to_degrees() * t.fz0 / g.relaxation;
            t.rolling_resistance = g.rolling * (bar / g.reference).powf(g.rolling_exponent);
        }
        t
    }

    fn dfz(&self, fz: f64) -> f64 {
        (fz - self.fz0) / self.fz0
    }

    /// Peak longitudinal friction coefficient at load `fz`.
    pub fn mu_x(&self, fz: f64) -> f64 {
        self.mux * (1.0 + self.mux_load * self.dfz(fz))
    }

    /// Peak lateral friction coefficient at load `fz` and camber `gamma` [rad].
    pub fn mu_y(&self, fz: f64, gamma: f64) -> f64 {
        self.muy * (1.0 + self.muy_load * self.dfz(fz)) * (1.0 - self.muy_camber * gamma * gamma)
    }

    /// Longitudinal slip stiffness dFx/dκ at κ = 0 [N].
    pub fn slip_stiffness(&self, fz: f64) -> f64 {
        fz * self.kx * (self.kx_load * self.dfz(fz)).exp()
    }

    /// Cornering stiffness dFy/dα at α = 0 [N/rad].
    pub fn cornering_stiffness(&self, fz: f64) -> f64 {
        self.ky1 * self.fz0 * (2.0 * (fz / (self.ky2 * self.fz0)).atan()).sin()
    }

    /// Pure longitudinal force and Fx/κ (secant ratio) at slip ratio κ. Beyond
    /// the peak it does as `slide` says.
    /// `skid`: the slip speed over the faster of road and rim, 1 for a wheel that is locked,
    /// or spins on the spot, whichever way the car goes (used on loose gravel alone).
    fn fx0(&self, fz: f64, kappa: f64, mu: f64, slide: Slide, skid: f64) -> (f64, f64) {
        let d = self.mu_x(fz) * fz * mu;
        let k = self.slip_stiffness(fz);
        // (The formula's value at large slip is sin(C π/2) of its peak.)
        let (d, cx, ex) = match slide {
            Slide::Falls => (d, self.cx, self.ex),
            Slide::Levels => (d, 2.0 - UNPAVED_SLIDING.asin() / std::f64::consts::FRAC_PI_2, self.ex),
            Slide::Ploughs => (d * STONE_ROLLING, 1.0, 0.0),
        };
        let b = k / (cx * d);
        let bk = b * kappa;
        let mut f = d * (cx * (bk - ex * (bk - bk.atan())).atan()).sin();
        if slide == Slide::Ploughs {
            f *= 1.0 + (1.0 / STONE_ROLLING - 1.0) * ((skid.min(1.0) - STONE_FROM) / (1.0 - STONE_FROM)).max(0.0).powi(2);
        }
        let ratio = if kappa.abs() < 1e-9 { k } else { f / kappa };
        (f, ratio)
    }

    /// Pure lateral force from slip (without camber shift), and its secant ratio Fy/tanα.
    /// Where it does not fall (`slide`) it rises to its top without a peak (C = 1, E = 0).
    fn fy0(&self, fz: f64, alpha: f64, gamma: f64, mu: f64, slide: Slide) -> (f64, f64) {
        let d = self.mu_y(fz, gamma) * fz * mu;
        let k = self.cornering_stiffness(fz);
        let (cy, ey) = if slide == Slide::Falls { (self.cy, self.ey) } else { (1.0, 0.0) };
        let b = k / (cy * d);
        let ba = b * alpha;
        let f = d * (cy * (ba - ey * (ba - ba.atan())).atan()).sin();
        let t = alpha.tan();
        let ratio = if t.abs() < 1e-9 { k } else { f / t };
        (f, ratio)
    }

    fn g_x_alpha(&self, kappa: f64, alpha: f64) -> f64 {
        let b = self.rbx1 * (self.rbx2 * kappa).atan().cos();
        (self.rcx1 * (b * alpha).atan()).cos()
    }

    fn g_y_kappa(&self, kappa: f64, alpha: f64) -> f64 {
        let b = self.rby1 * (self.rby2 * alpha).atan().cos();
        (self.rcy1 * (b * kappa).atan()).cos()
    }

    /// Steady-state combined-slip forces. `kappa` slip ratio, `alpha` slip angle [rad]
    /// (positive gives positive lateral force), `gamma` inclination [rad].
    pub fn steady(&self, fz: f64, kappa: f64, alpha: f64, gamma: f64) -> Steady {
        self.steady_mu(fz, kappa, alpha, gamma, 1.0)
    }

    /// As [`steady`](Self::steady) on a surface whose friction is `mu` × the reference
    /// (slip stiffnesses unchanged, peak and sliding forces scaled).
    pub fn steady_mu(&self, fz: f64, kappa: f64, alpha: f64, gamma: f64, mu: f64) -> Steady {
        self.steady_on(fz, kappa, alpha, gamma, mu, Slide::Falls, 0.0)
    }

    /// As [`steady_mu`](Self::steady_mu), with the curves of the ground's
    /// `slide` and the wheel's `skid` (`fx0`).
    #[allow(clippy::too_many_arguments)]
    pub fn steady_on(&self, fz: f64, kappa: f64, alpha: f64, gamma: f64, mu: f64, slide: Slide, skid: f64) -> Steady {
        if fz <= 0.0 {
            return Steady::default();
        }
        let (fx0, rx0) = self.fx0(fz, kappa, mu, slide, skid);
        let (fy0, ry0) = self.fy0(fz, alpha, gamma, mu, slide);
        let gxa = self.g_x_alpha(kappa, alpha);
        let gyk = self.g_y_kappa(kappa, alpha);
        let bias = gyk * self.camber_thrust * fz * gamma;
        Steady {
            fx: gxa * fx0,
            fy: gyk * fy0 + bias,
            fy_bias: bias,
            ratio_x: gxa * rx0,
            ratio_y: gyk * ry0,
        }
    }

    /// Pneumatic trail [m] at slip angle `alpha`.
    pub fn trail(&self, fz: f64, alpha: f64) -> f64 {
        if fz <= 0.0 {
            return 0.0;
        }
        self.trail0 * (fz / self.fz0).sqrt() * (self.trail_b * alpha).atan().cos()
    }

    /// Slip ratio at peak Fx and slip angle at peak Fy, at load `fz`.
    pub fn peak_slips(&self, fz: f64) -> (f64, f64) {
        let arg_max = |f: &dyn Fn(f64) -> f64, hi: f64| {
            let mut best = (0.0, f64::MIN);
            let n = 2000;
            for i in 1..=n {
                let s = hi * i as f64 / n as f64;
                let v = f(s);
                if v > best.1 {
                    best = (s, v);
                }
            }
            best.0
        };
        let k = arg_max(&|k| self.fx0(fz, k, 1.0, Slide::Falls, 0.0).0, 0.5);
        let a = arg_max(&|a| self.fy0(fz, a, 0.0, 1.0, Slide::Falls).0, 0.5);
        (k, a)
    }
}

/// Steady-state combined-slip result.
#[derive(Clone, Copy, Debug, Default)]
pub struct Steady {
    pub fx: f64,
    pub fy: f64,
    /// Part of `fy` not caused by slip (camber thrust).
    pub fy_bias: f64,
    /// Fx / κ (secant), ≥ 0.
    pub ratio_x: f64,
    /// (Fy − bias) / tan α (secant), ≥ 0.
    pub ratio_y: f64,
}

/// Inputs to the transient tyre evaluation, in the contact frame (x forward along the
/// wheel heading, y lateral to the right).
#[derive(Clone, Copy, Debug, Default)]
pub struct TyreInput {
    pub fz: f64,
    /// Speed of the wheel centre along the wheel heading [m/s].
    pub vx: f64,
    /// Longitudinal slip velocity of the rim contact point, `vx − ω r_e` [m/s].
    pub vsx: f64,
    /// Lateral slip velocity [m/s].
    pub vsy: f64,
    /// Inclination of the wheel plane towards +y [rad].
    pub gamma: f64,
    /// Carcass deflections (state) [m].
    pub ex: f64,
    pub ey: f64,
    /// Surface friction scale (1 = reference surface).
    pub mu: f64,
    /// What the forces do at large slip.
    pub slide: Slide,
}

/// Transient tyre output.
#[derive(Clone, Copy, Debug, Default)]
pub struct TyreOutput {
    pub fx: f64,
    pub fy: f64,
    pub mz: f64,
    pub dex: f64,
    pub dey: f64,
    pub kappa: f64,
    pub alpha: f64,
}

/// Sliding over peak grip lengthways on gravel: 0.55 over 0.60 (Wong, "Theory of Ground
/// Vehicles", Table 1.2). Sideways the force levels off without a peak: ASSUMED, on one
/// sentence about dry gravel (Hsu, Laws and Gerdes, IEEE Trans. Control Systems Technology
/// 18 (2010), "does not reach a distinct peak and simply levels off"; its measured curve was
/// not seen). How soon it levels off is ASSUMED too: by the tyre's own stiffness on asphalt.
/// Verges and dry grass are taken as gravel in both (ASSUMED).
/// (Other sources disagree on the fall, and soft ground should lower the stiffness too:
/// `docs/design.md`, "Loose ground": "It levels off".)
const UNPAVED_SLIDING: f64 = 0.55 / 0.60;

/// On loose gravel a locked wheel holds more than one that still turns: it ploughs the stones
/// up before it. Wong, Fig. 1.18 (p. 28: a car tyre on loose gravel at 64 km/h), the middle of its band
/// read by eye: 0.43 at 20 % skid, 0.45 at 60 %, 0.46 at 80 %, 0.47 at 90 %, 0.51 locked. So the
/// wheel that turns levels off at 0.9 of the locked one, and the rest comes over the last fifth
/// of the skid, with its square. (At 20 % that is a little over the reading, 0.88 of the locked
/// wheel against 0.84.) ASSUMED: a spinning wheel does as a locked one (the figure is
/// of braking alone), at every speed. Sideways the force levels off as on packed gravel, at the
/// whole of `Ground::mu_scale`.
const STONE_ROLLING: f64 = 0.9;
const STONE_FROM: f64 = 0.8;

/// What a tyre's forces do on a surface at large slip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slide {
    /// As the tyre's own curves say, measured on asphalt.
    #[default]
    Falls,
    /// Unpaved ground: sideways they level off, lengthways they fall a little (`UNPAVED_SLIDING`).
    Levels,
    /// Loose gravel: as `Levels`, and a wheel near locked holds the most (`STONE_ROLLING`).
    Ploughs,
}

impl TyreParams {
    /// Evaluate forces and deflection rates.
    pub fn transient(&self, i: &TyreInput) -> TyreOutput {
        let vref = i.vx.abs() + self.v_low;
        let kappa = -i.vsx / vref;
        let sy = -i.vsy / vref;
        let alpha = sy.atan();
        // (The rim's speed over the ground is vx − vsx.)
        let skid = i.vsx.abs() / (i.vx.abs().max((i.vx - i.vsx).abs()) + self.v_low);
        let s = self.steady_on(i.fz, kappa, alpha, i.gamma, i.mu, i.slide, skid);
        let gx = s.ratio_x.max(0.0) / vref;
        let gy = s.ratio_y.max(0.0) / vref;
        let fssx = -gx * i.vsx;
        let fssy = s.fy_bias - gy * i.vsy;
        let dex = (fssx - self.carcass_kx * i.ex) / (gx + self.carcass_dx);
        let dey = (fssy - self.carcass_ky * i.ey) / (gy + self.carcass_dy);
        let fx = self.carcass_kx * i.ex + self.carcass_dx * dex;
        let fy = self.carcass_ky * i.ey + self.carcass_dy * dey;
        // Trail sits behind the contact centre relative to the direction of travel.
        let dir = (i.vx / 0.5).tanh();
        let mz = self.trail(i.fz, alpha) * fy * dir;
        TyreOutput { fx, fy, mz, dex, dey, kappa, alpha }
    }

    /// As [`transient`](Self::transient) on soil: the steady-state force law is the
    /// soil's shear (`soil::SoilShear::force`) at the resultant slip (slip velocity over
    /// the larger of travel and rim speed), opposing the slip velocity. The carcass in series is the same as on asphalt. No camber thrust
    /// on soil (left out); the aligning moment keeps the tarmac pneumatic trail
    /// (assumption, flagged).
    pub fn transient_soil(&self, i: &TyreInput, shear: &crate::soil::SoilShear) -> TyreOutput {
        let vref = i.vx.abs() + self.v_low;
        let kappa = -i.vsx / vref;
        let alpha = (-i.vsy / vref).atan();
        // Shear displacement per unit length along the contact: slip velocity over the
        // larger of the travel and the rim speed (the book's i = (ω r − v) / ω r for a
        // spinning wheel, the skid for a sliding one; bounded by about 1).
        let denom = i.vx.abs().max((i.vx - i.vsx).abs()) + self.v_low;
        let s = (i.vsx * i.vsx + i.vsy * i.vsy).sqrt() / denom;
        // Secant ratio F / s (the same for both directions: the force opposes the slip).
        let ratio = shear.secant(i.fz, s);
        let g = ratio / denom;
        let fssx = -g * i.vsx;
        let fssy = -g * i.vsy;
        let dex = (fssx - self.carcass_kx * i.ex) / (g + self.carcass_dx);
        let dey = (fssy - self.carcass_ky * i.ey) / (g + self.carcass_dy);
        let fx = self.carcass_kx * i.ex + self.carcass_dx * dex;
        let fy = self.carcass_ky * i.ey + self.carcass_dy * dey;
        let dir = (i.vx / 0.5).tanh();
        let mz = self.trail(i.fz, alpha) * fy * dir;
        TyreOutput { fx, fy, mz, dex, dey, kappa, alpha }
    }

    /// Sliding fraction 0..1 for effects, from slip normalised by the peak slips.
    pub fn sliding_fraction(&self, kappa: f64, alpha: f64, peak: (f64, f64)) -> f64 {
        let s = ((kappa / peak.0).powi(2) + (alpha / peak.1).powi(2)).sqrt();
        (s - 1.0).clamp(0.0, 1.0)
    }
}

/// Wrap an angle to [0, 2π).
pub fn angle_wrap(a: f64) -> f64 {
    let two_pi = 4.0 * FRAC_PI_2;
    a - two_pi * (a / two_pi).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The roadster, from her file.
    fn roadster() -> crate::CarParams {
        crate::CarFile::of_the_repository("scheggia").params()
    }

    fn tyres() -> [TyreParams; 2] {
        { let p = roadster(); [p.tyre_front, p.tyre_rear] }
    }

    /// On loose gravel the braking force follows the figure's shares of the locked wheel's
    /// (Wong, Fig. 1.18), sideways as on other unpaved ground, and asphalt's curves stay.
    #[test]
    fn a_locked_wheel_holds_most_on_loose_gravel() {
        let t = roadster().tyre_front;
        let fz = t.fz0;
        let fx = |k: f64, s: Slide| t.steady_on(fz, k, 0.0, 0.0, 0.66, s, k.abs()).fx;
        let locked = fx(-1.0, Slide::Ploughs);
        assert!((-locked / (0.66 * t.mu_x(fz) * fz) - 1.0).abs() < 0.02, "{locked}");
        // (0.40: between the readings at 0.20 and 0.60.)
        for (skid, share) in [(0.4, 0.87), (0.6, 0.88), (0.8, 0.90), (0.9, 0.92)] {
            let got = fx(-skid, Slide::Ploughs) / locked;
            assert!((got - share).abs() < 0.03, "at {skid}: {got}, read {share}");
        }
        assert!(fx(-1.0, Slide::Levels) / fx(-0.2, Slide::Levels) < 1.0);
        let fy = |s: Slide| t.steady_on(fz, 0.0, 0.3, 0.0, 0.66, s, 0.0).fy;
        assert_eq!(fy(Slide::Ploughs), fy(Slide::Levels));
    }

    /// On loose gravel a wheel does the same whichever way the car goes: locked it holds the
    /// most, and driven at twice the road's speed less, against the way it slips.
    #[test]
    fn loose_gravel_is_the_same_in_reverse() {
        let t = roadster().tyre_front;
        // (The steady force against the slip, the carcass at rest in its deflection.)
        let at = |vx: f64, rim: f64| {
            let i = TyreInput { fz: t.fz0, vx, vsx: vx - rim, mu: 0.66, slide: Slide::Ploughs, ..Default::default() };
            let mut ex = 0.0;
            for _ in 0..20_000 {
                ex += 1e-4 * t.transient(&TyreInput { ex, ..i }).dex;
            }
            t.transient(&TyreInput { ex, ..i }).fx
        };
        for (v, rim) in [(10.0, 0.0), (10.0, 5.0), (10.0, 20.0), (1.0, 8.0), (1e-9, 8.0)] {
            let (ahead, back) = (at(v, rim), at(-v, -rim));
            assert!((ahead + back).abs() < 1e-6 * ahead.abs(), "{v} m/s, rim {rim}: {ahead} and {back}");
        }
        assert!(at(-10.0, 0.0) > 1.05 * at(-10.0, -5.0), "locked {} against rolling {}", at(-10.0, 0.0), at(-10.0, -5.0));
        assert!(at(10.0, 20.0) > 0.0 && at(-10.0, -20.0) < 0.0);
    }

    #[test]
    fn curves_are_odd_symmetric() {
        for t in tyres() {
            for fz in [800.0, t.fz0, 3000.0] {
                for i in 0..200 {
                    let s = i as f64 * 0.01;
                    let a = t.steady(fz, s, 0.0, 0.0);
                    let b = t.steady(fz, -s, 0.0, 0.0);
                    assert!((a.fx + b.fx).abs() < 1e-9 * (1.0 + a.fx.abs()));
                    let a = t.steady(fz, 0.0, s * 0.5, 0.0);
                    let b = t.steady(fz, 0.0, -s * 0.5, 0.0);
                    assert!((a.fy + b.fy).abs() < 1e-9 * (1.0 + a.fy.abs()));
                    // Combined: symmetric in both slips.
                    let a = t.steady(fz, s * 0.3, s * 0.2, 0.0);
                    let b = t.steady(fz, -s * 0.3, -s * 0.2, 0.0);
                    assert!((a.fx + b.fx).abs() < 1e-9 * (1.0 + a.fx.abs()));
                    assert!((a.fy + b.fy).abs() < 1e-9 * (1.0 + a.fy.abs()));
                }
            }
        }
    }

    #[test]
    fn peak_mu_in_range() {
        for t in tyres() {
            let fz = t.fz0;
            let mut mx: f64 = 0.0;
            let mut my: f64 = 0.0;
            for i in 0..2000 {
                let s = i as f64 * 0.0005;
                mx = mx.max(t.steady(fz, s, 0.0, 0.0).fx / fz);
                my = my.max(t.steady(fz, 0.0, s, 0.0).fy / fz);
            }
            assert!((1.30..=1.45).contains(&mx), "peak mu_x {mx}");
            assert!((1.30..=1.45).contains(&my), "peak mu_y {my}");
            let (kp, ap) = t.peak_slips(fz);
            assert!((0.05..0.2).contains(&kp), "peak slip ratio {kp}");
            assert!((3f64.to_radians()..12f64.to_radians()).contains(&ap), "peak slip angle {ap}");
        }
    }

    #[test]
    fn progressive_fall_off_and_rear_bias() {
        for t in tyres() {
            let fz = t.fz0;
            let px = (1..2000).map(|i| t.steady(fz, i as f64 * 0.0005, 0.0, 0.0).fx).fold(0.0, f64::max);
            let py = (1..2000).map(|i| t.steady(fz, 0.0, i as f64 * 0.0005, 0.0).fy).fold(0.0, f64::max);
            let slide_x = t.steady(fz, 1.0, 0.0, 0.0).fx / px;
            assert!((0.85..=0.92).contains(&slide_x), "mu_x(kappa=1)/peak {slide_x}");
            let y30 = t.steady(fz, 0.0, 30f64.to_radians(), 0.0).fy / py;
            let y90 = t.steady(fz, 0.0, 89f64.to_radians(), 0.0).fy / py;
            assert!((0.82..=0.92).contains(&y30), "mu_y(30 deg)/peak {y30}");
            assert!((0.70..=0.85).contains(&y90), "mu_y(90 deg)/peak {y90}");
        }
        let (f, r) = { let p = roadster(); (p.tyre_front, p.tyre_rear) };
        for fz in [800.0, 1600.0, 2600.0] {
            assert!(r.cornering_stiffness(fz) > 1.1 * f.cornering_stiffness(fz));
            let peak = |t: &TyreParams| (1..1000).map(|i| t.steady(fz, 0.0, i as f64 * 0.0005, 0.0).fy).fold(0.0, f64::max);
            assert!(peak(&r) > 1.01 * peak(&f), "rear peak Fy not above front at {fz} N");
        }
    }

    #[test]
    fn combined_slip_stays_within_friction_ellipse() {
        for t in tyres() {
            for fz in [600.0, t.fz0, 2500.0, 4000.0] {
                let mut dx: f64 = 0.0;
                let mut dy: f64 = 0.0;
                for i in 0..2000 {
                    let s = i as f64 * 0.0005;
                    dx = dx.max(t.steady(fz, s, 0.0, 0.0).fx);
                    dy = dy.max(t.steady(fz, 0.0, s, 0.0).fy);
                }
                let mut worst: f64 = 0.0;
                for i in -60..=60 {
                    for j in -60..=60 {
                        let k = i as f64 / 60.0;
                        let a = j as f64 / 60.0 * 0.6;
                        let s = t.steady(fz, k, a, 0.0);
                        worst = worst.max(((s.fx / dx).powi(2) + (s.fy / dy).powi(2)).sqrt());
                    }
                }
                assert!(worst <= 1.05, "combined slip exceeds ellipse: {worst} at fz {fz}");
            }
        }
    }

    #[test]
    fn transient_relaxes_to_steady_state() {
        let t = roadster().tyre_front;
        let fz = t.fz0;
        let (vx, vsx, vsy) = (20.0, -0.6, 0.8);
        let mut i = TyreInput { fz, vx, vsx, vsy, gamma: 0.0, ex: 0.0, ey: 0.0, mu: 1.0, slide: Slide::Falls };
        let dt = 1e-4;
        for _ in 0..20000 {
            let o = t.transient(&i);
            i.ex += o.dex * dt;
            i.ey += o.dey * dt;
        }
        let o = t.transient(&i);
        let vref = vx + t.v_low;
        let s = t.steady(fz, -vsx / vref, (-vsy / vref).atan(), 0.0);
        assert!((o.fx - s.fx).abs() < 1e-6 * s.fx.abs().max(1.0));
        assert!((o.fy - s.fy).abs() < 1e-6 * s.fy.abs().max(1.0));
    }

    #[test]
    fn standstill_is_a_damped_spring_not_a_stiff_system() {
        // A 160 kg corner mass resting on a tyre at zero speed, displaced sideways, must
        // come back to rest without drifting.
        let t = roadster().tyre_front;
        let m = 160.0;
        let (mut x, mut v) = (0.0, 0.05);
        let mut e = 0.0;
        let dt = 1e-3;
        for _ in 0..5000 {
            let o = t.transient(&TyreInput { fz: 1600.0, vx: 0.0, vsx: 0.0, vsy: v, gamma: 0.0, ex: 0.0, ey: e, mu: 1.0, slide: Slide::Falls });
            e += o.dey * dt;
            v += o.fy / m * dt;
            x += v * dt;
        }
        assert!(v.abs() < 1e-6, "still moving {v}");
        assert!(x.abs() < 5e-3, "drifted {x}");
    }
}

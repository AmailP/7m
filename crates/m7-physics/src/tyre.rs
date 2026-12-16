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

use std::f64::consts::FRAC_PI_2;

/// Tyre parameters (per axle).
#[derive(Clone, Debug)]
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
    /// estimates (semi-slick 0.10, road radial 0.30, mud-and-snow 0.60). What they do:
    /// the largest shear on the dry sand is 0.36, 0.40 and 0.45 of the load (the
    /// mud-and-snow 15 % above the road radial, 27 % above the semi-slick). Sanity
    /// bounds, none on our soils: on snow, groove width and groove angle moved a treaded
    /// tyre's traction by 3-11 % (measured 0.80 against 0.89 kN for narrow and wide
    /// grooves; 0.92-0.94 kN for straight, V and reverse-V grooves; Wong, Theory of
    /// Ground Vehicles, Tables 2.8 and 2.9, after its reference 2.71, where the book's
    /// prediction fell 25-35 % short of the measurements); on sand, lug and block
    /// treads pulled harder than smooth and rib treads from about 18 % slip (Shinone et
    /// al., Eng. Agric. Environ. Food 3 (2010) 61-66, figures only, no values read).
    /// So pattern details within one kind of tread move traction by about a tenth, and
    /// smooth against block treads by more, by how much unmeasured here: the 15-27 %
    /// spread is at the upper end of that and is flagged as an estimate.
    pub tread_soil: f64,
}

impl TyreParams {
    /// Road-legal track-day semi-slick, 185/55R13 (front).
    pub fn front() -> TyreParams {
        TyreParams {
            radius: 0.270,
            k_radial: 200e3,
            c_radial: 250.0,
            fz0: 1600.0,
            cx: 1.35,
            mux: 1.38,
            mux_load: -0.12,
            ex: -0.10,
            kx: 28.0,
            kx_load: -0.10,
            cy: 1.55,
            muy: 1.36,
            muy_load: -0.134,
            ey: 0.20,
            ky1: 28.2,
            ky2: 1.7,
            camber_thrust: 0.80,
            muy_camber: 3.0,
            rbx1: 18.0,
            rbx2: 9.8,
            rcx1: 1.0,
            rby1: 9.5,
            rby2: 11.5,
            rcy1: 1.0,
            trail0: 0.035,
            trail_b: 8.0,
            rolling_resistance: 0.013,
            carcass_kx: 330e3,
            carcass_ky: 85e3,
            carcass_dx: 1500.0,
            carcass_dy: 700.0,
            v_low: 0.01,
            width: 0.185,
            // A semi-slick: a few shallow grooves, about 10 % void (track-day semi-slicks
            // 5-15 %; estimate); the rest slides rubber on soil.
            tread_soil: 0.10,
        }
    }

    /// Same semi-slick, 215/55R13 (rear): wider, higher nominal load and cornering stiffness.
    pub fn rear() -> TyreParams {
        TyreParams {
            fz0: 2100.0,
            ky1: 31.0,
            muy: 1.38,
            mux: 1.40,
            kx: 29.0,
            trail0: 0.038,
            carcass_kx: 380e3,
            carcass_ky: 100e3,
            carcass_dx: 1700.0,
            carcass_dy: 800.0,
            width: 0.215,
            ..TyreParams::front()
        }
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

    /// Pure longitudinal force and Fx/κ (secant ratio) at slip ratio κ.
    fn fx0(&self, fz: f64, kappa: f64, mu: f64) -> (f64, f64) {
        let d = self.mu_x(fz) * fz * mu;
        let k = self.slip_stiffness(fz);
        let b = k / (self.cx * d);
        let bk = b * kappa;
        let f = d * (self.cx * (bk - self.ex * (bk - bk.atan())).atan()).sin();
        let ratio = if kappa.abs() < 1e-9 { k } else { f / kappa };
        (f, ratio)
    }

    /// Pure lateral force from slip (without camber shift), and its secant ratio Fy/tanα.
    fn fy0(&self, fz: f64, alpha: f64, gamma: f64, mu: f64) -> (f64, f64) {
        let d = self.mu_y(fz, gamma) * fz * mu;
        let k = self.cornering_stiffness(fz);
        let b = k / (self.cy * d);
        let ba = b * alpha;
        let f = d * (self.cy * (ba - self.ey * (ba - ba.atan())).atan()).sin();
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
        if fz <= 0.0 {
            return Steady::default();
        }
        let (fx0, rx0) = self.fx0(fz, kappa, mu);
        let (fy0, ry0) = self.fy0(fz, alpha, gamma, mu);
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
        let k = arg_max(&|k| self.fx0(fz, k, 1.0).0, 0.5);
        let a = arg_max(&|a| self.fy0(fz, a, 0.0, 1.0).0, 0.5);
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

impl TyreParams {
    /// Evaluate forces and deflection rates.
    pub fn transient(&self, i: &TyreInput) -> TyreOutput {
        let vref = i.vx.abs() + self.v_low;
        let kappa = -i.vsx / vref;
        let sy = -i.vsy / vref;
        let alpha = sy.atan();
        let s = self.steady_mu(i.fz, kappa, alpha, i.gamma, i.mu);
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
    /// soil's shear (`soil`), at most `cohesion + friction × fz` [N], built up with the
    /// resultant slip (slip velocity over the larger of travel and rim speed) along a contact of length `length` [m] with the
    /// soil's shear deformation modulus `k_shear` [m] (Janosi and Hanamoto), opposing the
    /// slip velocity. The carcass in series is the same as on asphalt. No camber thrust
    /// on soil (left out); the aligning moment keeps the tarmac pneumatic trail
    /// (assumption, flagged).
    pub fn transient_soil(&self, i: &TyreInput, cohesion: f64, friction: f64, length: f64, k_shear: f64) -> TyreOutput {
        let vref = i.vx.abs() + self.v_low;
        let kappa = -i.vsx / vref;
        let alpha = (-i.vsy / vref).atan();
        let h = if i.fz > 0.0 { (cohesion + friction * i.fz).max(0.0) } else { 0.0 };
        // Shear displacement per unit length along the contact: slip velocity over the
        // larger of the travel and the rim speed (the book's i = (ω r − v) / ω r for a
        // spinning wheel, the skid for a sliding one; bounded by about 1).
        let denom = i.vx.abs().max((i.vx - i.vsx).abs()) + self.v_low;
        let s = (i.vsx * i.vsx + i.vsy * i.vsy).sqrt() / denom;
        // Secant ratio F / s (the same for both directions: the force opposes the slip).
        let ratio = if length <= 0.0 {
            0.0
        } else if s < 1e-9 {
            h * length / (2.0 * k_shear)
        } else {
            h * crate::soil::shear_fraction(s, length, k_shear) / s
        };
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

    fn tyres() -> [TyreParams; 2] {
        [TyreParams::front(), TyreParams::rear()]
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
        let (f, r) = (TyreParams::front(), TyreParams::rear());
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
        let t = TyreParams::front();
        let fz = t.fz0;
        let (vx, vsx, vsy) = (20.0, -0.6, 0.8);
        let mut i = TyreInput { fz, vx, vsx, vsy, gamma: 0.0, ex: 0.0, ey: 0.0, mu: 1.0 };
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
        let t = TyreParams::front();
        let m = 160.0;
        let (mut x, mut v) = (0.0, 0.05);
        let mut e = 0.0;
        let dt = 1e-3;
        for _ in 0..5000 {
            let o = t.transient(&TyreInput { fz: 1600.0, vx: 0.0, vsx: 0.0, vsy: v, gamma: 0.0, ex: 0.0, ey: e, mu: 1.0 });
            e += o.dey * dt;
            v += o.fy / m * dt;
            x += v * dt;
        }
        assert!(v.abs() < 1e-6, "still moving {v}");
        assert!(x.abs() < 5e-3, "drifted {x}");
    }
}

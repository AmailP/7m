//! A tyre on ground that gives way (see [`crate::terrain::Soil`]): how far it sinks, what
//! the soil pushes back with, the resistance of the rut it cuts, and how much the soil
//! can carry in shear. Shared by every car; the differences between cars come only from
//! their tyres' size and rate, their wheel loads and their tread.
//!
//! The model (classical terramechanics after Bekker and Wong; formulas below):
//!
//! - **Pressure and sinkage.** Bekker's law p = k z^n with k = k_c / b + k_phi, b the
//!   tread width.
//! - **A flexible tyre.** The undeformed tyre circle reaches `pen` below the soil's
//!   surface. The tyre flattens by δ (its radial spring, `k_radial`), leaving a flat of
//!   half-length a = √(2 r δ − δ²) at sinkage z = pen − δ; ahead of it the undeformed
//!   circle meets the soil up to the surface (the arc of a rolling wheel's entry; the
//!   rear of the rut is left behind, as in Bekker's rigid wheel). The soil carries
//!   b (2 a p(z) + ∫ p dx over the arc), the tyre k_radial δ; δ is solved so that the
//!   two are equal. A tyre much stiffer than the soil stays round and sinks like
//!   Bekker's rigid wheel (rigid mode); on firm soil it flattens and the flat's pressure
//!   holds the sinkage (Wong's elastic mode). The mode follows from the two stiffnesses,
//!   with no switch. A soft layer of finite depth over firm ground (`Soil::depth`)
//!   lets the flat sink no deeper than the layer; beyond, the tyre deflects against the
//!   firm bottom. The tyre's ground pressure is what its rate and contact give, so no
//!   separate inflation pressure is needed (the pressure is in the rate).
//! - **Slip sinkage.** A wheel that spins digs: the sinkage at slip i is the static one
//!   times (1 + i) / (1 − 0.5 i) (Lyasko's slip-sinkage relation; i from 0 to 1, up to
//!   four times the static sinkage), applied to the pressure law as k (z / f)^n: the
//!   soil under a slipping tread reaches a pressure f times deeper. That gives a
//!   flattened tyre's sinkage the full factor but a tyre that stays round only
//!   f^(n / (n + 1/2)) of it (at full spin 2.6 times on the dry sand, 1.5 in mud,
//!   instead of 4): a miss against the published relation, kept because the factor is
//!   applied at once (no memory), so a wheel pulling away from rest is at full slip
//!   for its first turn and would otherwise be dug in to the floor before the soil's
//!   shear can build up (with the full factor no car pulled away on the sandy loam, the
//!   4x4 included, against its steady-state figures of 21 %).
//! - **Motion resistance.** Compaction b k z^(n+1) / (n + 1) (the horizontal component
//!   of the soil pressure on the entry arc and flat edge, Bekker), plus bulldozing of the
//!   soil pushed ahead of the sunk tyre, b (0.67 c z K_pc + 0.5 z² γ K_pγ) with
//!   K_pc = (N_c − tan φ) cos² φ, K_pγ = (2 N_γ / tan φ + 1) cos² φ (Bekker's bulldozing
//!   resistance as given by Wong), the bearing-capacity factors N_q = e^(π tan φ)
//!   tan²(45° + φ/2), N_c = (N_q − 1) cot φ (Prandtl and Reissner) and N_γ = 2 (N_q + 1)
//!   tan φ (Vesić): closed forms put in place of the Terzaghi factors Bekker used (which
//!   differ by 10-25 % at 30-38°; substitution, flagged). Applied at every sinkage,
//!   whereas the book treats bulldozing as mattering once the sinkage is large
//!   (assumption, flagged).
//! - **Shear.** The soil carries at most H = A f c + F_z (f tan φ + (1 − f) tan δ_i)
//!   over the contact area A = b L (L the contact length): a share f of the contact
//!   (the tread factor of the tyre, `TyreParams::tread_soil`) shears soil on soil in the
//!   grooves and between the blocks, the rest slides rubber on soil with an interface
//!   friction angle δ_i = 2/3 φ and no adhesion (the usual estimate for a smooth
//!   interface against granular soil; estimate). Janosi and Hanamoto's build-up of shear
//!   with displacement, integrated along a contact of length L at slip s (shear
//!   displacement j = s x at distance x from the front of the contact; s from the slip
//!   velocity over the larger of the travel and the rim speed, so a spinning wheel's
//!   longitudinal slip is (ω r − v) / ω r as in the book; one K for both directions,
//!   where the book allows a separate lateral one: simplification), gives the force
//!   H (1 − K / (s L) (1 − e^(−s L / K))): no peak, a smooth rise to H; the slope at
//!   zero slip is H L / (2 K).
//!
//! What is left out (limits, see docs/design.md): the soil has no memory (stateless:
//! nothing is remembered, so a rut is not there on the next pass, a wheel that stops
//! sinking comes back up the same curve, and the plastic work of sinking is not lost
//! but stored; the dissipation is in the compaction and bulldozing resistance of a
//! rolling wheel); the side walls of the rut and the lateral bulldozing of a wheel
//! slipping sideways; the lugs' thrust below the tread; camber thrust on soil; the
//! vertical part of the shear stresses; the soil's dependence on speed.

use crate::terrain::Soil;

/// Gauss-Legendre nodes and weights on [0, 1] (4 points).
const GL_X: [f64; 4] = [0.069_431_844_202_973_7, 0.330_009_478_207_571_9, 0.669_990_521_792_428_1, 0.930_568_155_797_026_3];
const GL_W: [f64; 4] = [0.173_927_422_568_726_9, 0.326_072_577_431_273_1, 0.326_072_577_431_273_1, 0.173_927_422_568_726_9];

/// Lyasko's slip-sinkage factor: the sinkage at slip `i` over the sinkage without slip,
/// (1 + i) / (1 − 0.5 i), i clamped to 0..1.
pub fn slip_sinkage_factor(i: f64) -> f64 {
    let i = i.clamp(0.0, 1.0);
    (1.0 + i) / (1.0 - 0.5 * i)
}

/// Janosi and Hanamoto's shear build-up integrated over a contact: the fraction of the
/// full shear strength carried at slip `s` along a contact of length `l` with shear
/// deformation modulus `k`: 1 − (1 − e^(−u)) / u, u = s l / k.
pub fn shear_fraction(s: f64, l: f64, k: f64) -> f64 {
    let u = s.abs() * l / k;
    if u < 1e-4 {
        // Series: u/2 − u²/6.
        u * (0.5 - u / 6.0)
    } else {
        1.0 - (1.0 - (-u).exp()) / u
    }
}

/// Bearing-capacity factors (N_c, N_γ) at friction angle `phi` [rad]: N_q = e^(π tan φ)
/// tan²(45° + φ/2), N_c = (N_q − 1) cot φ (→ π + 2 as φ → 0), N_γ = 2 (N_q + 1) tan φ.
fn bearing_factors(phi: f64) -> (f64, f64) {
    let t = phi.tan();
    if t < 1e-6 {
        return (std::f64::consts::PI + 2.0, 0.0);
    }
    let nq = (std::f64::consts::PI * t).exp() * (std::f64::consts::FRAC_PI_4 + 0.5 * phi).tan().powi(2);
    ((nq - 1.0) / t, 2.0 * (nq + 1.0) * t)
}

/// One wheel on soil.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoilWheel {
    /// Normal force of the soil on the tyre [N].
    pub fz: f64,
    /// Tyre deflection [m] (its flat's depth into the undeformed circle).
    pub deflection: f64,
    /// Sinkage of the flat below the soil's surface [m].
    pub sinkage: f64,
    /// Contact length, flat plus entry arc [m].
    pub length: f64,
    /// Compaction and bulldozing resistance [N] (opposes rolling).
    pub resistance: f64,
    /// Largest shear force the contact carries: `cohesion` + `friction` × normal force
    /// [N, -] (cohesive part of the void share, and the blended friction coefficient).
    pub cohesion: f64,
    pub friction: f64,
}

/// The tyre as the soil sees it.
#[derive(Clone, Copy, Debug)]
pub struct SoilTyre {
    /// Unloaded radius [m], tread width [m], radial rate [N/m].
    pub radius: f64,
    pub width: f64,
    pub k_radial: f64,
    /// Share of the contact that shears soil on soil (`TyreParams::tread_soil`).
    pub tread: f64,
}

/// Soil pressure law with the slip-sinkage factor folded in: p = k z^n.
#[derive(Clone, Copy)]
struct Law {
    k: f64,
    n: f64,
}

impl Law {
    #[inline]
    fn p(&self, z: f64) -> f64 {
        if z <= 0.0 {
            0.0
        } else {
            self.k * z.powf(self.n)
        }
    }
}

/// Vertical soil force on a tyre whose undeformed circle reaches `pen` below the surface
/// and whose flat is `d` above the circle's lowest point; with the flat's half-length.
fn soil_force(law: &Law, r: f64, b: f64, pen: f64, d: f64) -> (f64, f64) {
    let d = d.clamp(0.0, pen);
    let a = (2.0 * r * d - d * d).max(0.0).sqrt();
    let pen_c = pen.min(r);
    let xe = (2.0 * r * pen_c - pen_c * pen_c).max(0.0).sqrt().max(a);
    let flat = 2.0 * a * law.p(pen - d);
    // Entry arc from the flat's front edge to the surface: x = xe − (xe − a) s².
    let span = xe - a;
    let mut arc = 0.0;
    if span > 0.0 {
        for i in 0..4 {
            let s = GL_X[i];
            let x = xe - span * s * s;
            let z = pen - r + (r * r - x * x).max(0.0).sqrt();
            arc += GL_W[i] * law.p(z) * 2.0 * span * s;
        }
    }
    (b * (flat + arc), a)
}

/// The tyre `t` on soil `soil` with its undeformed circle `pen` below the soil's
/// surface [m], at longitudinal slip `slip` (0..1, for the slip sinkage). Stateless and
/// allocation-free.
pub fn wheel_on_soil(soil: &Soil, t: &SoilTyre, pen: f64, slip: f64) -> SoilWheel {
    if pen <= 0.0 {
        return SoilWheel::default();
    }
    let (r, b) = (t.radius, t.width);
    let f = slip_sinkage_factor(slip);
    // The soil under a slipping tread reaches the same pressure f times deeper:
    // p = k (z / f)^n. A flattened tyre, whose flat's pressure sets the sinkage, then
    // sinks f times deeper; a rigid wheel at a given load only f^(n / (n + 1/2)) times
    // (its load goes as k z^(n+1/2)), less than Lyasko's factor: a miss, see the header.
    let law = Law { k: (soil.k_c / b + soil.k_phi) * f.powf(-soil.n), n: soil.n };
    // k_radial d = soil force: residual increases from −S(0) at d = 0 to k pen at d = pen.
    let res = |d: f64| t.k_radial * d - soil_force(&law, r, b, pen, d).0;
    // A soft layer over firm ground: the flat sinks no deeper than the layer, the tyre
    // deflects against the firm bottom beyond it.
    let d_min = (pen - soil.depth).max(0.0);
    let (mut lo, mut hi) = (d_min, pen);
    let (mut flo, mut fhi) = (res(lo), res(hi));
    let mut d = if flo >= 0.0 { d_min } else { pen };
    if flo < 0.0 && fhi > 0.0 {
        // Illinois regula falsi.
        let mut side = 0;
        for _ in 0..40 {
            d = (lo * fhi - hi * flo) / (fhi - flo);
            let fd = res(d);
            if fd.abs() <= 1e-9 * t.k_radial * pen || hi - lo < 1e-12 {
                break;
            }
            if fd < 0.0 {
                lo = d;
                flo = fd;
                if side == -1 {
                    fhi *= 0.5;
                }
                side = -1;
            } else {
                hi = d;
                fhi = fd;
                if side == 1 {
                    flo *= 0.5;
                }
                side = 1;
            }
        }
    }
    let (fs, a) = soil_force(&law, r, b, pen, d);
    // On the firm bottom the tyre's force exceeds the soil's: the bottom takes the rest.
    let fz = if d > d_min { fs } else { fs.max(t.k_radial * d) };
    let z = (pen - d).max(0.0);
    let pen_c = pen.min(r);
    let xe = (2.0 * r * pen_c - pen_c * pen_c).max(0.0).sqrt().max(a);
    let length = xe + a;
    let n = soil.n;
    let compaction = b * law.k * z.powf(n + 1.0) / (n + 1.0);
    let (nc, ng) = bearing_factors(soil.phi);
    let (tp, c2) = (soil.phi.tan(), soil.phi.cos().powi(2));
    let kpc = (nc - tp) * c2;
    // (φ → 0: N_γ / tan φ → 2 (N_q + 1) = 4, so K_pγ → 9.)
    let kpg = if tp > 1e-6 { (2.0 * ng / tp + 1.0) * c2 } else { 9.0 };
    let bulldozing = b * (0.67 * soil.c * z * kpc + 0.5 * z * z * soil.unit_weight * kpg);
    let ti = (2.0 / 3.0 * soil.phi).tan();
    SoilWheel {
        fz,
        deflection: d,
        sinkage: z,
        length,
        resistance: compaction + bulldozing,
        cohesion: t.tread * soil.c * b * length,
        friction: t.tread * tp + (1.0 - t.tread) * ti,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::SoilKind;

    /// Bekker's closed-form rigid-wheel load at sinkage z: (3 − n) / 3 · b k √D z^(n+½).
    fn bekker_load(s: &Soil, r: f64, b: f64, z: f64) -> f64 {
        (3.0 - s.n) / 3.0 * (s.k_c + b * s.k_phi) * (2.0 * r).sqrt() * z.powf(s.n + 0.5)
    }

    #[test]
    fn rigid_wheel_matches_bekker_at_small_sinkage() {
        // A very stiff tyre is a rigid wheel. Its 4-point quadrature against a fine
        // midpoint sum of the same arc integral (within 0.5 %), and against Bekker's
        // closed form, which expands the arc for z ≪ D and so reads up to about 8 % high
        // at z = D / 20 (within 10 % up to there).
        let t = SoilTyre { radius: 0.3, width: 0.15, k_radial: 1e12, tread: 0.5 };
        for kind in SoilKind::ALL {
            let s = kind.soil();
            let k = s.k_c / t.width + s.k_phi;
            for z in [0.005, 0.01, 0.02, 0.03] {
                let w = wheel_on_soil(&s, &t, z, 0.0);
                let xe = (2.0 * t.radius * z - z * z).sqrt();
                let m = 20_000;
                let fine: f64 = (0..m)
                    .map(|i| {
                        let x = (i as f64 + 0.5) / m as f64 * xe;
                        k * (z - t.radius + (t.radius * t.radius - x * x).sqrt()).max(0.0).powf(s.n)
                    })
                    .sum::<f64>()
                    * xe
                    / m as f64
                    * t.width;
                assert!((w.fz / fine - 1.0).abs() < 0.005, "{}: z {z}: {} vs {}", kind.name(), w.fz, fine);
                let bk = bekker_load(&s, t.radius, t.width, z);
                assert!((w.fz / bk - 1.0).abs() < 0.10, "{}: z {z}: {} vs Bekker {}", kind.name(), w.fz, bk);
                assert!(w.deflection < 1e-6);
                // Compaction resistance is Bekker's b k z^(n+1) / (n+1) exactly.
                let rc = t.width * k * z.powf(s.n + 1.0) / (s.n + 1.0);
                assert!(w.resistance >= rc * (1.0 - 1e-9));
            }
        }
    }

    #[test]
    fn soft_tyre_flattens_and_holds_its_sinkage() {
        // On firm soil a soft tyre flattens (elastic mode): more load deflects it more
        // while the sinkage rises much less than a rigid wheel's.
        let s = SoilKind::WetSand.soil();
        let soft = SoilTyre { radius: 0.28, width: 0.115, k_radial: 120e3, tread: 0.5 };
        let rigid = SoilTyre { k_radial: 1e12, ..soft };
        let at = |t: &SoilTyre, w: f64| {
            let (mut lo, mut hi) = (0.0, 0.25);
            for _ in 0..80 {
                let m = 0.5 * (lo + hi);
                if wheel_on_soil(&s, t, m, 0.0).fz < w {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            wheel_on_soil(&s, t, lo, 0.0)
        };
        let (s1, s2) = (at(&soft, 1500.0), at(&soft, 3000.0));
        let (r1, r2) = (at(&rigid, 1500.0), at(&rigid, 3000.0));
        assert!(s2.deflection > 1.8 * s1.deflection);
        assert!(s2.sinkage / s1.sinkage < r2.sinkage / r1.sinkage);
        assert!(s1.sinkage < r1.sinkage);
    }

    #[test]
    fn slip_sinkage_as_applied() {
        // At a given load, a rigid wheel at slip i sinks f^(n / (n + 1/2)) times as deep
        // as without slip, f = (1 + i) / (1 − 0.5 i) (Lyasko's factor, applied to the
        // pressure law; see the header: less than the factor itself, a known miss);
        // within 8 % (the exact circle departs from the small-sinkage form when deep).
        let t = SoilTyre { radius: 0.3, width: 0.15, k_radial: 1e12, tread: 0.5 };
        for kind in SoilKind::ALL {
            let s = kind.soil();
            let depth = |slip: f64| {
                let (mut lo, mut hi) = (0.0, 0.29);
                for _ in 0..80 {
                    let m = 0.5 * (lo + hi);
                    if wheel_on_soil(&s, &t, m, slip).fz < 800.0 {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                lo
            };
            let z0 = depth(0.0);
            for i in [0.3, 1.0] {
                let r = depth(i) / z0;
                let want = slip_sinkage_factor(i).powf(s.n / (s.n + 0.5));
                assert!((r / want - 1.0).abs() < 0.08 || depth(i) > 0.28, "{}: slip {i}: ratio {r} against {want}", kind.name());
            }
        }
    }

    #[test]
    fn shear_builds_up_without_a_peak() {
        let mut last = 0.0;
        for i in 1..200 {
            let f = shear_fraction(i as f64 * 0.01, 0.2, 0.02);
            assert!(f > last && f < 1.0);
            last = f;
        }
        assert!((shear_fraction(1e-6, 0.2, 0.02) / 1e-6 - 0.2 / 0.04).abs() < 1e-3);
        assert!((slip_sinkage_factor(1.0) - 4.0).abs() < 1e-12);
    }
}

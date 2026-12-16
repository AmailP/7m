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
//! - **Plastic soil.** The soil keeps what is pressed into it. Each wheel carries its
//!   rut (the deepest compression of the soil under its flat, `rut`) as state of the
//!   car, so the ground itself remembers nothing between passes. Deeper than the rut the
//!   soil is pressed on its virgin curve; shallower it unloads and reloads along Wong's
//!   repetitive-loading relation (Theory of Ground Vehicles, section 2.4.3 and Table
//!   2.5): a straight line p = p_u − k_u (z_u − z) of slope k_u = k_0 + A_u z_u, p_u the
//!   virgin pressure at the rut's depth z_u, applied evenly over the contact area,
//!   entry arc included (simplification). The form: the page as transcribed for this
//!   work reads p = p_u − (k_0 + A_u (z_u − z))(z_u − z), a curve that leaves z_u with
//!   slope k_0 (zero for LETE sand); the review of He, Sandu et al. (J. Terramechanics
//!   2019) describes Wong's unloading-reloading as a straight line of slope k_u from
//!   (z_u, p_u), and k_u = k_0 + A_u z_u is that line. The straight line is used; to be
//!   checked against the printed page (FLAGGED). With the transcribed form the soils
//!   would give back far more (dry sand 26 % instead of 3 %, sandy loam 85 %). Never above the virgin curve at the same sinkage (bound added
//!   here, so a load-unload cycle never gives back more than it took). How much comes
//!   back depends on the soil and the rut's depth, a 3 kN wheel unloaded (`soil` tests):
//!   the dry sand 3 %, the wet loam 12 %, the sandy loam 46 %, the clayey soil 69 %, the
//!   firm wet sand in its millimetre-deep ruts all of it: little rebound only where the
//!   rut is centimetres deep, since A_u z_u is small in a shallow rut. Rolling on, the wheel meets fresh
//!   soil: the rut follows the present compression over one contact length of travel
//!   (`Car::step`). The rut is measured below the dug-out ground (below), so it is
//!   reread when that changes (simplification).
//! - **Slip sinkage.** A wheel that spins digs: at drive slip i the sinkage is the
//!   compression the load needs times f = (1 + i) / (1 − 0.5 i) (Lyasko, J.
//!   Terramechanics 47 (2010) 21-31; i from 0 to 1, up to four times). Applied as soil
//!   carried away from under the tread (`dug`, state of the car per wheel): the ground
//!   under the wheel is lowered by dug, the load is carried by the compression below
//!   it, and dug grows towards (f − 1) times that compression as the tread slips over
//!   the soil: a shear plate's sinkage grows continually with its shear displacement
//!   (Wong, Theory of Ground Vehicles, p. 150), so it builds with slip travel, one
//!   contact length of it per e-fold (rate: assumption; Baek et al., Appl. Sci. 10
//!   (2020) 3175, Eq. 7, measured a track's slip sinkage level off within about 3 cm of
//!   shear displacement in silty sand, faster still) and falls back
//!   as the wheel rolls on out of its hole (one contact length of travel), climbing the
//!   hole's front wall: a resistance F_z dug / L that pays for the lift.
//! - **Motion resistance.** Compaction b k z^(n+1) / (n + 1): the horizontal component
//!   of the soil's pressure on the entry arc (Bekker), over the whole sinkage (the
//!   compression plus the dug-out ground: the front meets undisturbed soil to that
//!   depth, so slip sinkage raises the resistance, as in Lyasko's account). The soil's pressure on the tyre
//!   is radial, so this is a force through the wheel centre against the travel, not a
//!   moment on the spin. No longitudinal bulldozing: for a pneumatic tyre Senatore and
//!   Sandu (J. Terramechanics 2011, "Off-road tire modeling and the multi-pass effect")
//!   and the AS2TM / Harnisch tyre model (as the Altair soft-soil tyre documentation
//!   describes it) put bulldozing only on the tyre's side, against lateral sliding, and
//!   get the longitudinal resistance from the normal stress alone; followed here. The
//!   lateral bulldozing is left out (limit).
//! - **Shear.** τ = (c + σ tan φ)(1 − e^(−j / K)) (Janosi and Hanamoto; Wong, Theory of
//!   Ground Vehicles, p. 145, Eq. 2.56: K is the displacement at which the tangent at
//!   the origin reaches τ_max, a third of the displacement at 95 % of it; the book gives
//!   this no-peak form as the one observed for loose sand, saturated clay and most
//!   disturbed soils). Over the contact area A = b L (L the contact length) the soil
//!   carries at most H = A f c + F_z (f tan φ + (1 − f) tan δ_i): a share f of the
//!   contact (the tread factor of the tyre, `TyreParams::tread_soil`) shears soil on soil
//!   in the grooves and between the blocks, the rest slides rubber on soil with an
//!   interface friction angle δ_i = 2/3 φ and no adhesion (the usual estimate for a
//!   smooth interface against granular soil; estimate). Integrated along the contact at
//!   slip s, with shear displacement j = s x at distance x from the front of the contact
//!   (s from the slip velocity over the larger of the travel and the rim speed, so a
//!   spinning wheel's longitudinal slip is (ω r − v) / ω r as in the book; one K for
//!   both directions, where the book allows a separate lateral one: simplification):
//!   H (1 − K / (s L) (1 − e^(−s L / K))), a smooth rise to H, slope H L / (2 K) at zero
//!   slip. Each wheel builds its shear from nothing: a soil element sheared, unloaded and
//!   loaded again needs fresh shear displacement, as in its virgin state (Wong p. 150,
//!   Fig. 2.50, dry sand), so a rear wheel in the front one's track carries no shear over.

//! What is left out (limits, see docs/design.md): soils whose shear curve has a hump
//! (a peak, then a lower residual: firm, undisturbed soils and organic terrain, Wong
//! pp. 145-150) are given the no-peak form; the rut is the wheel's own (a second
//! pass over the same ground finds it fresh; the wheels behind do not follow the front
//! ones' ruts); the side walls of the rut and the lateral bulldozing of a wheel slipping
//! sideways; the lugs' thrust below the tread; camber thrust on soil; the vertical part
//! of the shear stresses; the soil's dependence on speed.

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

/// One wheel on soil.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoilWheel {
    /// Normal force of the soil on the tyre [N].
    pub fz: f64,
    /// Tyre deflection [m] (its flat's depth into the undeformed circle).
    pub deflection: f64,
    /// Sinkage of the flat below the soil's undisturbed surface [m] (compression plus
    /// the ground dug out).
    pub sinkage: f64,
    /// Compression of the soil under the flat [m] (what carries the load).
    pub compression: f64,
    /// Contact length, flat plus entry arc [m].
    pub length: f64,
    /// Compaction resistance [N] (opposes rolling).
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

/// Soil pressure law: p = k z^n.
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
/// undisturbed surface [m], over its own rut `rut` (deepest compression so far, [m]) in
/// ground dug out by `dug` [m] (see the module notes). Allocation-free.
pub fn wheel_on_soil(soil: &Soil, t: &SoilTyre, pen: f64, rut: f64, dug: f64) -> SoilWheel {
    let pen_s = pen - dug.max(0.0);
    if pen_s <= 0.0 {
        return SoilWheel::default();
    }
    let (r, b) = (t.radius, t.width);
    let law = Law { k: soil.k_c / b + soil.k_phi, n: soil.n };
    let rut = rut.max(0.0);
    // The soil's force at tyre flat d: virgin below the rut, the unloading line above.
    let force = |d: f64| -> (f64, f64) {
        let z = pen_s - d;
        if z >= rut || rut <= 0.0 {
            return soil_force(&law, r, b, pen_s, d);
        }
        let (fv, a) = soil_force(&law, r, b, rut + d, d);
        let pc = (rut + d).min(r);
        let len = (2.0 * r * pc - pc * pc).max(0.0).sqrt().max(a) + a;
        // Wong's unloading line (Theory of Ground Vehicles, section 2.4.3): straight, of
        // slope k_u = k_0 + A_u z_u, over the contact area b × len (see the module notes
        // on the form).
        let u = rut - z;
        let ku = (soil.unload_k0 + soil.unload_a * rut) * b * len;
        // Never above the virgin curve at the same sinkage: where the published line is
        // softer than that (shallow ruts) the soil gives back no more than it took.
        let virgin = soil_force(&law, r, b, pen_s, d).0;
        ((fv - ku * u).min(virgin).max(0.0), a)
    };
    // k_radial d = soil force: residual increases from −S(0) at d = 0 to k pen at d = pen.
    let res = |d: f64| t.k_radial * d - force(d).0;
    // A soft layer over firm ground: the flat sinks no deeper than the layer, the tyre
    // deflects against the firm bottom beyond it.
    let d_min = (pen_s - (soil.depth - dug.max(0.0)).max(0.0)).max(0.0);
    let (mut lo, mut hi) = (d_min, pen_s);
    let (mut flo, mut fhi) = (res(lo), res(hi));
    let mut d = if flo >= 0.0 { d_min } else { pen_s };
    if flo < 0.0 && fhi > 0.0 {
        // Illinois regula falsi.
        let mut side = 0;
        for _ in 0..40 {
            d = (lo * fhi - hi * flo) / (fhi - flo);
            let fd = res(d);
            if fd.abs() <= 1e-9 * t.k_radial * pen_s || hi - lo < 1e-12 {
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
    let (fs, a) = force(d);
    // On the firm bottom the tyre's force exceeds the soil's: the bottom takes the rest.
    let fz = if d > d_min { fs } else { fs.max(t.k_radial * d) };
    let z = (pen_s - d).max(0.0);
    // Contact: the flat and the entry arc up to the undisturbed surface (through the
    // dug-out depth too: the front wall of the hole is soil the tread shears).
    let pen_c = pen.min(r);
    let xe = (2.0 * r * pen_c - pen_c * pen_c).max(0.0).sqrt().max(a);
    let length = xe + a;
    let n = soil.n;
    // Over the whole sinkage: the tyre's front meets undisturbed soil from the bottom of
    // the dug-out hole up to the surface.
    let zt = z + dug.max(0.0);
    let compaction = b * law.k * zt.powf(n + 1.0) / (n + 1.0);
    let tp = soil.phi.tan();
    let ti = (2.0 / 3.0 * soil.phi).tan();
    SoilWheel {
        fz,
        deflection: d,
        sinkage: z + dug.max(0.0),
        compression: z,
        length,
        resistance: compaction,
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
                let w = wheel_on_soil(&s, &t, z, 0.0, 0.0);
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
                assert!((w.resistance / rc - 1.0).abs() < 1e-3);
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
                if wheel_on_soil(&s, t, m, 0.0, 0.0).fz < w {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            wheel_on_soil(&s, t, lo, 0.0, 0.0)
        };
        let (s1, s2) = (at(&soft, 1500.0), at(&soft, 3000.0));
        let (r1, r2) = (at(&rigid, 1500.0), at(&rigid, 3000.0));
        assert!(s2.deflection > 1.8 * s1.deflection);
        assert!(s2.sinkage / s1.sinkage < r2.sinkage / r1.sinkage);
        assert!(s1.sinkage < r1.sinkage);
    }

    #[test]
    fn the_soil_keeps_what_is_pressed_into_it() {
        // A wheel pressed to 3 kN on its virgin curve, then lifted: the soil unloads along
        // the stiff repetitive-loading line, so the load is gone within a small part of
        // the sinkage (little rebound); pressed again to the rut it carries the virgin
        // load again (continuous), deeper it follows the virgin curve.
        let t = SoilTyre { radius: 0.3, width: 0.15, k_radial: 200e3, tread: 0.5 };
        for kind in SoilKind::ALL {
            let s = kind.soil();
            let (mut lo, mut hi) = (0.0, 0.29);
            for _ in 0..80 {
                let m = 0.5 * (lo + hi);
                if wheel_on_soil(&s, &t, m, 0.0, 0.0).fz < 3000.0 {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            let v = wheel_on_soil(&s, &t, lo, 0.0, 0.0);
            let rut = v.compression;
            let again = wheel_on_soil(&s, &t, lo, rut, 0.0);
            assert!((again.fz / v.fz - 1.0).abs() < 1e-6, "{}: {} vs {}", kind.name(), again.fz, v.fz);
            // Unloaded from the rut: the work the soil gives back is at most what it
            // took on the way down (rigid tyre: the soil alone).
            let rt = SoilTyre { k_radial: 1e12, ..t };
            let vr = |pen: f64, rut: f64| wheel_on_soil(&s, &rt, pen, rut, 0.0).fz;
            let m = 400;
            let (mut took, mut gave) = (0.0, 0.0);
            for i in 0..m {
                let z = (i as f64 + 0.5) / m as f64 * rut;
                took += vr(z, 0.0) * rut / m as f64;
                gave += vr(z, rut) * rut / m as f64;
            }
            println!("{}: rut {:.1} mm, the soil gives back {:.0} % of the work", kind.name(), rut * 1e3, gave / took * 100.0);
            assert!(gave <= took * (1.0 + 1e-9), "{}: {gave} vs {took}", kind.name());
            // Dug out: the same penetration over ground lowered by `dug` carries less.
            assert!(wheel_on_soil(&s, &t, lo, 0.0, 0.5 * rut).fz < v.fz);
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

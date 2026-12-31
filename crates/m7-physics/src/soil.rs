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
//!   repetitive-loading relation: unloading and reloading approximated by one straight
//!   line, p = p_u − k_u (z_u − z) (Theory of Ground Vehicles, Eq. 2.54; Fig. 2.40 shows
//!   a sandy terrain's line nearly vertical, little rebound; reloading past z_u goes on
//!   along the virgin curve), p_u the virgin pressure at the rut's depth z_u, with
//!   k_u the average slope of the line, which depends on the sinkage where unloading
//!   begins (p. 143; a vertical line is no rebound), k_u = k_0 + A_u z_u (Eq. 2.55,
//!   p. 144) with Table 2.5's k_0 and A_u; applied evenly over the contact
//!   area, entry arc included (simplification). Never above the virgin curve at the same sinkage (bound added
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
//!   the soil (a shear plate's sinkage grows continually with its shear displacement:
//!   Wong, Theory of Ground Vehicles, p. 150). How fast is held by what the soil can
//!   leave by: a layer `DIG_LAYER` thick (a shear band, estimate) dragged out of the
//!   back of the contact at half the slip speed (`dig_rate`). That bound sets the rate
//!   whenever more than 2.5 mm is left to dig, so nearly always: a wheel spinning at
//!   10 m/s over a 25 cm contact digs down at most 10 cm/s, and digging 15 cm takes
//!   about 15 m of slip travel (60 contact lengths). The dig speed this gives is checked
//!   against no measurement (UNVERIFIED). Within the last 2.5 mm the depth closes in
//!   over one contact length of slip per e-fold (assumption). The same layer is taken
//!   under every tread (simplification: a slick digs as fast as a block tread, though
//!   its rubber slides over the soil beyond about one K of shear). It falls back as the wheel
//!   rolls on out of its hole (one contact length of travel), climbing the hole's front
//!   wall: a resistance F_z dug / L that pays for the lift. The dug-out ground is part of
//!   the car's integrated state, so the ground under a wheel moves smoothly within each
//!   step (no jump between steps).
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
//! - **Speed.** A rolling tyre throws the soil it meets aside, which takes a stress
//!   λ ρ v_n² on its front on top of the quasi-static one, v_n the speed at which the
//!   surface moves into the soil (Agarwal, Karsai, Goldman and Kamrin, "Surprising
//!   simplicity in the modeling of dynamic granular intrusion", Science Advances 7 (2021),
//!   Eq. 5): v sin θ on the entry arc, along the radius. Its horizontal part is drag, its
//!   vertical part carries load, so a fast tyre rides higher and its drag stops rising with
//!   v². Only for dry sand (`Soil::thrown`). λ = 1 is the paper's own for wheels
//!   (in poppy seeds; its other shapes were fitted with 1.1, 1.4 and 2.8): ASSUMED to hold for a
//!   tyre in sand. The density: `SoilKind::soil`. Published tests of car tyres in dry sand
//!   5, 13 and 18 cm deep at 2-18 m/s show that course, rising until the tyre planes, then
//!   level or falling (Coutermarsh, J. Terramechanics 44 (2007) 275-291, read in others'
//!   summaries: the values are not compared). Left out: the front wall of a hole the wheel has dug,
//!   the wheel's own up and down speed,
//!   a tyre pushed sideways, and the paper's second correction, the surface falling away
//!   round a fast spinning wheel.
//! - **Shear.** τ = (c + σ tan φ)(1 − e^(−j / K)) (Janosi and Hanamoto; Wong, Theory of
//!   Ground Vehicles, p. 145, Eq. 2.56: K is the displacement at which the tangent at
//!   the origin reaches τ_max, a third of the displacement at 95 % of it; the book gives
//!   this no-peak form as the one observed for loose sand, saturated clay and most
//!   disturbed soils). Over the contact area A = b L (L the contact length), the
//!   pressure σ even over it: a share f of the contact (the tread factor of the tyre,
//!   `TyreParams::tread_soil`) shears soil on soil in the grooves and between the
//!   blocks, up to τ_s = c + σ tan φ; the rest is rubber on soil, an interface of
//!   friction angle δ_i and no adhesion, whose strength τ_i = σ tan δ_i is less than the
//!   soil's: tan δ_i = 0.95 tan φ, measured with rubber on sandy loam (`RUBBER_ON_LOAM`).
//!   Under the rubber the shear goes through the weaker of the two surfaces: the rubber
//!   holds to the soil while the soil beneath deforms along its own
//!   curve, τ_s (1 − e^(−j/K)), until that reaches τ_i, at j = −K ln(1 − τ_i / τ_s), and
//!   slides at τ_i beyond (the rubber's own shear compliance is the carcass's, in series;
//!   assumption: no slip at the interface below τ_i). Integrated along the contact at
//!   slip s, with shear displacement j = s x at distance x from the front of the contact
//!   (s from the slip velocity over the larger of the travel and the rim speed, so a
//!   spinning wheel's longitudinal slip is (ω r − v) / ω r as in the book; one K for
//!   both directions, where the book allows a separate lateral one: simplification):
//!   soil on soil H_s (1 − K / (s L) (1 − e^(−s L / K))), H_s = τ_s A, and the rubber in
//!   closed form (`SoilShear::force`); both rise smoothly, with the slope H_s L / (2 K)
//!   at zero slip. Without cohesion the rubber reaches its strength at 3.0 K of
//!   displacement (τ_i / τ_s = 0.95). Each wheel builds its shear from nothing: a soil
//!   element sheared, unloaded and loaded again needs fresh shear displacement, as in its virgin state (Wong p. 150,
//!   Fig. 2.50, dry sand), so a rear wheel in the front one's track carries no shear over.

//! What is left out (limits, see docs/design.md): soils whose shear curve has a hump
//! (a peak, then a lower residual: firm, undisturbed soils and organic terrain, Wong
//! pp. 145-150) are given the no-peak form; the rut is the wheel's own (a second
//! pass over the same ground finds it fresh; the wheels behind do not follow the front
//! ones' ruts); the side walls of the rut and the lateral bulldozing of a wheel slipping
//! sideways; the lugs' thrust below the tread; camber thrust on soil; the vertical part
//! of the shear stresses; the soil's own strength changing with speed.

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

/// λ of the soil thrown aside (the paper's for wheels, see the module notes, "Speed").
const THROWN_LAMBDA: f64 = 1.0;

/// Thickness of the layer of soil a slipping tread drags out from under itself [m]: a
/// shear band, in granular soil about 10-20 grain diameters thick (Roscoe, Géotechnique
/// 20 (1970), about 10; Mühlhaus and Vardoulakis, Géotechnique 37 (1987), about 16), 5 mm
/// for a medium sand of grains 0.25-0.5 mm (estimate). Taken for every soil and every
/// tread: a free value for the loams, the clay and the mud (in fine-grained soils the
/// band of grains is thinner and the soil the grooves and the rubber carry off takes
/// its place, by how much unmeasured).
pub const DIG_LAYER: f64 = 0.005;

/// Rate of change of the ground dug out under a wheel [m/s] (see the module notes): from
/// `dug` towards `target` over one contact length `length` of the tread's slip over the
/// soil `v_slip` while it grows, but no faster than the soil can leave: the layer
/// `DIG_LAYER` dragged at half the slip speed (a linear velocity profile across it) out
/// of the back of a contact `length` long; back over one contact length of the travel
/// `v_roll` while the wheel rolls out of its hole.
pub fn dig_rate(dug: f64, target: f64, v_slip: f64, v_roll: f64, length: f64) -> f64 {
    if length <= 0.0 {
        0.0
    } else if target > dug {
        ((target - dug) * v_slip / length).min(DIG_LAYER * 0.5 * v_slip / length)
    } else {
        (target - dug) * v_roll / length
    }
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

/// tan δ_i over tan φ of rubber sliding on soil, δ_i the interface's friction angle. Measured on
/// sandy loam: T. Yu's thesis (University of Pretoria, 2006), chapter 6, a smooth rubber track
/// element and a steel shear grouser pulled over the same three fields, at 7.8, 13.3 and 21 %
/// water. Rubber on soil (Table 6.4) δ = 33, 36 and 32°; the soil itself (Table 6.3) φ = 38.5, 37
/// and 30°. The ratios of the tangents are 0.82, 0.96 and 1.08; this is their mean, rounded.
/// ASSUMED for the sands, the clay and the mud. The adhesion measured with it, 1.9 to 3.0 kPa, is
/// left out: 3 to 4 % of the interface's strength at 100 kPa, 6 to 8 % at 50 kPa.
pub const RUBBER_ON_LOAM: f64 = 0.95;

/// What the contact can carry in shear (see the module notes on shear): the tread
/// factor's share shears soil on soil, the rest is rubber on soil.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoilShear {
    /// The soil's cohesion over the whole contact, c b L [N].
    pub cohesion: f64,
    /// tan φ of the soil and tan δ_i of the rubber-soil interface [-].
    pub tan_phi: f64,
    pub tan_delta: f64,
    /// Share of the contact shearing soil on soil (`TyreParams::tread_soil`) [-].
    pub tread: f64,
    /// Contact length [m] and the soil's shear deformation modulus K [m].
    pub length: f64,
    pub k: f64,
}

impl SoilShear {
    /// Gross shear force [N] carried at normal force `fz` [N] and slip `s` (shear
    /// displacement s x at distance x from the front of the contact, the pressure even
    /// over it). Soil on soil: Janosi and Hanamoto's τ_s (1 − e^(−j/K)), τ_s = c + σ tan φ.
    /// Rubber on soil: the soil under the rubber deforms along that same curve until it
    /// carries the interface's strength τ_i = σ tan δ_i (less than τ_s), then the rubber
    /// slides on it at τ_i: the shear goes through the weaker of the two surfaces.
    pub fn force(&self, fz: f64, s: f64) -> f64 {
        if fz <= 0.0 || self.length <= 0.0 {
            return 0.0;
        }
        let hs = self.cohesion + fz * self.tan_phi;
        let hi = fz * self.tan_delta;
        let soil = shear_fraction(s, self.length, self.k);
        // r: the interface's strength over the soil's; the soil under the rubber
        // reaches it at j = −K ln(1 − r), a share ξ of the contact from its front.
        let r = (hi / hs.max(1e-12)).min(1.0);
        let u = s.abs() * self.length / self.k;
        let rubber = if r <= 0.0 {
            // No interface friction (φ = 0): the rubber carries nothing.
            0.0
        } else if r < 1.0 && u > -(1.0 - r).ln() {
            let xi = -(1.0 - r).ln() / u;
            hi * (1.0 - xi + xi / r - 1.0 / u)
        } else {
            hs * soil
        };
        self.tread * hs * soil + (1.0 - self.tread) * rubber
    }

    /// Force over slip, F / s [N]: at zero slip the slope of `force`, τ_s's
    /// H L / (2 K) for both shares (the rubber sticks to the soil there).
    pub fn secant(&self, fz: f64, s: f64) -> f64 {
        if fz <= 0.0 || self.length <= 0.0 {
            0.0
        } else if s < 1e-9 {
            (self.cohesion + fz * self.tan_phi) * self.length / (2.0 * self.k)
        } else {
            self.force(fz, s) / s
        }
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
    /// The contact's shear (see `SoilShear`).
    pub shear: SoilShear,
    /// Blended friction coefficient of the contact, tread factor × tan φ + the rest ×
    /// tan δ_i [-] (a tyre sliding on its side).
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
    /// Speed along the wheel's heading [m/s] (see the module notes, "Speed").
    pub speed: f64,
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

/// What the soil thrown aside does to a tyre whose undeformed circle reaches `pen` below the
/// surface and whose flat is `d` above the circle's lowest point (see the module notes,
/// "Speed"): the load it carries and its drag [N], for `q` = λ ρ v² [Pa]. The stress q sin²θ
/// along the radius at θ from the vertical, sin θ = x / r, over the entry arc, in closed form.
fn thrown(q: f64, r: f64, b: f64, pen: f64, d: f64) -> (f64, f64) {
    let pen = pen.min(r);
    let d = d.clamp(0.0, pen);
    let x3 = |h: f64| (2.0 * r * h - h * h).max(0.0).powf(1.5);
    let up = |h: f64| h * h / r - h * h * h / (3.0 * r * r);
    (b * q * (x3(pen) - x3(d)) / (3.0 * r * r), b * q * (up(pen) - up(d)))
}

/// The tyre `t` on soil `soil` with its undeformed circle `pen` below the soil's
/// undisturbed surface [m], over its own rut `rut` (deepest compression so far, [m]) in
/// ground dug out by `dug` [m] (see the module notes). Allocation-free.
pub fn wheel_on_soil(soil: &Soil, t: &SoilTyre, pen: f64, rut: f64, dug: f64) -> SoilWheel {
    wheel_on_soil_near(soil, t, pen, rut, dug, f64::NAN)
}

/// As `wheel_on_soil`, the tyre's deflection searched first near `guess` [m] (the last
/// one found for this wheel; NaN for none): the same answer within the solver's
/// tolerance where the deflection is unique (checked in the tests), in fewer
/// evaluations.
pub fn wheel_on_soil_near(soil: &Soil, t: &SoilTyre, pen: f64, rut: f64, dug: f64, guess: f64) -> SoilWheel {
    let pen_s = pen - dug.max(0.0);
    if pen_s <= 0.0 {
        return SoilWheel::default();
    }
    let (r, b) = (t.radius, t.width);
    let law = Law { k: soil.k_c / b + soil.k_phi, n: soil.n };
    let rut = rut.max(0.0);
    let q = THROWN_LAMBDA * soil.thrown * t.speed * t.speed;
    // The soil's force at tyre flat d: virgin below the rut, the unloading line above.
    let still = |d: f64| -> (f64, f64) {
        let z = pen_s - d;
        if z >= rut || rut <= 0.0 {
            return soil_force(&law, r, b, pen_s, d);
        }
        let (fv, a) = soil_force(&law, r, b, rut + d, d);
        let pc = (rut + d).min(r);
        let len = (2.0 * r * pc - pc * pc).max(0.0).sqrt().max(a) + a;
        // Wong's unloading line (Theory of Ground Vehicles, Eq. 2.54): straight, of slope
        // k_u = k_0 + A_u z_u (Eq. 2.55), over the contact area b × len.
        let u = rut - z;
        let ku = (soil.unload_k0 + soil.unload_a * rut) * b * len;
        // Never above the virgin curve at the same sinkage: where the published line is
        // softer than that (shallow ruts) the soil gives back no more than it took.
        let virgin = soil_force(&law, r, b, pen_s, d).0;
        ((fv - ku * u).min(virgin).max(0.0), a)
    };
    // With what the soil thrown aside carries.
    let force = |d: f64| -> (f64, f64) {
        let (f, a) = still(d);
        if q > 0.0 { (f + thrown(q, r, b, pen_s, d).0, a) } else { (f, a) }
    };
    // k_radial d = soil force: residual increases from −S(0) at d = 0 to k pen at d = pen.
    let res = |d: f64| t.k_radial * d - force(d).0;
    // A soft layer over firm ground: the flat sinks no deeper than the layer, the tyre
    // deflects against the firm bottom beyond it.
    let d_min = (pen_s - (soil.depth - dug.max(0.0)).max(0.0)).max(0.0);
    // Solved to 1e-7 of the tyre's force at the full penetration (about a millinewton).
    let tol = 1e-7 * t.k_radial * pen_s;
    let (mut lo, mut hi) = (d_min, pen_s);
    let mut bracket = None;
    // The lower end first, as the cold search does: where the soil carries nothing there
    // (or the firm bottom holds the tyre) that is the answer, whatever the guess.
    let f_min = res(lo);
    if f_min < 0.0 && guess > lo && guess < hi {
        // Near the last answer: a bracket on the side the residual points to, as wide as
        // the residual over the tyre's rate (a first try: away from small deflections the
        // residual rises at least that fast), eight times wider if that misses.
        let fg = res(guess);
        if fg.abs() <= tol {
            bracket = Some((guess, guess, fg, fg));
        } else {
            let mut w = (fg.abs() / t.k_radial).max(1e-7);
            for _ in 0..2 {
                let (a, b) = if fg < 0.0 { (guess, (guess + w).min(hi)) } else { ((guess - w).max(lo), guess) };
                let (fa, fb) = if fg < 0.0 { (fg, res(b)) } else { (if a == lo { f_min } else { res(a) }, fg) };
                if fa < 0.0 && fb > 0.0 {
                    bracket = Some((a, b, fa, fb));
                    break;
                }
                w *= 8.0;
            }
        }
    }
    let (mut flo, mut fhi);
    match bracket {
        Some((a, b, fa, fb)) => {
            (lo, hi, flo, fhi) = (a, b, fa, fb);
        }
        None => {
            (flo, fhi) = (f_min, res(hi));
        }
    }
    let mut d = if flo >= 0.0 { lo } else { hi };
    if lo == hi {
        d = lo;
    } else if flo < 0.0 && fhi > 0.0 {
        // Illinois regula falsi.
        let mut side = 0;
        for _ in 0..40 {
            d = (lo * fhi - hi * flo) / (fhi - flo);
            let fd = res(d);
            if fd.abs() <= tol || hi - lo < 1e-12 {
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
    let ti = RUBBER_ON_LOAM * tp;
    SoilWheel {
        fz,
        deflection: d,
        sinkage: z + dug.max(0.0),
        compression: z,
        length,
        resistance: compaction + if q > 0.0 { thrown(q, r, b, pen_s, d).1 } else { 0.0 },
        shear: SoilShear { cohesion: soil.c * b * length, tan_phi: tp, tan_delta: ti, tread: t.tread, length, k: soil.k_shear },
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
        let t = SoilTyre { radius: 0.3, width: 0.15, k_radial: 1e12, tread: 0.5, speed: 0.0 };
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
    fn sand_thrown_aside_drags_and_carries() {
        // Closed forms against a fine sum over the arc; none at rest or on other soils; more
        // speed, more drag, and less sinkage once it carries the wheel.
        let (r, b, pen, d, q) = (0.28, 0.115, 0.06, 0.012, 3e4);
        let (fz, fx) = thrown(q, r, b, pen, d);
        let (x0, x1) = ((2.0 * r * d - d * d).sqrt(), (2.0 * r * pen - pen * pen).sqrt());
        let (m, mut sz, mut sx) = (20_000, 0.0, 0.0);
        for i in 0..m {
            let x = x0 + (x1 - x0) * (i as f64 + 0.5) / m as f64;
            let dz = b * q * (x / r).powi(2) * (x1 - x0) / m as f64;
            sz += dz;
            sx += dz * x / (r * r - x * x).sqrt();
        }
        assert!((fz / sz - 1.0).abs() < 1e-6 && (fx / sx - 1.0).abs() < 1e-6, "{fz} {sz} {fx} {sx}");
        let at = |k: SoilKind, v: f64| {
            let t = SoilTyre { radius: r, width: b, k_radial: 118e3, tread: 0.6, speed: v };
            let s = k.soil().with_depth(0.05);
            let (mut lo, mut hi) = (0.0, 0.25);
            for _ in 0..80 {
                let m = 0.5 * (lo + hi);
                if wheel_on_soil(&s, &t, m, 0.0, 0.0).fz < 2000.0 {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            wheel_on_soil(&s, &t, hi, 0.0, 0.0)
        };
        let w: Vec<_> = [0.0, 3.0, 8.0, 17.0, 28.0].map(|v| at(SoilKind::DrySand, v)).into();
        assert!(w.windows(2).all(|p| p[1].resistance > p[0].resistance && p[1].compression <= p[0].compression + 1e-9));
        assert!(w[4].resistance < 0.6 * 2000.0, "{}", w[4].resistance);
        assert_eq!(at(SoilKind::SandyLoam, 17.0), at(SoilKind::SandyLoam, 0.0));
    }

    #[test]
    fn soft_tyre_flattens_and_holds_its_sinkage() {
        // On firm soil a soft tyre flattens (elastic mode): more load deflects it more
        // while the sinkage rises much less than a rigid wheel's.
        let s = SoilKind::WetSand.soil();
        let soft = SoilTyre { radius: 0.28, width: 0.115, k_radial: 120e3, tread: 0.5, speed: 0.0 };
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
        let t = SoilTyre { radius: 0.3, width: 0.15, k_radial: 200e3, tread: 0.5, speed: 0.0 };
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
    fn rubber_shear_goes_through_the_weaker_surface() {
        // The contact's shear against slip: rises with slip, slope H_s L / (2 K) at zero
        // slip for any tread share, continuous where the rubber starts to slide, and
        // tends to f H_s + (1 − f) F_z tan δ_i. A slick (f = 0) on the dry sand: the
        // rubber's full strength at j = −K ln(1 − τ_i / τ_s), three K without cohesion.
        for kind in SoilKind::ALL {
            let s = kind.soil();
            for tread in [0.0, 0.3, 1.0] {
                let sh =
                    SoilShear { cohesion: s.c * 0.2 * 0.25, tan_phi: s.phi.tan(), tan_delta: RUBBER_ON_LOAM * s.phi.tan(), tread, length: 0.25, k: s.k_shear };
                let fz = 3000.0;
                let hs = sh.cohesion + fz * sh.tan_phi;
                let slope = sh.secant(fz, 0.0);
                assert!((slope / (hs * sh.length / (2.0 * sh.k)) - 1.0).abs() < 1e-12);
                assert!((sh.force(fz, 1e-6) / 1e-6 / slope - 1.0).abs() < 1e-3, "{}: slope", kind.name());
                let mut last = 0.0;
                for i in 1..4000 {
                    let f = sh.force(fz, i as f64 * 1e-4);
                    assert!(f > last && f.is_finite(), "{} tread {tread}: not rising at {}", kind.name(), i as f64 * 1e-4);
                    // No step anywhere (the switch to sliding included): 1e-4 of slip
                    // moves the force by less than 1e-4 of the zero-slip slope's worth.
                    assert!(f - last <= slope * 1e-4 * (1.0 + 1e-9), "{} tread {tread}: jump at {}", kind.name(), i as f64 * 1e-4);
                    last = f;
                }
                let top = tread * hs + (1.0 - tread) * fz * sh.tan_delta;
                assert!((sh.force(fz, 1e3) / top - 1.0).abs() < 1e-3, "{}: limit", kind.name());
            }
        }
        assert!((-(1.0 - RUBBER_ON_LOAM).ln() - 3.0).abs() < 0.05);
    }

    #[test]
    fn rubber_holds_what_was_measured() {
        // The mean of the three fields' tan δ / tan φ (`RUBBER_ON_LOAM`).
        let fields = [(33.0f64, 38.5f64), (36.0, 37.0), (32.0, 30.0)];
        let mean = fields.iter().map(|(d, phi)| d.to_radians().tan() / phi.to_radians().tan()).sum::<f64>() / 3.0;
        assert!((mean - RUBBER_ON_LOAM).abs() < 0.005, "{mean}");
    }

    #[test]
    fn the_warm_start_finds_the_cold_answer() {
        // From a good guess, a poor one, none, and a guess on the firm bottom: the same
        // deflection within the solver's tolerance, on fresh soil, in a rut (unloading
        // line), over dug-out ground and on a shallow layer over firm ground.
        let t = SoilTyre { radius: 0.29, width: 0.17, k_radial: 180e3, tread: 0.3, speed: 0.0 };
        for kind in SoilKind::ALL {
            for depth in [f64::INFINITY, 0.02] {
                let s = kind.soil().with_depth(depth);
                for pen in [0.002, 0.01, 0.04, 0.08] {
                    for (rut, dug) in [(0.0, 0.0), (0.6 * pen, 0.0), (pen, 0.0), (0.3 * pen, 0.2 * pen)] {
                        let cold = wheel_on_soil(&s, &t, pen, rut, dug);
                        for g in [cold.deflection, 0.5 * cold.deflection, 1.5 * cold.deflection + 1e-4, 1e-9, 0.99 * pen, f64::NAN] {
                            let warm = wheel_on_soil_near(&s, &t, pen, rut, dug, g);
                            let tol = 1e-6 * t.k_radial * pen + 1e-6;
                            assert!(
                                (warm.fz - cold.fz).abs() <= tol && (warm.deflection - cold.deflection).abs() * t.k_radial <= tol,
                                "{} depth {depth} pen {pen} rut {rut} dug {dug} guess {g}: {} vs {}",
                                kind.name(),
                                warm.deflection,
                                cold.deflection
                            );
                        }
                    }
                }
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

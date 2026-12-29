//! Springs from their steel: the rates of coils, leaves, torsion leaves, round bars and
//! thin-walled channels from their sizes. The car files give the rates, with the sizes they
//! were worked out from in a comment; the cars' tests work them out again with these.

/// Shear and Young's modulus of (spring) steel [Pa].
pub const G_STEEL: f64 = 79.3e9;
pub const E_STEEL: f64 = 206.0e9;

/// Rate of a helical compression spring, G d⁴ / (8 D³ n), D the mean coil diameter
/// [N/m].
pub fn coil_rate(wire: f64, outside: f64, active: f64) -> f64 {
    let d_mean = outside - wire;
    G_STEEL * wire.powi(4) / (8.0 * d_mean.powi(3) * active)
}

/// Vertical rate of a semi-elliptic leaf spring at its seat, loaded at the centre and
/// simply supported at its eyes, leaves graduated (equal stress): 8 E n b t³ / (3 L³),
/// L the effective length (the clamp's two thirds are ineffective) [N/m].
pub fn leaf_rate(length: f64, width: f64, count: f64, thickness: f64, clamp: f64) -> f64 {
    let l = length - 2.0 / 3.0 * clamp;
    8.0 * E_STEEL * count * width * thickness.powi(3) / (3.0 * l.powi(3))
}

/// Rates of a leaf on two simple supports `±c` with its eyes at `±(c + a)` [N/m]: the
/// heave rate at each eye and the coupling between the eyes (see `axle::TransverseLeaf`).
///
/// Overhang (graduated, equal stress), tip load F: δ₁ = 6 F a³ / (E n b t³). Between the
/// supports the full pack (I = n b t³ / 12) carries the moment F a: in heave a uniform
/// moment, slope at the support F a c / (E I), so δ₂ = 12 F a² c / (E n b t³); in roll an
/// S-bend, slope F a c / (3 E I), δ₂ = 4 F a² c / (E n b t³). Heave rate k_h = E n b t³ /
/// (6 a³ + 12 a² c), roll rate k_r = E n b t³ / (6 a³ + 4 a² c), coupling (k_r − k_h) / 2.
pub fn leaf_rates(n: f64, b: f64, t: f64, a: f64, c: f64) -> (f64, f64) {
    let s = E_STEEL * n * b * t.powi(3);
    let k_h = s / (6.0 * a.powi(3) + 12.0 * a * a * c);
    let k_r = s / (6.0 * a.powi(3) + 4.0 * a * a * c);
    (k_h, 0.5 * (k_r - k_h))
}

/// Equivalent pivot of the leaf's eye path (heave), as a fraction of the way from the
/// support to the eye. The eye's path shortens by ∫ w′²/2 over the overhang: for the
/// cantilever part δ₁ (uniform section) 3 δ₁² / (5 a), for the support's rotation δ₂
/// δ₂² / (2 a), cross term δ₁ δ₂ / a. With r = δ₁ / (δ₁ + δ₂) the arc radius is
/// a / (1 + 0.2 r²) (5 a / 6 for a pure cantilever, a for a pure rotation). r from the
/// heave deflections above (uniform section for the path shape: the graduated leaves'
/// slightly different curvature is a few per cent of an already small correction).
pub fn leaf_pivot_fraction(a: f64, c: f64) -> f64 {
    let r = (6.0 * a.powi(3)) / (6.0 * a.powi(3) + 12.0 * a * a * c);
    1.0 - 1.0 / (1.0 + 0.2 * r * r)
}

/// Torsion rate of a pack of `n` thin rectangular leaves `b` × `t`, length `l`, each
/// twisting on its own (no friction between them) [Nm/rad]: n G β b t³ / l, β = (1 −
/// 0.63 t/b) / 3 (the thin-rectangle torsion constant).
pub fn leaf_pack_rate(n: f64, b: f64, t: f64, l: f64) -> f64 {
    n * G_STEEL * (1.0 - 0.63 * t / b) / 3.0 * b * t.powi(3) / l
}

/// Largest shear stress in a leaf [Pa] with the pack twisted by `theta` [rad]: G t θ / l.
pub fn leaf_shear(t: f64, l: f64, theta: f64) -> f64 {
    G_STEEL * t * theta / l
}

/// Torsion rate of a solid round bar [Nm/rad]: G π d⁴ / (32 L).
pub fn bar_rate(d: f64, l: f64) -> f64 {
    G_STEEL * std::f64::consts::PI * d.powi(4) / (32.0 * l)
}

/// Shear centre offset of a channel from its web [m]: 3 b² / (h + 6 b).
pub fn channel_shear_centre(web: f64, flange: f64) -> f64 {
    3.0 * flange * flange / (web + 6.0 * flange)
}

/// Torsion rate [Nm/rad] of a thin-walled open channel of length `l` with both ends'
/// warping restrained (welded to the arms): St Venant G J / L raised by restrained
/// warping, K = G J / L / (1 − 2 tanh(λL/2) / (λL)), λ = √(G J / (E C_w)), J = Σ b t³ / 3,
/// C_w = t b³ h² (3 b + 2 h) / (12 (6 b + h)).
pub fn channel_torsion_rate(web: f64, flange: f64, wall: f64, l: f64) -> f64 {
    let j = (2.0 * flange + web) * wall.powi(3) / 3.0;
    let cw = wall * flange.powi(3) * web * web / 12.0 * (3.0 * flange + 2.0 * web) / (6.0 * flange + web);
    let gj = G_STEEL * j;
    let lam = (gj / (E_STEEL * cw)).sqrt();
    gj / l / (1.0 - 2.0 * (0.5 * lam * l).tanh() / (lam * l))
}

/// St Venant torsion rate of the open channel (free warping) [Nm/rad]: G J / L.
pub fn channel_st_venant_rate(web: f64, flange: f64, wall: f64, l: f64) -> f64 {
    G_STEEL * (2.0 * flange + web) * wall.powi(3) / 3.0 / l
}

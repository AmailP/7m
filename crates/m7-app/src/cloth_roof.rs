//! A cloth roof that opens, as code has it: the cloth, closed and as it slides back into its folds, its
//! underside, and the daylight that an open roof lets into the cabin. The rest of the car is drawn from
//! its file (`model_car`), and so is told here what the cloth is like: the surface it lies on, its
//! opening, its folds and its colours are figures on the file's `roof_fabric` (`model_extras::CLOTH`).
//!
//! `model_car::DrivenCar::spawn` asks for the cloth of a car whose file has a cabin under a
//! closed roof and one under an open roof (`cabin_closed`, `cabin_open`), and `car_view` slides
//! it as the roof option says (`cars::options::roof_open`, `car_view::update_sunroof`).
//!
//! All in the model's frame (ground, footprint centre; X forward, Y up, Z right).

use crate::meshes::MeshBuilder;
use crate::vehicles::shade;
use bevy::prelude::*;

/// A curve along the car: (x, value) knots from the tail forwards, joined by `curve`. (In the file one
/// list: x, value, x, value, ...)
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(try_from = "Vec<f32>")]
pub struct Knots(Vec<(f32, f32)>);

impl TryFrom<Vec<f32>> for Knots {
    type Error = String;

    fn try_from(v: Vec<f32>) -> Result<Knots, String> {
        let knots: Vec<(f32, f32)> = v.chunks_exact(2).map(|k| (k[0], k[1])).collect();
        let forwards = knots.windows(2).all(|k| k[0].0 < k[1].0);
        match v.len() % 2 == 0 && knots.len() >= 2 && forwards && v.iter().all(|v| v.is_finite()) {
            true => Ok(Knots(knots)),
            false => Err("a curve is two knots or more, each a place along the car and a value, from the tail forwards".into()),
        }
    }
}

/// A cloth roof's figures [m].
///
/// The roof it lies on is a row of sections along the car. Each goes from the roof's edge, `edge_half`
/// out and `glass` over the `sill`, up to the `crown` on the centre line, rounded as a superellipse of
/// exponent `round`; where the side glass has no height the edge is the sill, `sill_half` out.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClothRoof {
    pub crown: Knots,
    pub sill: Knots,
    pub glass: Knots,
    pub sill_half: Knots,
    pub edge_half: Knots,
    pub round: Knots,
    /// The opening's front and rear edges (x). Across, it runs between the roof's corners.
    pub opening: (f32, f32),
    /// The sections between the two at which the cloth bends, front to rear.
    pub stations: Vec<f32>,
    /// Where across the car the low roll behind the closed cloth has its corners, right to left or
    /// left to right.
    pub roll: Vec<f32>,
    /// And the folds.
    pub folds: Vec<f32>,
    /// The folds' middle (x), length and height, closed and folded right back.
    pub fold_x: (f32, f32),
    pub fold_length: (f32, f32),
    pub fold_height: (f32, f32),
    /// The cloth's colour and its lining's (sRGB).
    #[serde(deserialize_with = "opaque")]
    pub cloth: [f32; 4],
    #[serde(deserialize_with = "opaque")]
    pub lining: [f32; 4],
}

/// A colour without its opacity, which is whole.
fn opaque<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[f32; 4], D::Error> {
    let [r, g, b] = serde::Deserialize::deserialize(d)?;
    Ok([r, g, b, 1.0])
}

/// The points of a section, from the right roof edge over the crown to the left one, and those of them
/// that the opening spans (between the roof's corners).
const POINTS: usize = 9;
const CROWN: usize = 4;
const OPENING: std::ops::Range<usize> = 2..6;

/// The lining's depth under the roof's surface [m].
const LINING: f32 = 0.008;

/// How far behind the opening the closed cloth's roll and the folds rest on the roof [m].
const BEHIND: f32 = 0.02;

/// Monotone cubic (Fritsch-Carlson) through `knots` (x ascending), held at the ends.
pub fn curve(knots: &[(f32, f32)], x: f32) -> f32 {
    let n = knots.len();
    let x = x.clamp(knots[0].0, knots[n - 1].0);
    let i = knots.partition_point(|k| k.0 < x).clamp(1, n - 1) - 1;
    let h = |j: usize| knots[j + 1].0 - knots[j].0;
    let d = |j: usize| (knots[j + 1].1 - knots[j].1) / h(j);
    let m = |j: usize| {
        if j == 0 {
            d(0)
        } else if j == n - 1 {
            d(n - 2)
        } else {
            let (d0, d1) = (d(j - 1), d(j));
            if d0 * d1 <= 0.0 {
                0.0
            } else {
                let (w1, w2) = (2.0 * h(j) + h(j - 1), h(j) + 2.0 * h(j - 1));
                (w1 + w2) / (w1 / d0 + w2 / d1)
            }
        }
    };
    let t = (x - knots[i].0) / h(i);
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * knots[i].1
        + (t3 - 2.0 * t2 + t) * h(i) * m(i)
        + (-2.0 * t3 + 3.0 * t2) * knots[i + 1].1
        + (t3 - t2) * h(i) * m(i + 1)
}

/// A point of the roof moved in towards the cabin's middle.
fn inset(p: Vec3, d: f32) -> Vec3 {
    p + (Vec3::new(p.x, 0.75, 0.0) - p).normalize() * d
}

/// A bar of prisms along `pts`.
fn bar(b: &mut MeshBuilder, pts: &[Vec3], h: f32, colour: [f32; 4]) {
    b.colour = colour;
    for p in pts.windows(2) {
        b.prism(p[0], p[1], h);
    }
}

impl ClothRoof {
    /// What is wrong with the figures.
    pub fn check(&self) -> Result<(), String> {
        let (front, rear) = self.opening;
        if front - rear < 0.1 {
            return Err("the opening goes from its front edge back to its rear edge, 0.1 m or more".into());
        }
        let along = [&self.crown, &self.sill, &self.glass, &self.sill_half, &self.edge_half, &self.round];
        // (The normals at the edges look a centimetre further.)
        let covers = |k: &Knots| k.0[0].0 <= rear - BEHIND - 0.01 && k.0[k.0.len() - 1].0 >= front + 0.01;
        if !along.into_iter().all(covers) {
            return Err("every curve goes past the opening's edges, 3 cm behind and 1 cm ahead".into());
        }
        let positive = |k: &Knots| k.0.iter().all(|k| k.1 > 0.0);
        if ![&self.sill_half, &self.edge_half, &self.round].into_iter().all(positive) {
            return Err("the half widths and `round` are above 0".into());
        }
        if self.roll.len() < 2 || self.folds.len() < 2 {
            return Err("`roll` and `folds` have two corners or more".into());
        }
        let sizes = [self.fold_length, self.fold_height];
        if sizes.iter().any(|(closed, back)| !(*closed > 0.0 && *back > 0.0)) {
            return Err("the folds have a length and a height".into());
        }
        Ok(())
    }

    /// The roof's points at `x`, from the right roof edge over the crown to the left one.
    fn section(&self, x: f32) -> [Vec3; POINTS] {
        let at = |k: &Knots| curve(&k.0, x);
        let (crown, n) = (at(&self.crown), at(&self.round));
        let edge = at(&self.sill) + at(&self.glass).max(0.0);
        let sill_half = at(&self.sill_half);
        // (The roof's half width at its edge, in the steps and so to the last digit in which the city car's
        // whole shell had it.)
        let half = sill_half + (at(&self.edge_half) - sill_half);
        let mut r = [Vec3::new(x, crown, 0.0); POINTS];
        for (k, f) in [1.0f32, 0.93, 0.80, 0.45].into_iter().enumerate() {
            let (z, y) = match k {
                0 => (half, edge),
                _ => (half * f, edge + (crown - edge) * (1.0 - f.powf(n)).powf(1.0 / n)),
            };
            r[k] = Vec3::new(x, y, z);
            r[POINTS - 1 - k] = Vec3::new(x, y, -z);
        }
        r
    }

    /// Outward normals of the surface at the section's points at `x`, from the curves rather than from
    /// the facets (so the cloth shades as one taut skin whatever the mesh). The edges' own are not
    /// asked for.
    fn normals(&self, x: f32) -> [Vec3; POINTS] {
        let e = 0.01;
        let (r, ahead, behind) = (self.section(x), self.section(x + e), self.section(x - e));
        let mut n = [Vec3::Y; POINTS];
        for i in 1..POINTS - 1 {
            if let Some(v) = (ahead[i] - behind[i]).cross(r[i + 1] - r[i - 1]).try_normalize() {
                n[i] = v;
            }
        }
        n
    }

    /// A point on the top at lateral `z` (between the roof edges).
    pub fn top(&self, x: f32, z: f32) -> Vec3 {
        let r = self.section(x);
        let az = z.abs();
        for i in (0..CROWN).rev() {
            let (a, b) = (r[i + 1], r[i]);
            if az >= a.z && az <= b.z && b.z - a.z > 1e-5 {
                let t = (az - a.z) / (b.z - a.z);
                return Vec3::new(x, a.y + (b.y - a.y) * t, z);
            }
        }
        Vec3::new(x, r[0].y, z)
    }

    /// Where the cloth's front edge is with the roof `open` (0 closed, 1 folded right back).
    pub fn front(&self, open: f32) -> f32 {
        let (front, rear) = self.opening;
        front + (rear - front) * open.clamp(0.0, 1.0)
    }

    /// The stations of a strip of the roof from `front` back to the opening's rear edge.
    pub fn stations(&self, front: f32) -> Vec<f32> {
        let rear = self.opening.1;
        let mut xs = vec![front.max(rear)];
        xs.extend(self.stations.iter().copied().filter(|&x| x < front - 1e-3 && x > rear + 1e-3));
        if front > rear + 1e-3 {
            xs.push(rear);
        }
        xs
    }

    /// Give the last six corners of `b`, a quad of the cloth's, the surface's normals.
    fn on_the_surface(b: &mut MeshBuilder, corners: [(Vec3, Vec3); 4]) {
        for v in b.pos.len() - 6..b.pos.len() {
            let p = Vec3::from(b.pos[v]);
            if let Some(c) = corners.iter().find(|c| c.0 == p) {
                b.nor[v] = c.1.into();
            }
        }
    }

    /// The closed cloth: the panel over the opening, on the roof's surface with its normals,
    /// and the low roll at its rear edge. (Each strip from the edges in to the crown, right and left in
    /// turn, and each quad split along its shorter diagonal.)
    pub fn closed(&self) -> MeshBuilder {
        let mut b = MeshBuilder::new();
        let (front, rear) = self.opening;
        b.colour = self.cloth;
        for w in self.stations(front).windows(2) {
            let (r0, r1) = (self.section(w[0]), self.section(w[1]));
            let (g0, g1) = (self.normals(w[0]), self.normals(w[1]));
            for i in (OPENING.start..CROWN).flat_map(|i| [i, POINTS - 2 - i]) {
                let j = i + 1;
                let mid = 0.25 * (r0[i] + r0[j] + r1[i] + r1[j]);
                let inside = Some(mid - Vec3::Y * 0.1);
                if r0[i].distance(r1[j]) <= r0[j].distance(r1[i]) {
                    b.quad(r0[i], r0[j], r1[j], r1[i], inside);
                } else {
                    b.quad(r0[j], r1[j], r1[i], r0[i], inside);
                }
                Self::on_the_surface(&mut b, [(r0[i], g0[i]), (r0[j], g0[j]), (r1[i], g1[i]), (r1[j], g1[j])]);
            }
        }
        let roll: Vec<Vec3> = self.roll.iter().map(|&z| self.top(rear - BEHIND, z)).collect();
        bar(&mut b, &roll, 0.014, shade(self.cloth, 0.8));
        b
    }

    /// The cloth `open` (above 0, to 1): what is left of the panel lying on the roof's
    /// surface from its front edge (a stiff bar across) back to the opening's rear edge, and
    /// the cloth already folded, a stack of three folds across the rear edge that grows as the
    /// panel shortens. Fully open only the stack is left: thick, dark, as wide as the opening.
    pub fn moving(&self, open: f32) -> MeshBuilder {
        let open = open.clamp(0.0, 1.0);
        let mut b = MeshBuilder::new();
        // The panel: the shell's own surface and normals (as it is closed).
        let xs = self.stations(self.front(open));
        b.colour = self.cloth;
        for w in xs.windows(2) {
            let (r0, r1) = (self.section(w[0]), self.section(w[1]));
            let (g0, g1) = (self.normals(w[0]), self.normals(w[1]));
            for i in OPENING {
                let j = i + 1;
                let mid = 0.25 * (r0[i] + r0[j] + r1[j] + r1[i]);
                b.quad(r0[i], r0[j], r1[j], r1[i], Some(mid - Vec3::Y * 0.1));
                Self::on_the_surface(&mut b, [(r0[i], g0[i]), (r0[j], g0[j]), (r1[i], g1[i]), (r1[j], g1[j])]);
            }
        }
        // The bar along its front edge (it grows out of the cloth as the roof is unclipped).
        if xs.len() > 1 {
            let h = 0.011 * (open * 5.0).min(1.0);
            let r = self.section(xs[0]);
            let pts: Vec<Vec3> = (OPENING.start..=OPENING.end).map(|i| r[i] + Vec3::Y * 0.4 * h).collect();
            bar(&mut b, &pts, h, shade(self.cloth, 0.8));
        }
        // The folds: from the closed roof's low roll behind the opening to a stack resting on
        // the rear edge and standing over the opening's last tenth.
        let at = |(closed, back): (f32, f32)| closed + (back - closed) * open;
        let (len, height, xc) = (at(self.fold_length), at(self.fold_height), at(self.fold_x));
        let zs = &self.folds;
        let base: Vec<f32> = zs.iter().map(|&z| self.top(self.opening.1 - BEHIND, z).y + 0.001).collect();
        for k in 0..3 {
            let (y0, y1) = (height * k as f32 / 3.0, height * (k + 1) as f32 / 3.0);
            let hl = 0.5 * len * (1.0 - 0.08 * k as f32);
            let x = xc - 0.004 * k as f32;
            // (Each fold a soft pillow: its edges rounded off, a groove between it and the next.)
            let c = 0.36 * (y1 - y0);
            let section = [
                (-hl + c, y0),
                (hl - c, y0),
                (hl, y0 + c),
                (hl, y1 - c),
                (hl - c, y1),
                (-hl + c, y1),
                (-hl, y1 - c),
                (-hl, y0 + c),
            ];
            let at = |n: usize, s: usize| Vec3::new(x + section[s].0, base[n] + section[s].1, zs[n]);
            let core = |n: usize| Vec3::new(x, base[n] + 0.5 * (y0 + y1), zs[n]);
            b.colour = shade(self.cloth, [0.8, 1.0, 0.88][k]);
            for n in 0..zs.len() - 1 {
                let inside = 0.5 * (core(n) + core(n + 1));
                for s in 0..section.len() {
                    let t = (s + 1) % section.len();
                    b.quad(at(n, s), at(n, t), at(n + 1, t), at(n + 1, s), Some(inside));
                }
            }
            for n in [0, zs.len() - 1] {
                for s in 1..section.len() - 1 {
                    b.tri(at(n, 0), at(n, s), at(n, s + 1), Some(core(zs.len() / 2)));
                }
            }
        }
        b
    }

    /// The underside of the cloth while it moves (`open` above 0, below 1): the lining in the
    /// opening from the cloth's front edge back, facing down into the cabin.
    pub fn underside(&self, open: f32) -> MeshBuilder {
        let mut b = MeshBuilder::new();
        b.colour = self.lining;
        let roof = |x: f32| self.section(x).map(|p| inset(p, LINING));
        for w in self.stations(self.front(open)).windows(2) {
            let (r0, r1) = (roof(w[0]), roof(w[1]));
            for i in OPENING {
                let mid = 0.25 * (r0[i] + r0[i + 1] + r1[i + 1] + r1[i]);
                b.quad(r0[i], r0[i + 1], r1[i + 1], r1[i], Some(mid + Vec3::Y));
            }
        }
        let n = b.pos.len();
        crate::vehicles::smooth_normals(&mut b, 0..n, 60.0);
        b
    }
}

/// Daylight through the open roof on a part of the cabin (`sky_lit`; the cabin is drawn
/// unshadowed, so the sun is there already: this is the sky's share). A face whose corners differ
/// in colour keeps them: it has its light in it already.
pub fn daylight(roof: &ClothRoof, b: &mut MeshBuilder) {
    let plain = b.col.clone();
    sky_lit(roof, b);
    for (c, p) in b.col.chunks_mut(3).zip(plain.chunks(3)) {
        if p[0] != p[1] || p[0] != p[2] {
            c.copy_from_slice(p);
        }
    }
}

/// Daylight through the open roof, on a cabin mesh: each point is lifted by the share of
/// the sky it sees through the opening (the opening's form factor at the point, facing as
/// the surface does; nothing in the cabin shades anything else). The seats' tops, the
/// floor and the top of the dashboard gain most; what faces down or away gains nothing.
/// Black stays black (what is darker than 0.12 is the cabin's dull trim).
fn sky_lit(roof: &ClothRoof, b: &mut MeshBuilder) {
    let (front, rear) = roof.opening;
    let middle = 0f32.clamp(rear, front);
    // (The folded cloth stands over the opening's last tenth.)
    let rear = rear + 0.1 * (front - rear);
    let (nx, nz) = (6usize, 5usize);
    let half = roof.section(middle)[OPENING.start].z;
    let area = (front - rear) * 2.0 * half / (nx * nz) as f32;
    let samples: Vec<Vec3> = (0..nx * nz)
        .map(|k| {
            let x = front + (rear - front) * ((k / nz) as f32 + 0.5) / nx as f32;
            let z = half * (2.0 * ((k % nz) as f32 + 0.5) / nz as f32 - 1.0);
            roof.top(x, z)
        })
        .collect();
    for v in 0..b.pos.len() {
        let (p, n) = (Vec3::from(b.pos[v]), Vec3::from(b.nor[v]));
        let mut sky = 0.0f32;
        for s in &samples {
            let d = *s - p;
            // (Not what lies in the roof itself, at the opening's edge.)
            if d.y < 0.05 {
                continue;
            }
            let r2 = d.length_squared().max(0.04);
            let d = d.normalize_or_zero();
            sky += n.dot(d).max(0.0) * d.y.max(0.0) * area / (std::f32::consts::PI * r2);
        }
        let c = &mut b.col[v];
        let top = c[0].max(c[1]).max(c[2]).max(1e-3);
        // (No brighter than white; and what is black trim stays so.)
        let limit = if top < 0.12 { 0.119 } else { 1.0 };
        let k = (1.0 + SKY_GAIN * sky.min(0.5)).min((limit / top).max(1.0));
        for x in &mut c[..3] {
            *x *= k;
        }
    }
}

/// How much a full sky brightens a colour (see `sky_lit`; colours are sRGB).
const SKY_GAIN: f32 = 3.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::glb::{self, axes};

    /// La Piera's cloth.
    fn hers() -> &'static ClothRoof {
        crate::models::own_car(CarKind::Piera).cloth.as_ref().expect("a roof that opens")
    }

    /// The cloth's underside: half way it goes from its front edge to the opening's rear edge
    /// and faces down; with the roof right back nothing of it is left.
    #[test]
    fn the_underside_covers_what_is_left_of_the_opening() {
        let rear = hers().opening.1;
        let under = hers().underside(0.5);
        let x0 = under.pos.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        let x1 = under.pos.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        assert!((x0 - hers().front(0.5)).abs() < 1e-3 && (x1 - rear).abs() < 1e-3);
        assert!(under.nor.iter().all(|n| n[1] < -0.7), "it faces down");
        assert!(hers().underside(1.0).pos.is_empty());
    }

    /// The faces of a node of her file that stands in the model's own frame, in the game's axes
    /// and in their materials' colours.
    fn part(s: &glb::Scene, name: &str) -> MeshBuilder {
        let n = s.nodes.iter().find(|n| n.name == name).unwrap();
        let own = glb::Node::new(name, Some(0));
        assert_eq!((n.translation, n.rotation), (own.translation, own.rotation));
        let mut b = MeshBuilder::new();
        for p in &s.meshes[n.mesh.unwrap()].primitives {
            let [r, g, bl, a] = s.materials[p.material].colour;
            let colour = Color::linear_rgba(r, g, bl, a).to_srgba().to_f32_array();
            b.pos.extend(p.pos.iter().map(|v| axes::vector_back(*v)));
            b.nor.extend(p.nor.iter().map(|v| axes::vector_back(*v)));
            b.col.extend(vec![colour; p.pos.len()]);
        }
        b
    }

    /// Her file's cabin under the open roof: the opening's edge is a closed band round the hole
    /// (`cabin_open_2`), 13 to 20 mm deep in the middle, that faces the hole; and nothing is left
    /// over the hole, no lining, no trim and no roof of the body, where the cabin under the closed
    /// roof is covered.
    #[test]
    fn nothing_is_left_over_the_open_roof() {
        let s = glb::read(crate::model_files::car(CarKind::Piera));
        let band = part(&s, "cabin_open_2");
        let most = |k: usize, sign: f32| {
            let along = band.pos.iter().map(|p| sign * p[k]);
            sign * along.fold(f32::MIN, f32::max)
        };
        let (front, rear, half) = (most(0, 1.0), most(0, -1.0), most(2, 1.0));
        println!("the opening from {front:.3} to {rear:.3} m, {half:.3} m to each side");
        assert!(front - rear > 0.7 && half > 0.35);
        let centre = |t: &[[f32; 3]]| t.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 3.0;
        let mid = Vec3::new(0.5 * (front + rear), 1.28, 0.0);
        // (Round the hole its triangles hang together: the open edges are the upper rim's and the
        // lower rim's alone, one for each triangle.)
        let mut edges = std::collections::HashMap::<[[u32; 3]; 2], usize>::new();
        for (t, n) in band.pos.chunks(3).zip(band.nor.chunks(3)) {
            let c = centre(t);
            assert!(Vec3::from(n[0]).dot(mid - c) > 0.0, "the edge at {c}");
            for k in 0..3 {
                let mut e = [t[k], t[(k + 1) % 3]].map(|p| p.map(|x| (x + 0.0).to_bits()));
                e.sort_unstable();
                *edges.entry(e).or_default() += 1;
            }
        }
        let open = edges.values().filter(|n| **n == 1).count();
        assert_eq!((open, edges.len()), (band.pos.len() / 3, 2 * open));
        for x in [front, rear] {
            let here = |p: &&[f32; 3]| (p[0] - x).abs() < 1e-4 && p[2].abs() < 1e-4;
            let ys = || band.pos.iter().filter(here).map(|p| p[1]);
            let deep = ys().fold(f32::MIN, f32::max) - ys().fold(f32::MAX, f32::min);
            assert!((0.012..0.022).contains(&deep), "{deep} m deep at {x}");
        }
        let over = |name: &str| {
            let faces = part(&s, name);
            // (A millimetre in from the edge, whose own faces stand on it.)
            let inside = |c: Vec3| {
                c.x < front - 1e-3 && c.x > rear + 1e-3 && c.z.abs() < half - 1e-3 && c.y > 1.2
            };
            faces.pos.chunks(3).filter(|t| inside(centre(t))).count()
        };
        for name in ["cabin_open", "cabin_open_trim", "body"] {
            assert_eq!(over(name), 0, "{name}");
        }
        assert!(over("cabin_closed") > 50);
    }

    /// The daylight on her file's cabin under the open roof: the seats' tops gain (1.6 times at
    /// the most), what faces down gains next to nothing, nothing gets darker or brighter than
    /// white, and the black trim stays black.
    #[test]
    fn daylight_falls_on_what_faces_the_opening() {
        let s = glb::read(crate::model_files::car(CarKind::Piera));
        let top = |c: &[f32; 4]| c[0].max(c[1]).max(c[2]);
        let (mut most, mut seat_top) = (1.0f32, 1.0f32);
        for name in ["cabin_open", "cabin_open_2", "cabin_open_trim"] {
            let plain = part(&s, name);
            let mut lit = part(&s, name);
            daylight(hers(), &mut lit);
            assert_eq!((&lit.pos, &lit.nor), (&plain.pos, &plain.nor), "{name}");
            for (v, (is, was)) in lit.col.iter().zip(&plain.col).enumerate() {
                let g = top(is) / top(was);
                assert!(
                    (1.0 - 1e-6..=1.0 + SKY_GAIN * 0.5 + 1e-4).contains(&g),
                    "{name}: {g}"
                );
                assert!(is.iter().all(|c| *c <= 1.0 + 1e-6), "{name}: {is:?}");
                assert!(
                    top(was) >= 0.12 || top(is) < 0.12,
                    "{name}: {is:?}, {was:?}"
                );
                let (p, up) = (plain.pos[v], plain.nor[v][1]);
                assert!(up > -0.9 || g < 1.08, "{name}: facing down it gains {g}");
                most = most.max(g);
                let on_a_seat = (0.42..0.50).contains(&p[1])
                    && (-0.4..0.2).contains(&p[0])
                    && p[2].abs() < 0.55;
                if up > 0.9 && on_a_seat {
                    seat_top = seat_top.max(g);
                }
            }
        }
        println!("the seats' tops x{seat_top}, the most x{most}");
        assert!(
            seat_top > 1.2 && most < 2.6,
            "seat cushions x{seat_top}, most x{most}"
        );
    }
}

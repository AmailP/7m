//! A roof that opens, as the car's file has it: the parts that the roof's state shows
//! (`model_extras::SHOWN`), the cloth, whose shapes from closed to folded are the node's shape keys,
//! and the daylight that falls into the cabin through the opening (`model_extras::OPENS`).
//! `model_car` draws them and `car_view::update_sunroof` moves them as the car's roof option says
//! (`cars::options::roof_open`). No shape is made here.

use crate::meshes::MeshBuilder;
use crate::model_read::Shape;
use bevy::prelude::*;

/// When a part of the roof is there.
#[derive(Component, Clone, Copy, PartialEq, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    #[default]
    Always,
    /// With the roof closed.
    Closed,
    /// As soon as it is not.
    Open,
    /// On its way alone.
    Moving,
}

impl When {
    /// Whether it is there with the roof `open` (0 closed, 1 right back).
    pub fn at(self, open: f32) -> bool {
        match self {
            When::Always => true,
            When::Closed => open <= 0.0,
            When::Open => open > 0.0,
            When::Moving => open > 0.0 && open < 1.0,
        }
    }

    pub fn visibility(self, open: f32) -> Visibility {
        match self.at(open) {
            true => Visibility::Inherited,
            false => Visibility::Hidden,
        }
    }
}

/// How a roof opens, and the light it lets in (`model_extras::OPENS`).
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Opens {
    /// From closed to right back [s].
    pub seconds: f32,
    /// The corners of the opening that the sky is seen through, round it. (In the file twelve
    /// numbers in the file's axes [m]; here in the game's.)
    #[serde(deserialize_with = "corners")]
    pub opening: [Vec3; 4],
    /// How much a full sky brightens a colour.
    pub sky: f32,
}

fn corners<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[Vec3; 4], D::Error> {
    let v: [f32; 12] = serde::Deserialize::deserialize(d)?;
    Ok([0, 3, 6, 9].map(|i| crate::glb::axes::vector_back([v[i], v[i + 1], v[i + 2]]).into()))
}

/// The opening is looked at in this many places along each of its sides.
const SAMPLES: usize = 6;

impl Opens {
    /// What is wrong with the figures.
    pub fn check(&self) -> Result<(), String> {
        if !(self.seconds > 0.0 && self.seconds.is_finite()) {
            return Err("`seconds` is above 0".into());
        }
        if !(self.sky >= 0.0 && self.sky.is_finite()) {
            return Err("`sky` is 0 or more".into());
        }
        let area = self.area();
        if !(area.is_finite() && area > 0.01) {
            return Err("`opening` is the four corners round an opening of 0.01 m2 or more".into());
        }
        Ok(())
    }

    fn area(&self) -> f32 {
        let [a, b, c, d] = self.opening;
        0.5 * (c - a).cross(d - b).length()
    }

    /// Daylight through the opening on a part of the cabin (drawn unshadowed, so the sun is there
    /// already: this is the sky's share). Each point is lifted by the share of the sky it sees
    /// through the opening (the opening's form factor at the point, facing as the surface does;
    /// nothing in the cabin shades anything else): the seats' tops, the floor and the top of the
    /// dashboard gain most, what faces down or away nothing. What is darker than 0.12 is the
    /// cabin's dull trim and stays so.
    pub fn daylight(&self, b: &mut MeshBuilder) {
        let [p0, p1, p2, p3] = self.opening;
        let share = |k: usize| (k as f32 + 0.5) / SAMPLES as f32;
        let seen: Vec<Vec3> = (0..SAMPLES * SAMPLES)
            .map(|k| {
                let (s, t) = (share(k / SAMPLES), share(k % SAMPLES));
                p0.lerp(p1, s).lerp(p3.lerp(p2, s), t)
            })
            .collect();
        let area = self.area() / seen.len() as f32;
        for ((p, n), c) in b.pos.iter().zip(&b.nor).zip(&mut b.col) {
            let (p, n) = (Vec3::from(*p), Vec3::from(*n));
            let mut sky = 0.0f32;
            for s in &seen {
                let d = *s - p;
                // (Not what lies in the roof itself, at the opening's edge.)
                if d.y < 0.05 {
                    continue;
                }
                let far = d.length_squared().max(0.04);
                let d = d.normalize_or_zero();
                sky += n.dot(d).max(0.0) * d.y * area / (std::f32::consts::PI * far);
            }
            let top = c[0].max(c[1]).max(c[2]).max(1e-3);
            // (No brighter than white.)
            let limit = if top < 0.12 { 0.119 } else { 1.0 };
            let k = (1.0 + self.sky * sky.min(0.5)).min((limit / top).max(1.0));
            for x in &mut c[..3] {
                *x *= k;
            }
        }
    }
}

/// Where the cloth is with the roof `open` (0..1) on its way: eased at both ends.
pub fn eased(open: f32) -> f32 {
    let t = open.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A cloth's shape at a share of its way (0 to 1), straight between the two shapes round it. The
/// first is at 0 and the last at 1.
pub fn between(shapes: &[Shape], share: f32) -> Shape {
    let share = share.clamp(0.0, 1.0);
    let next = shapes
        .partition_point(|s| s.at < share)
        .clamp(1, shapes.len() - 1);
    let (a, b) = (&shapes[next - 1], &shapes[next]);
    let on = (share - a.at) / (b.at - a.at);
    let mix = |a: &[[f32; 3]], b: &[[f32; 3]]| -> Vec<Vec3> {
        a.iter()
            .zip(b)
            .map(|(a, b)| Vec3::from(*a).lerp(Vec3::from(*b), on))
            .collect()
    };
    Shape {
        at: share,
        pos: mix(&a.pos, &b.pos).into_iter().map(Into::into).collect(),
        nor: mix(&a.nor, &b.nor)
            .into_iter()
            .map(|n| n.normalize_or_zero().into())
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::model_read::ModelFile;

    fn piera() -> ModelFile {
        let kind = CarKind::Piera;
        crate::model_read::read(
            "piera.glb",
            crate::model_files::car(kind),
            &crate::model_contract::driven(kind),
        )
        .unwrap()
    }

    /// The faces of a node, which stands in the model's own frame.
    fn part(f: &ModelFile, name: &str) -> MeshBuilder {
        let n = f.node(name).unwrap();
        assert_eq!(n.at, Transform::IDENTITY, "{name}");
        let mut b = MeshBuilder::new();
        crate::models::Painted::new(&n.mesh, &f.materials, n.at)
            .append_to(&mut b, [0.5, 0.5, 0.5, 1.0]);
        b
    }

    /// The opening as its rim has it: its front, its rear and its half width.
    fn hole(rim: &MeshBuilder) -> (f32, f32, f32) {
        let most = |k: usize, sign: f32| {
            sign * rim.pos.iter().map(|p| sign * p[k]).fold(f32::MIN, f32::max)
        };
        (most(0, 1.0), most(0, -1.0), most(2, 1.0))
    }

    fn centre(t: &[[f32; 3]]) -> Vec3 {
        t.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 3.0
    }

    /// Closed, the city car's cloth covers the opening in her body to within 5 mm of its edge: looked
    /// at from above, every ray through the hole meets it. (The cloth that code drew began 8 cm behind
    /// the opening's front edge.)
    #[test]
    fn the_closed_cloth_covers_the_opening() {
        let f = piera();
        let (front, rear, half) = hole(&part(&f, "roof_open_rim"));
        let cloth = part(&f, "roof_fabric");
        let over = |x: f32, z: f32| {
            cloth.pos.chunks(3).any(|t| {
                let [a, b, c] = [0, 1, 2].map(|k| Vec2::new(t[k][0], t[k][2]));
                let p = Vec2::new(x, z);
                let side = [
                    (b - a).perp_dot(p - a),
                    (c - b).perp_dot(p - b),
                    (a - c).perp_dot(p - c),
                ];
                side.iter().all(|s| *s >= 0.0) || side.iter().all(|s| *s <= 0.0)
            })
        };
        let (long, wide) = (front - rear - 0.01, 2.0 * half - 0.01);
        for i in 0..=80 {
            for k in 0..=40 {
                let (x, z) = (
                    front - 0.005 - long * i as f32 / 80.0,
                    half - 0.005 - wide * k as f32 / 40.0,
                );
                assert!(over(x, z), "a hole at {x:.3}, {z:.3}");
            }
        }
    }

    /// The city car under the open roof: the opening's edge is a closed band round the hole, 12 to
    /// 22 mm deep in the middle, that faces the hole; and nothing is over the hole, no lining, no trim
    /// and no roof of the body.
    #[test]
    fn nothing_is_left_over_the_open_roof() {
        let f = piera();
        let band = part(&f, "roof_open_rim");
        let (front, rear, half) = hole(&band);
        println!("the opening from {front:.3} to {rear:.3} m, {half:.3} m to each side");
        assert!(front - rear > 0.7 && half > 0.35);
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
        for name in ["cabin", "cabin_trim", "body", "body_2"] {
            // (A millimetre in from the edge, whose own faces stand on it.)
            let inside = |c: Vec3| {
                c.x < front - 1e-3 && c.x > rear + 1e-3 && c.z.abs() < half - 1e-3 && c.y > 1.2
            };
            let over = part(&f, name)
                .pos
                .chunks(3)
                .filter(|t| inside(centre(t)))
                .count();
            assert_eq!(over, 0, "{name}");
        }
    }

    /// The cloth's underside on its way: it faces down, and goes from the cloth's front edge to the
    /// opening's rear one, over the opening's width; right back nothing of it is left.
    #[test]
    fn the_underside_covers_what_is_left_of_the_opening() {
        let f = piera();
        let (front, rear, half) = hole(&part(&f, "roof_open_rim"));
        let lining = f.node("roof_lining").unwrap();
        let shapes = crate::models::Painted::new(&lining.mesh, &f.materials, lining.at).shapes();
        for share in [0.0, 0.1, 0.3, 0.5, 0.7, 0.9, 1.0] {
            let now = between(&shapes, share);
            let end =
                |sign: f32| sign * now.pos.iter().map(|p| sign * p[0]).fold(f32::MIN, f32::max);
            let edge = front + (rear - front) * share;
            assert!(
                (end(1.0) - edge).abs() < 3e-3,
                "{share}: {} against {edge}",
                end(1.0)
            );
            assert!(
                (end(-1.0) - rear).abs() < 3e-3,
                "{share}: {} against {rear}",
                end(-1.0)
            );
            let wide = now.pos.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
            assert!((wide - half).abs() < 0.01, "{share}: {wide} against {half}");
            assert!(
                now.nor.iter().all(|n| n[1] < -0.7),
                "{share}: it faces down"
            );
        }
    }

    /// The front edge of a shape: its foremost corner. (X to the nose.)
    fn front(s: &Shape) -> f32 {
        s.pos.iter().map(|p| p[0]).fold(f32::MIN, f32::max)
    }

    /// The city car's cloth: closed it lies where the closed roof's own does; on its way back its
    /// front edge goes evenly and lies on the closed cloth, the folds grow, no face turns over;
    /// right back all of it is behind the opening's rear edge.
    #[test]
    fn the_cloth_slides_back_over_the_roof_into_its_folds() {
        let f = piera();
        let of = |name: &str| Shape {
            at: 0.0,
            pos: f.node(name).unwrap().mesh.pos.clone(),
            nor: f.node(name).unwrap().mesh.nor.clone(),
        };
        let closed = of("roof_fabric");
        let mut shapes = vec![of("roof_cloth")];
        shapes.extend(f.node("roof_cloth").unwrap().mesh.shapes.iter().cloned());
        assert!((front(&shapes[0]) - front(&closed)).abs() < 2e-3);
        let back = front(&between(&shapes, 1.0));
        // The closed cloth's height in the middle of the car.
        let over = |x: f32| {
            let mid = |p: &&[f32; 3]| p[2].abs() < 1e-3;
            let mut line: Vec<_> = closed
                .pos
                .iter()
                .filter(mid)
                .map(|p| (p[0], p[1]))
                .collect();
            line.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            // (Its top: the highest at each place.)
            let mut top: Vec<(f32, f32)> = Vec::new();
            for p in line {
                match top.last_mut() {
                    Some(t) if (t.0 - p.0).abs() < 5e-3 => t.1 = t.1.max(p.1),
                    _ => top.push(p),
                }
            }
            let i = top.partition_point(|p| p.0 < x).clamp(1, top.len() - 1);
            let (a, b) = (top[i - 1], top[i]);
            a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
        };
        let from = front(&shapes[0]);
        let mut high = 0.0;
        for k in 0..=100 {
            let share = k as f32 / 100.0;
            let now = between(&shapes, share);
            let edge = front(&now);
            // (The bar stands up to 11 mm ahead of the edge, and ends inside the stack.)
            let even = from + (back - from) * share;
            assert!(
                (edge - even).abs() < 0.013,
                "{share}: {edge}, evenly {even}"
            );
            if share < 0.95 {
                let mid = |p: &&[f32; 3]| p[2].abs() < 1e-3 && p[0] > edge - 0.03;
                let lies = now
                    .pos
                    .iter()
                    .filter(mid)
                    .map(|p| p[1])
                    .fold(f32::MIN, f32::max);
                assert!(
                    (lies - over(edge)).abs() < 0.025,
                    "{share}: {lies} over {}",
                    over(edge)
                );
            }
            let top = now.pos.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
            assert!(share < 0.5 || top >= high, "{share}: the folds shrink");
            high = top;
            for (p, n) in now.pos.chunks(3).zip(now.nor.chunks(3)) {
                let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(p[i]));
                let face = (b - a).cross(c - a);
                // (A strip that the front edge has taken with it is no face any more.)
                if face.length() > 1e-4 {
                    let turned = n.iter().all(|n| Vec3::from(*n).dot(face.normalize()) > 0.5);
                    assert!(turned, "{share}: a face at {a} looks the other way");
                }
            }
        }
        assert!((-0.335..-0.32).contains(&back), "{back}");
        // (A stack as wide as the opening, 6 to 8 cm over the roof in the middle of the car.)
        let wide = between(&shapes, 1.0)
            .pos
            .iter()
            .map(|p| p[2])
            .fold(f32::MIN, f32::max);
        assert!((wide - 0.409).abs() < 2e-3, "{wide}");
        assert!(
            (0.06..0.08).contains(&(high - over(-0.34))),
            "{high} over {}",
            over(-0.34)
        );
    }

    /// From shape to shape: each at its own share, half-way between two the middle.
    #[test]
    fn a_shape_is_whole_at_its_share() {
        let at = |at: f32, x: f32| Shape {
            at,
            pos: vec![[x, 0.0, 0.0]],
            nor: vec![[0.0, 1.0, 0.0]],
        };
        let shapes = [at(0.0, 0.0), at(0.25, 1.0), at(1.0, 4.0)];
        for (share, x) in [
            (-1.0, 0.0),
            (0.0, 0.0),
            (0.125, 0.5),
            (0.25, 1.0),
            (0.625, 2.5),
            (1.0, 4.0),
            (2.0, 4.0),
        ] {
            assert_eq!(between(&shapes, share).pos[0][0], x, "{share}");
        }
        assert!(eased(0.0) == 0.0 && eased(1.0) == 1.0 && eased(0.5) == 0.5);
    }

    /// The daylight in the city car's cabin under the open roof: the seats' tops gain, what faces
    /// down next to nothing, nothing gets darker or brighter than white, and the black trim stays
    /// black.
    #[test]
    fn daylight_falls_on_what_faces_the_opening() {
        let f = piera();
        let opens = crate::models::own_car(CarKind::Piera)
            .opens
            .as_ref()
            .unwrap();
        let top = |c: &[f32; 4]| c[0].max(c[1]).max(c[2]);
        let (mut most, mut seat_top) = (1.0f32, 1.0f32);
        for name in ["cabin", "cabin_trim", "roof_open_rim"] {
            let plain = part(&f, name);
            let mut lit = plain.clone();
            opens.daylight(&mut lit);
            assert_eq!((&lit.pos, &lit.nor), (&plain.pos, &plain.nor), "{name}");
            for (v, (is, was)) in lit.col.iter().zip(&plain.col).enumerate() {
                let g = top(is) / top(was);
                assert!(
                    (1.0 - 1e-6..=1.0 + opens.sky * 0.5 + 1e-4).contains(&g),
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

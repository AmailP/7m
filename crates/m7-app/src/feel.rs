//! What the ground under each tyre is, for the tyre sound (`audio`) and the marks the
//! tyres leave (`effects`). Look and sound only: nothing here feeds the physics.
//!
//! A wheel's ground comes from a pure query of the world at the contact point the physics
//! reported for the wheel in its last step (`WheelTelemetry::contact`): on a road scene the
//! scene's own surface classification (`SceneTerrain::surface_near`, the query the
//! physics' `ground_near` is built on), and its wetness; in the lot the piece under the
//! point of the place outside the walls that holds it (the training area, the Scrub Loop,
//! the Test Yard: `training::place_at`, `Area::piece_at`, the queries
//! `LotTerrain::ground_near` makes), that place's own ground between its pieces, else the
//! lot's asphalt. The physics state is read, never written, and the
//! queries allocate nothing.
//!
//! A wheel crossing from one ground to another does not switch its sound at once: each
//! wheel keeps a mix of weights over the kinds (`Mix`), eased towards the ground under it
//! with a time constant of `CROSSFADE_S`. The weights stay a convex combination (each in
//! 0..1, summing to 1).

use crate::training::Look;
use m7_scene::{Cover, Surface};

/// The kinds of ground a tyre can tell apart by ear and by the mark it leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feel {
    /// Asphalt, concrete, paint, pavements, paved yards: the tyre's own rubber on a
    /// hard, fine surface (a smooth rolling roar, the squeal, black rubber marks).
    Rubber,
    /// Bare rock: hard and rough (a rough roar and a drumming, half the squeal, faint
    /// scuffs).
    Rock,
    /// Railway ballast: loose coarse stone (a loud coarse roar and clicks, faint scuffs).
    Ballast,
    /// Gravel, shingle, the road's verges and the training area's yard (a louder roar,
    /// a dense crunch of stones, stones thrown; lines of pushed-aside stones).
    Gravel,
    /// Grass and the grassed loam of the training area (a soft low rumble, flattened
    /// grass).
    Grass,
    /// Earth under scrub, woods and orchards (a dull rumble, clods, a brown print).
    Earth,
    /// Clay (a dull rumble, clods and a sticky suck, a dark print).
    Clay,
    /// Dry sand (a low rumble, a rush of thrown sand, a pale disturbed line).
    Sand,
    /// Wet sand (lower and softer, a dark wet print).
    WetSand,
    /// Mud (sucks and slaps, a dark wet rut).
    Mud,
    /// Stone setts: the tyre's rubber on hard stone still (the squeal, black rubber
    /// marks), a louder roar and a rumble at the rate the tyre meets the stones.
    Setts,
}

pub const FEELS: usize = 11;

impl Feel {
    pub const ALL: [Feel; FEELS] = [
        Feel::Rubber,
        Feel::Rock,
        Feel::Ballast,
        Feel::Gravel,
        Feel::Grass,
        Feel::Earth,
        Feel::Clay,
        Feel::Sand,
        Feel::WetSand,
        Feel::Mud,
        Feel::Setts,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The share of the tyre's own rubber noise (squeal, scrub, wheelspin howl) on this
    /// ground: all of it on asphalt and concrete, half on bare rock (rough stone breaks
    /// the stick-slip up; a choice), none on loose or soft ground, where the surface
    /// gives way before the rubber can stick and slip.
    pub fn rubber(self) -> f32 {
        match self {
            Feel::Rubber | Feel::Setts => 1.0,
            Feel::Rock => 0.5,
            _ => 0.0,
        }
    }
}

/// A road scene's surface, wet or dry, as a `Feel`.
pub fn of_surface(s: Surface, wet: bool) -> Feel {
    match s {
        Surface::Asphalt
        | Surface::Paint
        | Surface::Island
        | Surface::Pavement
        | Surface::Ground(Cover::Paved) => Feel::Rubber,
        Surface::Stone => Feel::Setts,
        // The verge: the road's packed gravel and earth shoulder.
        Surface::Verge => Feel::Gravel,
        Surface::Ground(c) => match c {
            // (A car in the sea is on the beach's wet edge as far as the ear can tell.)
            Cover::Sea => Feel::WetSand,
            Cover::Sand => {
                if wet {
                    Feel::WetSand
                } else {
                    Feel::Sand
                }
            }
            Cover::Grass => Feel::Grass,
            Cover::Scrub | Cover::Trees | Cover::Orchard | Cover::Vineyard => Feel::Earth,
            Cover::Rock => Feel::Rock,
            Cover::Paved => Feel::Rubber,
            Cover::Ballast => Feel::Ballast,
            Cover::Wetland => {
                if wet {
                    Feel::Mud
                } else {
                    Feel::Clay
                }
            }
            Cover::Gravel => Feel::Gravel,
        },
    }
}

/// A piece's look as a `Feel` (`None`: the training area's yard between the pieces, rigid
/// with the scenes' gravel friction and drawn as packed gravel).
pub fn of_look(l: Option<Look>) -> Feel {
    match l {
        // (The Scrub Loop's ford: a firm bed of wet gravel.)
        None | Some(Look::Gravel | Look::WetGravel) => Feel::Gravel,
        // (The Test Yard's wet pad: wet asphalt, rubber on a hard fine surface still.)
        Some(Look::Asphalt | Look::Concrete | Look::WetAsphalt) => Feel::Rubber,
        // The Scrub Loop's land and banks: sandy loam under scrub, as a road scene's
        // scrub cover; its windrows, loose dirt.
        Some(Look::Scrub | Look::Windrow) => Feel::Earth,
        // Wood (log faces; none on the places now): hard and rough, as bare rock to the
        // ear (a choice).
        Some(Look::Wood) => Feel::Rock,
        // The strip labelled GRASS, the loam ramps and the ruts, the Scrub Loop's ruts and
        // the Trial's climb: grassed loam.
        Some(Look::Loam) => Feel::Grass,
        Some(Look::WetSand) => Feel::WetSand,
        Some(Look::DrySand) => Feel::Sand,
        Some(Look::Clay) => Feel::Clay,
        Some(Look::Mud | Look::DeepMud) => Feel::Mud,
    }
}

/// The ground at world (x, z) for a point at height `y` (a tyre's contact point).
pub fn at(sim: &crate::sim::Sim, x: f64, z: f64, y: f64) -> Feel {
    if !(x.is_finite() && z.is_finite()) {
        return Feel::Rubber;
    }
    #[cfg(test)]
    if let Some((a, b, x0)) = FORCE.with(|c| c.get()) {
        return if x < x0 { a } else { b };
    }
    // (On a brick's exact piece, the platform's lot: as in the lot, at the point in its own
    // metres.)
    if let Some([u, v]) = sim.lot_here(x, z) {
        return match crate::training::place_at(u, v) {
            Some(a) => of_look(Some(a.look_at(u, v))),
            None => Feel::Rubber,
        };
    }
    match sim.roads() {
        Some(roads) => {
            let y = if y.is_finite() { y } else { f64::INFINITY };
            // (no ground in memory: the simulation holds until it is)
            let Some(part) = roads.part_at(x, z) else {
                return Feel::Rubber;
            };
            let t = part.terrain();
            of_surface(
                t.surface_near(x, z, y).0,
                t.moisture() == m7_physics::Moisture::Wet,
            )
        }
        // (The places are built once; their queries allocate nothing.)
        None => match crate::training::place_at(x, z) {
            Some(a) => of_look(Some(a.look_at(x, z))),
            None => Feel::Rubber,
        },
    }
}

#[cfg(test)]
thread_local! {
    /// Tests (the sound lab): every wheel on the first ground west of the world x given,
    /// on the second east of it, wherever it is.
    pub static FORCE: std::cell::Cell<Option<(Feel, Feel, f64)>> =
        const { std::cell::Cell::new(None) };
}

/// Time constant of a wheel's crossfade from one ground to the next [s] (a choice: long
/// enough that a wheel running along a border does not flutter, short enough that the
/// change follows the wheel; a tyre's contact patch, 10-20 cm long, crosses a border in
/// about 10-60 ms at 10-60 km/h).
pub const CROSSFADE_S: f32 = 0.06;

/// One wheel's weights over the kinds of ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    pub w: [f32; FEELS],
}

impl Mix {
    /// All of one kind.
    pub fn pure(f: Feel) -> Mix {
        let mut w = [0.0; FEELS];
        w[f.index()] = 1.0;
        Mix { w }
    }

    /// Ease towards `f` over `dt` [s]. A convex step: the weights stay in 0..1 and sum to
    /// 1 (up to rounding, renormalised).
    pub fn step(&mut self, f: Feel, dt: f32) {
        let k = if dt.is_finite() && dt > 0.0 {
            1.0 - (-dt / CROSSFADE_S).exp()
        } else {
            0.0
        };
        let mut sum = 0.0;
        for (i, w) in self.w.iter_mut().enumerate() {
            let target = if i == f.index() { 1.0 } else { 0.0 };
            *w += (target - *w) * k;
            *w = w.clamp(0.0, 1.0);
            sum += *w;
        }
        if sum > 0.0 {
            for w in &mut self.w {
                *w /= sum;
            }
        } else {
            *self = Mix::pure(f);
        }
    }

    /// The share of the rubber's own noise (`Feel::rubber`, weighted).
    pub fn rubber(&self) -> f32 {
        Feel::ALL
            .iter()
            .zip(&self.w)
            .map(|(f, w)| f.rubber() * w)
            .sum::<f32>()
            .clamp(0.0, 1.0)
    }
}

impl Default for Mix {
    fn default() -> Self {
        Mix::pure(Feel::Rubber)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;

    /// The test grounds' materials (`test_ground::material`): each has its own kind of
    /// feel under all four wheels of a car stood on it, and the firm ones carry it.
    #[test]
    fn each_wheel_on_each_material() {
        let mut sim = Sim::new();
        for (key, grade, want) in [
            ("asphalt", 0.0, Feel::Rubber),
            ("gravel", 0.0, Feel::Gravel),
            ("loam", 0.0, Feel::Grass),
            ("wet-sand", 0.0, Feel::WetSand),
            ("dry-sand", 0.0, Feel::Sand),
            ("clay", 0.0, Feel::Clay),
            ("mud", 0.0, Feel::Mud),
            ("deep-mud", 0.0, Feel::Mud),
            ("asphalt", 0.2, Feel::Rubber),
            ("dry-sand", 0.2, Feel::Sand),
        ] {
            let _sounding = crate::test_ground::stand(&mut sim, key, -12.0, grade);
            // (On the brakes: the grades.)
            let hold = crate::controls::shaping::RawInput {
                brake: 1.0,
                direct_pedals: true,
                ..Default::default()
            };
            for _ in 0..1500 {
                sim.tick(&hold);
            }
            let t = sim.cars[0].car.telemetry();
            for (i, w) in t.wheels.iter().enumerate() {
                let f = at(&sim, w.contact.x, w.contact.z, w.contact.y);
                assert_eq!(f, want, "{key}: wheel {i} at {:?}", w.contact);
                if crate::test_ground::material(key).0.soil.is_none() {
                    assert!(w.fz > 500.0, "{key}: wheel {i} carries {} N", w.fz);
                }
            }
        }
    }

    /// The training area's strips and ramps, the yard before them and the lot inside the
    /// wall, each told apart where it lies; and by the wheels of a car stood on a strip
    /// and on a ramp.
    #[test]
    fn the_training_area() {
        let mut sim = Sim::new();
        let area = crate::training::Area::shared();
        for (key, want) in [
            ("asphalt", Feel::Rubber),
            ("gravel", Feel::Gravel),
            ("loam", Feel::Grass),
            ("wet-sand", Feel::WetSand),
            ("dry-sand", Feel::Sand),
            ("clay", Feel::Clay),
            ("mud-pit", Feel::Mud),
            ("deep-mud", Feel::Mud),
            ("ramp-20", Feel::Rubber),
            ("sand-20", Feel::Sand),
        ] {
            let p = area.piece(key).unwrap();
            let x = crate::training::WALL_X - p.start_u - 12.0;
            assert_eq!(at(&sim, x, p.centre_z, 0.0), want, "{key}");
        }
        for (key, want) in [("gravel", Feel::Gravel), ("ramp-20", Feel::Rubber)] {
            let p = area.piece(key).unwrap();
            let x = crate::training::WALL_X - p.start_u - 12.0;
            sim.teleport(0, [x, p.centre_z], std::f64::consts::PI);
            let hold = crate::controls::shaping::RawInput {
                brake: 1.0,
                direct_pedals: true,
                ..Default::default()
            };
            for _ in 0..1500 {
                sim.tick(&hold);
            }
            for w in &sim.cars[0].car.telemetry().wheels {
                let c = w.contact;
                assert_eq!(at(&sim, c.x, c.z, c.y), want, "{key} at {c:?}");
                assert!(w.fz > 500.0, "{key}: {} N", w.fz);
            }
        }
        let (p, _) = area.start("offroad").unwrap();
        assert_eq!(at(&sim, p[0], p[1], 0.0), Feel::Gravel);
        assert_eq!(at(&sim, -50.0, 0.0, 0.0), Feel::Rubber);
        assert_eq!(at(&sim, f64::NAN, 0.0, 0.0), Feel::Rubber);
    }

    /// The Scrub Loop's and the Test Yard's ground reaches the tyres: on the loop every
    /// surface of its ground (`circuit::S_LAND`, ...) gives its own look's kind where it
    /// lies, and the loop's gravel, sand, loam, earth (the land and the windrows) and mud
    /// are all told apart; in the yard every piece's middle gives its own look's kind,
    /// the ground between the pieces is the yard's own asphalt.
    #[test]
    fn the_scrub_loop_and_the_test_yard() {
        use std::collections::HashSet;
        let sim = Sim::new();
        let circuit = &crate::circuit::Circuit::shared().area;
        let field = circuit.field.as_ref().unwrap();
        let b = circuit.bounds;
        // A point of each surface, on a 1 m lattice over the loop.
        let mut found = vec![None; field.surfaces.len()];
        let mut x = b[0] + 0.5;
        while x < b[1] {
            let mut z = b[2] + 0.5;
            while z < b[3] {
                let s = field.surface(x, z);
                let k = field
                    .surfaces
                    .iter()
                    .position(|t| std::ptr::eq(t, s))
                    .unwrap();
                found[k].get_or_insert((x, z));
                z += 1.0;
            }
            x += 1.0;
        }
        let mut seen = HashSet::new();
        for (k, f) in found.iter().enumerate() {
            let (x, z) = f.unwrap_or_else(|| panic!("surface {k} not on the ground"));
            let f = at(&sim, x, z, circuit.height(x, z));
            assert_eq!(
                f,
                of_look(Some(field.surfaces[k].look)),
                "surface {k} at {x}, {z}"
            );
            seen.insert(f);
        }
        let want = [
            Feel::Gravel,
            Feel::Sand,
            Feel::Grass,
            Feel::Earth,
            Feel::Mud,
        ];
        assert_eq!(seen, HashSet::from(want), "{seen:?}");
        let yard = &crate::test_yard::TestYard::shared().area;
        let mut seen = HashSet::new();
        // (A point of each piece's rectangle the piece is on top at: a bend's middle
        // is off the bend.)
        for p in &yard.pieces {
            let r = p.rect();
            let Some((x, z)) = (0..=16 * 16).find_map(|n| {
                let (u, v) = ((n % 17) as f64 / 16.0, (n / 17) as f64 / 16.0);
                let (x, z) = (r[0] + (r[1] - r[0]) * u, r[2] + (r[3] - r[2]) * v);
                yard.piece_at(x, z)
                    .is_some_and(|q| std::ptr::eq(q, p))
                    .then_some((x, z))
            }) else {
                continue;
            };
            let f = at(&sim, x, z, p.height(x, z));
            assert_eq!(f, of_look(Some(p.look)), "{} at {x:.1}, {z:.1}", p.key);
            seen.insert(f);
        }
        assert_eq!(seen, HashSet::from([Feel::Rubber]), "{seen:?}");
        // Between the pieces: the yard's asphalt.
        assert_eq!(of_look(Some(yard.yard_look)), Feel::Rubber);
        // The wet pad and the ford's bed.
        assert_eq!(of_look(Some(Look::WetAsphalt)), Feel::Rubber);
        assert_eq!(of_look(Some(Look::WetGravel)), Feel::Gravel);
    }

    /// Stone setts have a feel of their own, the eleventh: the tyre's rubber on a hard
    /// surface still (all of the squeal), every table one row longer.
    #[test]
    fn stone_is_setts() {
        assert_eq!(of_surface(Surface::Stone, false), Feel::Setts);
        assert_eq!(of_surface(Surface::Stone, true), Feel::Setts);
        assert_eq!(of_surface(Surface::Pavement, false), Feel::Rubber);
        assert_eq!(Feel::ALL.len(), 11);
        assert_eq!(Feel::Setts.rubber(), 1.0);
        for (i, f) in Feel::ALL.iter().enumerate() {
            assert_eq!(f.index(), i);
        }
        assert_eq!(Mix::pure(Feel::Setts).rubber(), 1.0);
    }

    #[test]
    fn scene_surfaces() {
        assert_eq!(of_surface(Surface::Asphalt, false), Feel::Rubber);
        assert_eq!(of_surface(Surface::Paint, true), Feel::Rubber);
        assert_eq!(of_surface(Surface::Verge, false), Feel::Gravel);
        assert_eq!(of_surface(Surface::Ground(Cover::Sand), false), Feel::Sand);
        assert_eq!(
            of_surface(Surface::Ground(Cover::Sand), true),
            Feel::WetSand
        );
        assert_eq!(
            of_surface(Surface::Ground(Cover::Grass), false),
            Feel::Grass
        );
        assert_eq!(
            of_surface(Surface::Ground(Cover::Wetland), false),
            Feel::Clay
        );
        assert_eq!(of_surface(Surface::Ground(Cover::Wetland), true), Feel::Mud);
        assert_eq!(of_surface(Surface::Ground(Cover::Rock), false), Feel::Rock);
        assert_eq!(
            of_surface(Surface::Ground(Cover::Ballast), false),
            Feel::Ballast
        );
        assert_eq!(
            of_surface(Surface::Ground(Cover::Orchard), false),
            Feel::Earth
        );
        assert_eq!(of_surface(Surface::Ground(Cover::Vineyard), false), Feel::Earth);
    }

    /// A crossfade: the weights move smoothly and monotonically from one kind to the
    /// next, stay in 0..1 and sum to 1, and arrive in a few time constants.
    #[test]
    fn crossfade_is_smooth_and_bounded() {
        let mut m = Mix::pure(Feel::Rubber);
        assert_eq!(m.rubber(), 1.0);
        let dt = 1.0 / 60.0;
        let mut last = (1.0f32, 0.0f32);
        for k in 0..60 {
            m.step(Feel::Sand, dt);
            let (r, s) = (m.w[Feel::Rubber.index()], m.w[Feel::Sand.index()]);
            let sum: f32 = m.w.iter().sum();
            assert!((sum - 1.0).abs() < 1e-5, "{k}: sum {sum}");
            assert!(m.w.iter().all(|w| (0.0..=1.0).contains(w)));
            assert!(r <= last.0 && s >= last.1, "{k}: not monotonic");
            // No jump: one frame moves at most dt / CROSSFADE_S of the way.
            assert!(
                s - last.1 <= dt / CROSSFADE_S + 1e-6,
                "{k}: step {}",
                s - last.1
            );
            last = (r, s);
            if k == 3 {
                // After 4 frames (67 ms, about one time constant) part way.
                assert!(s > 0.5 && s < 0.8, "{s}");
            }
        }
        assert!(last.1 > 0.999, "{}", last.1);
        assert!(m.rubber() < 1e-3);
        // Rock keeps half the rubber; garbage time steps change nothing.
        let mut m = Mix::pure(Feel::Rock);
        assert_eq!(m.rubber(), 0.5);
        let before = m;
        m.step(Feel::Mud, f32::NAN);
        m.step(Feel::Mud, -1.0);
        assert_eq!(m, before);
        // Back and forth across a border every frame: bounded, never a jump.
        let mut m = Mix::pure(Feel::Gravel);
        for k in 0..600 {
            let f = if k % 2 == 0 {
                Feel::Grass
            } else {
                Feel::Gravel
            };
            let prev = m;
            m.step(f, dt);
            for (a, b) in prev.w.iter().zip(&m.w) {
                assert!((a - b).abs() <= dt / CROSSFADE_S + 1e-6);
            }
            assert!((m.w.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        }
    }
}

//! Ground for the tests to stand a car on: one or two materials, level or on a steady
//! grade, and the script that drives it. What each material is (friction, soil,
//! sound) is the scenes' own table (`m7_scene::Surface::ground`, `feel::of_surface`), but
//! for the loam and the dry sand (without a bottom, as the lot's strips), the mud and the
//! loop's land.

use crate::controls::shaping::RawInput;
use crate::feel::Feel;
use crate::sim::Sim;
use m7_physics::terrain::{Ground, Terrain};
use m7_physics::{Moisture, SoilKind};
use m7_scene::{Cover, Surface};
use std::sync::Arc;

/// Depth of the mud over firm ground [m] (a choice: the depth the soil tests use for mud on
/// firm ground, `m7-physics/tests/soil.rs`; within reach of every car's tyres).
const MUD_DEPTH: f64 = 0.15;
/// Depth of the loose layer on the Scrub Loop's land [m] (its own, `circuit`).
const LAND_DEPTH: f64 = crate::circuit::INFIELD_DEPTH;

/// A material by name: its physics ground and its sound.
pub fn material(key: &str) -> (Ground, Feel) {
    let of =
        |s: Surface, m: Moisture| (s.ground(m), crate::feel::of_surface(s, m == Moisture::Wet));
    let cover = |c: Cover, m: Moisture| of(Surface::Ground(c), m);
    match key {
        "asphalt" => of(Surface::Asphalt, Moisture::Dry),
        "gravel" => cover(Cover::Gravel, Moisture::Dry),
        // Grass grown on soft loam: the table's grass, giving way as its sandy loam does.
        "loam" => {
            let (g, feel) = cover(Cover::Grass, Moisture::Dry);
            (Ground::loose(g.mu_scale, SoilKind::SandyLoam.soil()), feel)
        }
        "wet-sand" => cover(Cover::Sand, Moisture::Wet),
        // Dry sand without a bottom, as on the lot's strip (a beach's is a thin layer).
        "dry-sand" => {
            let (g, feel) = cover(Cover::Sand, Moisture::Dry);
            (Ground::loose(g.mu_scale, SoilKind::DrySand.soil()), feel)
        }
        "clay" => cover(Cover::Wetland, Moisture::Dry),
        "deep-mud" => cover(Cover::Wetland, Moisture::Wet),
        // The same mud as a layer.
        "mud" => {
            let (g, feel) = cover(Cover::Wetland, Moisture::Wet);
            let soil = g.soil.map(|s| s.with_depth(MUD_DEPTH));
            (Ground { soil, ..g }, feel)
        }
        // The Scrub Loop's land: the table's scrub as a layer over a firm bed.
        "land" => {
            let (g, feel) = cover(Cover::Scrub, Moisture::Dry);
            let soil = g.soil.map(|s| s.with_depth(LAND_DEPTH));
            (Ground { soil, ..g }, feel)
        }
        _ => panic!("no material {key}"),
    }
}

/// Where `stand` puts the car (x, z) [m]: far from the lot and all that stands on it.
const AT: [f64; 2] = [5000.0, 5000.0];

/// Two grounds meeting at x = `x0`, level at height 0 but for the west one's `grade` (rise
/// over run, from the border on).
pub struct Split {
    pub west: Ground,
    pub east: Ground,
    pub x0: f64,
    pub grade: f64,
}

impl Split {
    /// One flat ground everywhere.
    pub fn flat(ground: Ground) -> Split {
        Split {
            west: ground,
            east: ground,
            x0: 0.0,
            grade: 0.0,
        }
    }
}

impl Terrain for Split {
    fn height(&self, x: f64, _z: f64) -> f64 {
        self.grade * (self.x0 - x).max(0.0)
    }
    fn mu_scale(&self, x: f64, _z: f64) -> f64 {
        self.ground_near(x, 0.0, 0.0).mu_scale
    }
    fn flat_region(&self, _x0: f64, _x1: f64, _z0: f64, _z1: f64) -> Option<f64> {
        (self.grade == 0.0).then_some(0.0)
    }
    fn ground_near(&self, x: f64, _z: f64, _y: f64) -> Ground {
        if x < self.x0 {
            self.west
        } else {
            self.east
        }
    }
}

/// Every wheel sounds and marks as on the first ground west of x `x0`, as on the second
/// east of it (`feel::FORCE`), until dropped.
pub struct Sounding;

impl Sounding {
    pub fn on(west: Feel, east: Feel, x0: f64) -> Sounding {
        crate::feel::FORCE.with(|c| c.set(Some((west, east, x0))));
        Sounding
    }
}

impl Drop for Sounding {
    fn drop(&mut self) {
        crate::feel::FORCE.with(|c| c.set(None));
    }
}

/// Put `sim`'s car facing west on flat gravel, the ground of `key` beginning `run_up`
/// metres ahead (behind it where negative) and rising by `grade`. (A car that starts
/// from rest on dry sand digs in: it needs to roll on to it.)
pub fn stand(sim: &mut Sim, key: &str, run_up: f64, grade: f64) -> Sounding {
    let ((west, feel), (east, gravel)) = (material(key), material("gravel"));
    let x0 = AT[0] - run_up;
    sim.terrain = Arc::new(Split {
        west,
        east,
        x0,
        grade,
    });
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.teleport(0, AT, std::f64::consts::PI);
    sim.ticks = 0;
    Sounding::on(feel, gravel, x0)
}

/// The driver of the training area's `--autodrive` (`autodrive::soft_ground`), its state its
/// own: west from `stand` at up to 8 m/s for 5 s, 4 s weaving, then the brakes.
#[derive(Default)]
pub struct SoftDriver {
    feather: f64,
    /// The z it drives along: the car's own as it settles.
    lane: f64,
}

impl SoftDriver {
    /// One tick's input (`sim.ticks` counted from the start of the drive).
    pub fn input(&mut self, sim: &mut Sim) -> RawInput {
        if sim.ticks < 100 {
            self.lane = sim.cars[0].car.cg_position().z;
        }
        crate::autodrive::soft_ground(sim, self.lane, &mut self.feather)
    }
}

//! Parking-lot layout as plain data (no Bevy): obstacles for contact, cone start positions,
//! paint, islands, parked cars. World coordinates: X forward (east), Y up, Z right (south).
//! 2D positions below are `[x, z]` on the ground plane.
//!
//! Raised ground (island blocks, kerb strips, speed bumps, a loading platform) is data in
//! `ground`; `terrain()` builds the one height field shared by the physics, the cones and
//! the renderer.

use m7_physics::{BumpProfile, Composite, Edge, Feature};

/// Half extents of the lot (200 × 120 m).
pub const LOT_HALF_X: f64 = 100.0;
pub const LOT_HALF_Z: f64 = 60.0;

/// Bay geometry.
pub const BAY_WIDTH: f64 = 2.6;
pub const BAY_DEPTH: f64 = 5.0;

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// Vertical cylinder.
    Circle { c: [f64; 2], r: f64 },
    /// Axis-aligned box on the ground.
    Aabb { c: [f64; 2], half: [f64; 2] },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObstacleKind {
    Wall,
    Pole,
    /// Shrub on an island (solid, like a pole).
    Shrub,
    ParkedCar,
}

/// What a piece of raised ground is (for drawing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundKind {
    /// Grass island with square concrete kerb faces.
    Island,
    /// Mountable (dropped) kerb ramp up onto an island.
    DroppedKerb,
    /// Low red/white chamfered kerb strip.
    KerbStrip,
    /// Speed bump (yellow/black).
    SpeedBump,
    /// Loading platform and its access ramp.
    Platform,
    PlatformRamp,
}

#[derive(Clone, Copy, Debug)]
pub struct Ground {
    pub kind: GroundKind,
    pub feature: Feature,
}

/// Square kerb face: full height over 12 mm.
pub const SQUARE: Edge = Edge::Square { width: 0.012 };
/// Long-island and small-island kerb heights [m].
pub const ISLAND_H: f64 = 0.10;
pub const SMALL_ISLAND_H: f64 = 0.12;

#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    pub shape: Shape,
    pub kind: ObstacleKind,
}

#[derive(Clone, Copy, Debug)]
pub struct ParkedCar {
    pub c: [f64; 2],
    /// Heading of the parked car's nose, radians about Y (0 = +X).
    pub yaw: f64,
    pub colour: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    pub c: [f64; 2],
    /// Direction the arrow points, radians about Y (0 = +X).
    pub yaw: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub obstacles: Vec<Obstacle>,
    /// Painted line segments (start, end), drawn 0.12 m wide.
    pub lines: Vec<([f64; 2], [f64; 2])>,
    pub arrows: Vec<Arrow>,
    /// Kerbed islands (centre, half extents, height).
    pub islands: Vec<([f64; 2], [f64; 2], f64)>,
    /// Raised ground features (islands included).
    pub ground: Vec<Ground>,
    /// Light poles (position, base radius, standing on an island).
    pub poles: Vec<([f64; 2], f64, bool)>,
    /// Shrubs on the islands (position).
    pub shrubs: Vec<[f64; 2]>,
    pub parked: Vec<ParkedCar>,
    pub cones: Vec<[f64; 2]>,
    /// Slalom cone positions are the first `slalom_cones` entries of `cones`.
    pub slalom_cones: usize,
    pub circle_centre: [f64; 2],
    pub circle_radius: f64,
    pub spawn: ([f64; 2], f64),
    /// Wall thickness and height (for drawing).
    pub wall_thickness: f64,
}

impl Layout {
    pub fn parking_lot() -> Layout {
        let mut l = Layout { wall_thickness: 0.6, ..Default::default() };
        let (hx, hz, t) = (LOT_HALF_X, LOT_HALF_Z, l.wall_thickness);

        // Perimeter walls (low concrete).
        for (c, half) in [
            ([0.0, hz + t / 2.0], [hx + t, t / 2.0]),
            ([0.0, -hz - t / 2.0], [hx + t, t / 2.0]),
            ([hx + t / 2.0, 0.0], [t / 2.0, hz + t]),
            ([-hx - t / 2.0, 0.0], [t / 2.0, hz + t]),
        ] {
            l.obstacles.push(Obstacle { shape: Shape::Aabb { c, half }, kind: ObstacleKind::Wall });
        }

        // Deterministic pseudo-random sequence for parked cars.
        let mut seed: u64 = 0x5EED_CA7E;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as f64) / ((1u64 << 31) as f64)
        };

        // Bay rows: (z of the bay mouth, z of the bay back, x range, nose direction sign).
        let mut rows: Vec<(f64, f64, f64, f64)> = Vec::new();
        for s in [-1.0, 1.0] {
            // Along the wall.
            rows.push((s * (hz - 0.3 - BAY_DEPTH), s * (hz - 0.3), -91.0, 91.0));
            // Either side of the long island.
            rows.push((s * 41.5, s * 36.5, -68.9, 68.9));
            rows.push((s * 28.5, s * 33.5, -68.9, 68.9));
        }
        for &(mouth, back, x0, x1) in &rows {
            let n = ((x1 - x0) / BAY_WIDTH).round() as usize;
            for k in 0..=n {
                let x = x0 + k as f64 * BAY_WIDTH;
                l.lines.push(([x, mouth], [x, back]));
            }
            // Back line only where there is no island or wall.
            // Parked cars in some bays.
            for k in 0..n {
                if rnd() < 0.16 {
                    let x = x0 + (k as f64 + 0.5) * BAY_WIDTH;
                    let dir = (back - mouth).signum();
                    let zc = mouth + dir * (BAY_DEPTH / 2.0 + 0.1);
                    // Nose into the bay.
                    let yaw = if dir > 0.0 { -std::f64::consts::FRAC_PI_2 } else { std::f64::consts::FRAC_PI_2 };
                    let colour = (rnd() * 6.0) as usize % 6;
                    l.parked.push(ParkedCar { c: [x + (rnd() - 0.5) * 0.3, zc], yaw, colour });
                    l.obstacles.push(Obstacle {
                        shape: Shape::Aabb { c: [x, zc], half: [0.92, 2.12] },
                        kind: ObstacleKind::ParkedCar,
                    });
                }
            }
        }

        // Long kerbed islands between the back-to-back bay rows (raised 100 mm, square
        // kerbs), with light poles and shrubs on top, and a dropped kerb at one end each.
        for s in [-1.0, 1.0] {
            let c = [0.0, s * 35.0];
            let half = [70.0, 1.5];
            l.add_island(c, half, ISLAND_H);
            for k in 0..7 {
                l.add_pole([-60.0 + 20.0 * k as f64, c[1]], true);
            }
            for k in 0..6 {
                let p = [-50.0 + 20.0 * k as f64, c[1]];
                l.shrubs.push(p);
                l.obstacles.push(Obstacle { shape: Shape::Circle { c: p, r: 0.45 }, kind: ObstacleKind::Shrub });
            }
            // Dropped kerb (0.25 m chamfer ramp, 2.4 m wide): east end of the north island,
            // west end of the south island.
            let (x_end, yaw) = if s > 0.0 { (70.0 + 0.105, std::f64::consts::PI) } else { (-70.0 - 0.105, 0.0) };
            l.ground.push(Ground {
                kind: GroundKind::DroppedKerb,
                feature: Feature::Ramp { x: x_end, z: c[1], half_x: 0.155, half_z: 1.2, yaw, height: ISLAND_H },
            });
            // Small square islands (120 mm) at the ends of the central area.
            for x in [-88.0, 88.0] {
                let c = [x, s * 18.0];
                l.add_island(c, [3.0, 3.0], SMALL_ISLAND_H);
                l.add_pole(c, true);
            }
        }

        // Low red/white kerb strips (45 mm, 60 mm chamfers) either side of the open area.
        for s in [-1.0, 1.0] {
            l.ground.push(Ground {
                kind: GroundKind::KerbStrip,
                feature: Feature::Block { x: 21.0, z: s * 10.5, half_x: 7.0, half_z: 0.45, yaw: 0.0, height: 0.045, edge: Edge::Chamfer { width: 0.06 } },
            });
        }
        // Speed bumps across the lanes (sine, 60 mm, 0.9 m long, full lane width).
        for (x, zc, hz) in [(-20.0, 48.2, 6.2), (20.0, -48.2, 6.2), (-45.0, -20.3, 8.0)] {
            l.ground.push(Ground {
                kind: GroundKind::SpeedBump,
                feature: Feature::Bump { x, z: zc, half_x: 0.45, half_z: hz, yaw: 0.0, height: 0.06, profile: BumpProfile::Sine, side: 0.3 },
            });
        }
        // Loading platform (150 mm, square sides) with a 3 m ramp up its west side.
        l.ground.push(Ground {
            kind: GroundKind::Platform,
            feature: Feature::Block { x: 17.0, z: -6.0, half_x: 5.0, half_z: 3.0, yaw: 0.0, height: 0.15, edge: SQUARE },
        });
        l.ground.push(Ground {
            kind: GroundKind::PlatformRamp,
            feature: Feature::Ramp { x: 10.52, z: -6.0, half_x: 1.5, half_z: 3.0, yaw: 0.0, height: 0.15 },
        });
        // Free-standing poles (on a concrete bollard base) in the open area.
        for x in [-30.0, 30.0, 75.0] {
            for s in [-1.0, 1.0] {
                l.add_pole([x, s * 20.0], false);
            }
        }

        // Lane arrows (one-way loop around the lot).
        for k in 0..6 {
            let x = -75.0 + 30.0 * k as f64;
            l.arrows.push(Arrow { c: [x, 48.0], yaw: std::f64::consts::PI });
            l.arrows.push(Arrow { c: [x, -48.0], yaw: 0.0 });
        }
        for k in 0..4 {
            let x = -60.0 + 40.0 * k as f64;
            l.arrows.push(Arrow { c: [x, 26.0], yaw: 0.0 });
            l.arrows.push(Arrow { c: [x, -26.0], yaw: std::f64::consts::PI });
        }

        // Central area markings: start box and a dashed centre line.
        l.lines.push(([-84.0, -3.0], [-84.0, 3.0]));
        l.lines.push(([-76.0, -3.0], [-76.0, 3.0]));
        l.lines.push(([-84.0, -3.0], [-76.0, -3.0]));
        l.lines.push(([-84.0, 3.0], [-76.0, 3.0]));

        // Cone slalom along the centre line.
        for k in 0..7 {
            l.cones.push([-55.0 + 10.0 * k as f64, 0.0]);
        }
        l.slalom_cones = l.cones.len();
        // Cone circle for donuts.
        l.circle_centre = [50.0, 0.0];
        l.circle_radius = 10.0;
        for k in 0..16 {
            let a = k as f64 / 16.0 * std::f64::consts::TAU;
            l.cones.push([l.circle_centre[0] + l.circle_radius * a.cos(), l.circle_centre[1] + l.circle_radius * a.sin()]);
        }

        l.spawn = ([-80.0, 0.0], 0.0);
        l
    }

    fn add_island(&mut self, c: [f64; 2], half: [f64; 2], h: f64) {
        self.islands.push((c, half, h));
        self.ground.push(Ground {
            kind: GroundKind::Island,
            feature: Feature::Block { x: c[0], z: c[1], half_x: half[0], half_z: half[1], yaw: 0.0, height: h, edge: SQUARE },
        });
    }

    fn add_pole(&mut self, c: [f64; 2], on_island: bool) {
        self.poles.push((c, 0.25, on_island));
        self.obstacles.push(Obstacle { shape: Shape::Circle { c, r: 0.25 }, kind: ObstacleKind::Pole });
    }

    /// The road surface: flat asphalt at Y = 0 plus every raised feature.
    pub fn terrain(&self) -> Composite {
        let f: Vec<Feature> = self.ground.iter().map(|g| g.feature).collect();
        Composite::new(0.0, &f)
    }

    /// True if the ground point is inside the lot walls.
    pub fn inside(&self, p: [f64; 2]) -> bool {
        p[0].abs() < LOT_HALF_X && p[1].abs() < LOT_HALF_Z
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_physics::Terrain;

    #[test]
    fn terrain_matches_features() {
        let l = Layout::parking_lot();
        let t = l.terrain();
        assert_eq!(t.height(-80.0, 0.0), 0.0, "spawn on flat ground");
        assert!((t.height(0.0, 35.0) - ISLAND_H).abs() < 1e-9);
        assert!((t.height(88.0, 18.0) - SMALL_ISLAND_H).abs() < 1e-9);
        assert!((t.height(-20.0, 48.0) - 0.06).abs() < 1e-6, "bump crest");
        assert!((t.height(17.0, -6.0) - 0.15).abs() < 1e-9, "platform");
        assert!(t.height(9.5, -6.0) > 0.01 && t.height(9.5, -6.0) < 0.05, "ramp foot");
        // Dropped kerb: half-way up at its middle, island height where it meets the island.
        let h = t.height(70.105, 35.0);
        assert!(h > 0.03 && h < 0.07, "dropped kerb mid {h}");
        assert!((t.height(69.97, 35.0) - ISLAND_H).abs() < 1e-6);
        // No step bigger than a few mm along the dropped kerb.
        let mut prev = 0.0;
        for i in 0..400 {
            let x = 70.4 - i as f64 * 0.001;
            let h = t.height(x, 35.0);
            assert!(h >= prev - 0.01, "dip at {x}: {prev} -> {h}");
            prev = h;
        }
        // Cones and the selftest start points are on flat ground.
        for c in &l.cones {
            assert_eq!(t.height(c[0], c[1]), 0.0);
        }
    }
}

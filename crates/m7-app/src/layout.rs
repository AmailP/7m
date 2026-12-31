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
    /// Box on the ground, turned: `half` along its own two axes, the first at `turn` (radians about Y,
    /// 0 = +X). A parked car's (`vehicle_kinds::obstacle`, `Layout::moved`).
    Turned { c: [f64; 2], half: [f64; 2], turn: f64 },
    /// Thick line (guard rail, barrier, wall, building side): points within `r` of the
    /// segment a-b, between the world heights `y[0]` and `y[1]` (a car piece outside that
    /// range passes over or under it; `UNBOUNDED` for any height).
    Segment {
        a: [f64; 2],
        b: [f64; 2],
        r: f64,
        y: [f64; 2],
    },
}

/// Height range of an obstacle that stands at every height.
pub const UNBOUNDED: [f64; 2] = [f64::NEG_INFINITY, f64::INFINITY];

/// Height range of a W-beam guard rail's beam above the rail's base (its road-side
/// ground) [m]: 0.31 m deep, top at about 0.8 m (as drawn). The posts below stand
/// behind the beam on their blockouts and are not a contact of their own.
pub const RAIL_BEAM: [f64; 2] = [0.45, 0.80];
/// Height range of a concrete end barrier above its base [m] (some slack below the base
/// for a base height a little off the car's ground).
pub const BARRIER_Y: [f64; 2] = [-0.5, 1.3];

/// The corners (x, z) of a turned box, in the order of an axis-aligned one's at `turn` 0: (-, -), (+, -),
/// (+, +), (-, +).
pub fn turned_corners(c: [f64; 2], half: [f64; 2], turn: f64) -> [[f64; 2]; 4] {
    let (s, k) = turn.sin_cos();
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| {
        let d = [a * half[0], b * half[1]];
        [c[0] + (d[0] * k + d[1] * s), c[1] + (d[1] * k - d[0] * s)]
    })
}

/// A point (x, z) from the middle of a turned box, along its own axes.
pub fn turned_own(c: [f64; 2], turn: f64, p: [f64; 2]) -> [f64; 2] {
    let ((s, k), d) = (turn.sin_cos(), [p[0] - c[0], p[1] - c[1]]);
    [d[0] * k - d[1] * s, d[0] * s + d[1] * k]
}

/// Broad phase for many obstacles: cells of `CELL` m listing every obstacle whose bounds,
/// grown by `MARGIN`, overlap the cell (in obstacle order). Every obstacle the narrow phase
/// could touch with the car origin in a cell is listed in it. Only cells with an obstacle
/// are held, so places far apart in one frame cost what stands in them, and obstacles
/// appended to the list are added without touching the ones before (`add`).
#[derive(Clone, Debug)]
pub struct ObstacleGrid {
    /// The cells' origin: the least corner of the bounds it was built with.
    x0: f64,
    z0: f64,
    cells: std::collections::HashMap<[i32; 2], Vec<u32>>,
    /// How many obstacles are in it.
    n: usize,
}

impl ObstacleGrid {
    pub const CELL: f64 = 16.0;
    /// How far from an obstacle the car's origin may be with the obstacle still listed [m]: what
    /// the largest outline a car's file may have needs (`contact::MAX_REACH`).
    pub const MARGIN: f64 = 3.5;

    /// (x0, x1, z0, z1) of an obstacle grown by `MARGIN`.
    fn bounds(ob: &Obstacle) -> [f64; 4] {
        let m = Self::MARGIN;
        match ob.shape {
            Shape::Circle { c, r } => [c[0] - r - m, c[0] + r + m, c[1] - r - m, c[1] + r + m],
            Shape::Aabb { c, half } => [
                c[0] - half[0] - m,
                c[0] + half[0] + m,
                c[1] - half[1] - m,
                c[1] + half[1] + m,
            ],
            Shape::Turned { c, half, turn } => {
                let q = turned_corners(c, half, turn);
                let of = |k: usize| (q.iter().map(|p| p[k])).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
                let ((x0, x1), (z0, z1)) = (of(0), of(1));
                [x0 - m, x1 + m, z0 - m, z1 + m]
            }
            Shape::Segment { a, b, r, .. } => [
                a[0].min(b[0]) - r - m,
                a[0].max(b[0]) + r + m,
                a[1].min(b[1]) - r - m,
                a[1].max(b[1]) + r + m,
            ],
        }
    }

    pub fn build(obstacles: &[Obstacle]) -> ObstacleGrid {
        let (mut x0, mut z0) = (f64::INFINITY, f64::INFINITY);
        for ob in obstacles {
            let b = Self::bounds(ob);
            x0 = x0.min(b[0]);
            z0 = z0.min(b[2]);
        }
        if obstacles.is_empty() {
            (x0, z0) = (0.0, 0.0);
        }
        let mut g = ObstacleGrid {
            x0,
            z0,
            cells: Default::default(),
            n: 0,
        };
        g.add(obstacles);
        g
    }

    /// The obstacles appended to `obstacles` since the last `add` (or `build`), put in.
    pub fn add(&mut self, obstacles: &[Obstacle]) {
        for (i, ob) in obstacles.iter().enumerate().skip(self.n) {
            let b = Self::bounds(ob);
            let ([i0, k0], [i1, k1]) = (self.cell(b[0], b[2]), self.cell(b[1], b[3]));
            for k in k0..=k1 {
                for ix in i0..=i1 {
                    self.cells.entry([ix, k]).or_default().push(i as u32);
                }
            }
        }
        self.n = obstacles.len();
    }

    /// Obstacle `i`, which was `from`, is `to` now.
    fn moved(&mut self, i: u32, from: &Obstacle, to: &Obstacle) {
        let over = |g: &Self, ob| {
            let b = Self::bounds(ob);
            (g.cell(b[0], b[2]), g.cell(b[1], b[3]))
        };
        let (old, new) = (over(self, from), over(self, to));
        if old == new {
            return;
        }
        let cells = |([i0, k0], [i1, k1]): ([i32; 2], [i32; 2])| (k0..=k1).flat_map(move |k| (i0..=i1).map(move |ix| [ix, k]));
        for c in cells(old) {
            if let Some(v) = self.cells.get_mut(&c) {
                v.retain(|&o| o != i);
            }
        }
        for c in cells(new) {
            let v = self.cells.entry(c).or_default();
            if let Err(at) = v.binary_search(&i) {
                v.insert(at, i);
            }
        }
    }

    fn cell(&self, x: f64, z: f64) -> [i32; 2] {
        [x - self.x0, z - self.z0].map(|d| (d / Self::CELL).floor() as i32)
    }

    /// Obstacles that may touch a car whose origin is at (x, z), in obstacle order.
    pub fn query(&self, x: f64, z: f64) -> &[u32] {
        self.cells.get(&self.cell(x, z)).map_or(&[], |v| v)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObstacleKind {
    Wall,
    Pole,
    /// Shrub on an island (solid, like a pole).
    Shrub,
    ParkedCar,
    /// Road scene: W-beam guard rail on posts (compliant, see `contact`).
    Rail,
    /// Road scene: concrete barrier (New-Jersey profile, end barriers; rigid).
    Barrier,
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

/// A vehicle parked nose-in in a bay of the lot: one of the real-road scenes' parked
/// vehicles (`vehicles`), standing on its collider's box.
#[derive(Clone, Copy, Debug)]
pub struct ParkedCar {
    /// The bay's spot as first laid out: the collider's centre moved across the bay by up
    /// to 0.15 m (where the self-test aims and looks for free bays; kept so its lines stay
    /// as recorded).
    pub c: [f64; 2],
    /// Heading of the parked car's nose, radians about Y (0 = +X).
    pub yaw: f64,
    pub kind: crate::vehicle_kinds::VehicleKind,
    /// Palette colour (`vehicle_kinds::PALETTE`).
    pub colour: usize,
    /// Where the vehicle's footprint centre stands: its tail on the aisle end of the
    /// collider's box (`PARKED_HALF`), so the end a car can reach from the aisle is where
    /// the box's is (`lot_vehicle`).
    pub at: [f64; 2],
}

/// Half extents of a parked car's collider in the lot (across the bay, along it) [m]:
/// the box the stand-in car had, kept so the obstacles do not change; how a car that is hit
/// moves goes by its kind's own figures. The kinds parked here fit it (`lot_vehicle`).
pub const PARKED_HALF: [f64; 2] = [0.92, 2.12];

/// The kind and colour of the `n`-th parked car of the lot, from its own hash (the lot's random
/// sequence is left as it was). None: no kind is parked here.
///
/// Which kinds and how often is in their files (`cars::game::Parked::lot`): the game's are the
/// real-road scenes' parked kinds whose footprint fits the collider box (`PARKED_HALF`, 1.84 x
/// 4.24 m), the van (1.72 x 4.28 m) and the saloon (1.70 x 4.34 m) flush with the box's aisle end and
/// 4 and 10 cm past its far end, the sports saloon (1.59 x 3.89 m) flush at the aisle end and 0.35 m
/// short of the far end; the far end lies against the kerb or wall (0.18 m and more away from the
/// longest body), where nothing can drive. The hatchback and the city car are left out: 0.85 m and
/// more short of the box. The box's sides stand 6 to 12 cm beyond the bodies (the mirrors). Their
/// shares are the scenes' parked mix of these three kinds (`parking::Ctx::pick`: of all parked
/// vehicles 20 % saloons, 15 % vans, 10 % sports saloons), scaled to sum to one.
pub fn lot_vehicle(n: usize) -> Option<(crate::vehicle_kinds::VehicleKind, usize)> {
    let u = crate::blend::hash(n as i64, 0x107) as f64;
    let kind = crate::vehicle_kinds::drawn(&crate::vehicle_kinds::in_the_lot(), u)?;
    let colours = kind.colours();
    let v = crate::blend::hash(n as i64, 0x2c1);
    Some((kind, ((v * colours as f32) as usize).min(colours - 1)))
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
    /// The lot's own cones are the first `lot_cones` entries of `cones` (the yard's
    /// follow; the circuit has none).
    pub lot_cones: usize,
    pub circle_centre: [f64; 2],
    pub circle_radius: f64,
    pub spawn: ([f64; 2], f64),
    /// Named start points for `--at NAME` (name, position (x, z) [m], yaw [rad] as `spawn`'s,
    /// not `--at X,Z,YAW`'s degrees): the scene's own list, which `--help` and `--at`'s
    /// error message show. In the lot: the training area's (`training::Area::start`); a road
    /// scene's places are its own (`Sim::place_at`), and `sim::start_names` lists the lot's only.
    pub starts: Vec<(String, [f64; 2], f64)>,
    /// Wall thickness and height (for drawing).
    pub wall_thickness: f64,
    /// Broad phase over `obstacles` (road scenes; the lot scans its few obstacles).
    pub grid: Option<ObstacleGrid>,
    /// The lot's places outside its walls, in the order the terrain asks them (the
    /// training area, then the challenges' ground): read from the lot's record with the
    /// rest (`parking_lot`, `lot_record`). Empty for a road scene.
    pub lot_areas: Vec<crate::training::Area>,
    /// Per cone of `cones`, placed with a brick (the lot's props in the world scene:
    /// `world_store`): the box it is kept in and whether it is out from the start. Empty on the lot, whose cones are kept
    /// in their spot's place (`place_bounds`) and whose first `lot_cones` are out.
    pub placed_cones: Vec<([f64; 4], bool)>,
    /// The lot placed at sea in the world scene (`world_store`, the piece named
    /// `lot_brick::LOT`): where it lies and where its props start in `cones`. None on
    /// the lot scene itself.
    pub lot_props: Option<LotProps>,
}

/// The lot's props in a world scene's layout: placed by `at` (the placement of the piece
/// of brick `brick` they were put by), from cone `first` on, its own `own` cones first
/// (out) and then its challenges' in the table's order, as on the lot from cone 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LotProps {
    pub brick: u64,
    pub at: crate::lot_brick::Placement,
    pub first: usize,
    pub own: usize,
}

impl LotProps {
    /// Where the lot's courses' cones start in the layout's list (`courses::courses`).
    pub fn courses_from(&self) -> usize {
        self.first + self.own
    }
}

/// The lot's rows of bays: (z of the bay mouth, z of the bay back, x range).
pub fn bay_rows() -> Vec<(f64, f64, f64, f64)> {
    let hz = LOT_HALF_Z;
    let mut rows: Vec<(f64, f64, f64, f64)> = Vec::new();
    for s in [-1.0, 1.0] {
        // Along the wall.
        rows.push((s * (hz - 0.3 - BAY_DEPTH), s * (hz - 0.3), -91.0, 91.0));
        // Either side of the long island.
        rows.push((s * 41.5, s * 36.5, -68.9, 68.9));
        rows.push((s * 28.5, s * 33.5, -68.9, 68.9));
    }
    rows
}

/// The lot's parked cars, in its own metres.
pub fn lot_cars() -> &'static [ParkedCar] {
    static CARS: std::sync::OnceLock<Vec<ParkedCar>> = std::sync::OnceLock::new();
    CARS.get_or_init(|| Layout::parking_lot().parked)
}

impl Layout {
    /// Obstacle `o` (a parked car that was pushed) stands as `shape` now.
    pub fn moved(&mut self, o: u32, shape: Shape) {
        let ob = &mut self.obstacles[o as usize];
        let from = *ob;
        ob.shape = shape;
        let to = *ob;
        if let Some(g) = &mut self.grid {
            g.moved(o, &from, &to);
        }
    }

    /// Cone `i` of `cones` standing on its spot, on `terrain`'s ground, kept in its box: a
    /// placed one's (`placed_cones`), else its spot's place (`Cone::on_spot`).
    pub fn cone_on_spot(&self, i: usize, terrain: &dyn m7_physics::Terrain) -> crate::cones::Cone {
        let at = self.cones[i];
        match self.placed_cones.get(i) {
            Some(&(bounds, _)) => crate::cones::Cone::new(at, terrain.height(at[0], at[1]), bounds),
            None => crate::cones::Cone::on_spot(at, terrain),
        }
    }

    /// Whether cone `i` is out from the start (a brick's says so; the lot's first
    /// `lot_cones`).
    pub fn cone_out(&self, i: usize) -> bool {
        self.placed_cones.get(i).map_or(i < self.lot_cones, |c| c.1)
    }

    /// The parking lot with the places round it, as read from the lot's record
    /// (`lot_record`), which is written from the builders (`built_lot`, `terrain_built`)
    /// once a run and read back once; every call gets its own copy.
    pub fn parking_lot() -> Layout {
        static LOT: std::sync::OnceLock<(Layout, Vec<crate::training::Area>)> =
            std::sync::OnceLock::new();
        let (layout, areas) = LOT.get_or_init(|| {
            let (l, areas) = crate::lot_record::read(crate::lot_record::of_today())
                .unwrap_or_else(|e| panic!("the lot's record: {e}"));
            (l.with_challenges(), areas)
        });
        Layout {
            lot_areas: areas.clone(),
            ..layout.clone()
        }
    }

    /// The parking lot as the code builds it (obstacles, cones, parked cars, paint, raised
    /// ground, starts), from which the lot's record is written (`lot_record`). Its places
    /// are not in it (`lot_areas` empty): `terrain_built` gives them.
    pub fn built_lot() -> Layout {
        let mut l = Layout {
            wall_thickness: 0.6,
            ..Default::default()
        };
        let (hx, hz, t) = (LOT_HALF_X, LOT_HALF_Z, l.wall_thickness);

        // Perimeter walls (low concrete), with gates out to the places outside: the
        // west one to the training area (`training`), the east one to the circuit
        // (`circuit`), the south one's east end to the yard (`test_yard`). Each wall's
        // first part here, in the wall's place in the list, its part past the gate at
        // the end, so every other obstacle keeps its index.
        let gate = crate::training::GATE_Z;
        let west_north = (-hz - t + gate[0]) / 2.0;
        let (east_gate, south_gate) = (crate::circuit::GATE_Z, crate::test_yard::GATE_X);
        for (c, half) in [
            (
                [(-hx - t + south_gate[0]) / 2.0, hz + t / 2.0],
                [(south_gate[0] + hx + t) / 2.0, t / 2.0],
            ),
            ([0.0, -hz - t / 2.0], [hx + t, t / 2.0]),
            (
                [hx + t / 2.0, (-hz - t + east_gate[0]) / 2.0],
                [t / 2.0, (east_gate[0] + hz + t) / 2.0],
            ),
            (
                [-hx - t / 2.0, west_north],
                [t / 2.0, (gate[0] + hz + t) / 2.0],
            ),
        ] {
            l.obstacles.push(Obstacle {
                shape: Shape::Aabb { c, half },
                kind: ObstacleKind::Wall,
            });
        }

        // Deterministic pseudo-random sequence for parked cars.
        let mut seed: u64 = 0x5EED_CA7E;
        let mut rnd = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f64) / ((1u64 << 31) as f64)
        };

        for (mouth, back, x0, x1) in bay_rows() {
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
                    let yaw = if dir > 0.0 {
                        -std::f64::consts::FRAC_PI_2
                    } else {
                        std::f64::consts::FRAC_PI_2
                    };
                    // (The stand-in's colour draw, kept so the sequence after it does
                    // not change; the kind and colour come from `lot_vehicle`.)
                    let _ = rnd();
                    let off = (rnd() - 0.5) * 0.3;
                    let Some((kind, colour)) = lot_vehicle(l.parked.len()) else {
                        continue;
                    };
                    let len = crate::vehicle_kinds::spec(kind).length as f64;
                    let tail = zc - dir * PARKED_HALF[1];
                    l.parked.push(ParkedCar {
                        c: [x + off, zc],
                        yaw,
                        kind,
                        colour,
                        at: [x, tail + dir * 0.5 * len],
                    });
                    l.obstacles.push(Obstacle {
                        shape: Shape::Aabb {
                            c: [x, zc],
                            half: PARKED_HALF,
                        },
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
                l.obstacles.push(Obstacle {
                    shape: Shape::Circle { c: p, r: 0.45 },
                    kind: ObstacleKind::Shrub,
                });
            }
            // Dropped kerb (0.25 m chamfer ramp, 2.4 m wide): east end of the north island,
            // west end of the south island.
            let (x_end, yaw) = if s > 0.0 {
                (70.0 + 0.105, std::f64::consts::PI)
            } else {
                (-70.0 - 0.105, 0.0)
            };
            l.ground.push(Ground {
                kind: GroundKind::DroppedKerb,
                feature: Feature::Ramp {
                    x: x_end,
                    z: c[1],
                    half_x: 0.155,
                    half_z: 1.2,
                    yaw,
                    height: ISLAND_H,
                },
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
                feature: Feature::Block {
                    x: 21.0,
                    z: s * 10.5,
                    half_x: 7.0,
                    half_z: 0.45,
                    yaw: 0.0,
                    height: 0.045,
                    edge: Edge::Chamfer { width: 0.06 },
                },
            });
        }
        // Speed bumps across the lanes (sine, 60 mm, 0.9 m long, full lane width).
        for (x, zc, hz) in [(-20.0, 48.2, 6.2), (20.0, -48.2, 6.2), (-45.0, -20.3, 8.0)] {
            l.ground.push(Ground {
                kind: GroundKind::SpeedBump,
                feature: Feature::Bump {
                    x,
                    z: zc,
                    half_x: 0.45,
                    half_z: hz,
                    yaw: 0.0,
                    height: 0.06,
                    profile: BumpProfile::Sine,
                    side: 0.3,
                },
            });
        }
        // Loading platform (150 mm, square sides) with a 3 m ramp up its west side.
        l.ground.push(Ground {
            kind: GroundKind::Platform,
            feature: Feature::Block {
                x: 17.0,
                z: -6.0,
                half_x: 5.0,
                half_z: 3.0,
                yaw: 0.0,
                height: 0.15,
                edge: SQUARE,
            },
        });
        l.ground.push(Ground {
            kind: GroundKind::PlatformRamp,
            feature: Feature::Ramp {
                x: 10.52,
                z: -6.0,
                half_x: 1.5,
                half_z: 3.0,
                yaw: 0.0,
                height: 0.15,
            },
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
            l.arrows.push(Arrow {
                c: [x, 48.0],
                yaw: std::f64::consts::PI,
            });
            l.arrows.push(Arrow {
                c: [x, -48.0],
                yaw: 0.0,
            });
        }
        for k in 0..4 {
            let x = -60.0 + 40.0 * k as f64;
            l.arrows.push(Arrow {
                c: [x, 26.0],
                yaw: 0.0,
            });
            l.arrows.push(Arrow {
                c: [x, -26.0],
                yaw: std::f64::consts::PI,
            });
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
            l.cones.push([
                l.circle_centre[0] + l.circle_radius * a.cos(),
                l.circle_centre[1] + l.circle_radius * a.sin(),
            ]);
        }

        l.spawn = ([-80.0, 0.0], 0.0);
        // The west wall's south part, past the gate.
        l.obstacles.push(Obstacle {
            shape: Shape::Aabb {
                c: [-hx - t / 2.0, (gate[1] + hz + t) / 2.0],
                half: [t / 2.0, (hz + t - gate[1]) / 2.0],
            },
            kind: ObstacleKind::Wall,
        });
        // The east wall past the circuit's gate, the south wall past the yard's gate.
        for (c, half) in [
            (
                [hx + t / 2.0, (east_gate[1] + hz + t) / 2.0],
                [t / 2.0, (hz + t - east_gate[1]) / 2.0],
            ),
            (
                [(south_gate[1] + hx + t) / 2.0, hz + t / 2.0],
                [(hx + t - south_gate[1]) / 2.0, t / 2.0],
            ),
        ] {
            l.obstacles.push(Obstacle {
                shape: Shape::Aabb { c, half },
                kind: ObstacleKind::Wall,
            });
        }
        // The circuit's start/finish posts; the yard's cones and parked cars
        // (after every cone and obstacle of the lot's own).
        let circuit = crate::circuit::Circuit::shared();
        for &c in &circuit.posts {
            l.obstacles.push(Obstacle {
                shape: Shape::Circle {
                    c,
                    r: crate::circuit::POST_R,
                },
                kind: ObstacleKind::Pole,
            });
        }
        // (The challenges' cones come after the lot's, from their files: `with_challenges`.)
        l.lot_cones = l.cones.len();
        let yard = crate::test_yard::TestYard::shared();
        for &(c, yaw) in &yard.parked {
            // As the lot's: kind and colour from `lot_vehicle`, the tail on the box's
            // end towards the aisle (the nose's other end), the box the stand-in's.
            let Some((kind, colour)) = lot_vehicle(l.parked.len()) else {
                break;
            };
            let len = crate::vehicle_kinds::spec(kind).length as f64;
            let fwd = [yaw.cos(), -yaw.sin()];
            let off = 0.5 * len - PARKED_HALF[1];
            l.parked.push(ParkedCar {
                c,
                yaw,
                kind,
                colour,
                at: [c[0] + fwd[0] * off, c[1] + fwd[1] * off],
            });
            l.obstacles.push(Obstacle {
                shape: Shape::Aabb {
                    c,
                    half: PARKED_HALF,
                },
                kind: ObstacleKind::ParkedCar,
            });
        }
        // What stands solid on the Scrub Loop's land (trees, rocks, the rail, the hut):
        // after every obstacle there was before them, so those keep their places.
        for &shape in &circuit.solids {
            l.obstacles.push(Obstacle {
                shape,
                kind: match shape {
                    Shape::Circle { .. } => ObstacleKind::Pole,
                    _ => ObstacleKind::Wall,
                },
            });
        }
        // The named start points (`--at`): the training area's (`offroad`, `ramp-20`,
        // ...), then each challenge's in the table's order (`challenges`): the Scrub
        // Loop's (`circuit`, `circuit-climb`, ...) and the Test Yard's (`yard`,
        // `yard-park`, ...).
        let area = crate::training::Area::shared();
        l.starts = area
            .start_names()
            .into_iter()
            .filter_map(|n| area.start(n).map(|(p, yaw)| (n.to_string(), p, yaw)))
            .collect();
        l
    }

    /// The lot with its challenges' cones and named starts added from their files
    /// (`challenge_file::lot`): the cones after the lot's own, the starts after the training
    /// area's, each challenge's in the table's order (`challenges`; `courses::courses` gives
    /// each course its cones' offset in this list). The lot's record holds the lot's own
    /// only.
    pub(crate) fn with_challenges(mut self) -> Layout {
        for course in crate::courses::courses(self.lot_cones) {
            self.cones.extend(course.cones.iter().copied());
        }
        for (_, ch) in crate::challenges::Place::lot() {
            self.starts.extend((ch.starts)());
        }
        self
    }

    fn add_island(&mut self, c: [f64; 2], half: [f64; 2], h: f64) {
        self.islands.push((c, half, h));
        self.ground.push(Ground {
            kind: GroundKind::Island,
            feature: Feature::Block {
                x: c[0],
                z: c[1],
                half_x: half[0],
                half_z: half[1],
                yaw: 0.0,
                height: h,
                edge: SQUARE,
            },
        });
    }

    fn add_pole(&mut self, c: [f64; 2], on_island: bool) {
        self.poles.push((c, 0.25, on_island));
        self.obstacles.push(Obstacle {
            shape: Shape::Circle { c, r: 0.25 },
            kind: ObstacleKind::Pole,
        });
    }

    /// The road surface: flat asphalt at Y = 0 plus every raised feature, and the
    /// places outside the walls: the training area (west), then the challenges' ground
    /// in the table's order (`challenges`): the circuit (east), the yard (south).
    /// The places are the layout's own (`lot_areas`: the lot's record's; none in a road
    /// scene).
    pub fn terrain(&self) -> crate::training::LotTerrain {
        let f: Vec<Feature> = self.ground.iter().map(|g| g.feature).collect();
        crate::training::LotTerrain {
            lot: Composite::new(0.0, &f),
            areas: self.lot_areas.clone(),
        }
    }

    /// `terrain` with the places as the code builds them (the training area's and the
    /// challenges' statics), from which the lot's record is written (`lot_record`).
    pub fn terrain_built(&self) -> crate::training::LotTerrain {
        let f: Vec<Feature> = self.ground.iter().map(|g| g.feature).collect();
        crate::training::LotTerrain {
            lot: Composite::new(0.0, &f),
            areas: std::iter::once(crate::training::Area::shared().clone())
                .chain(crate::challenges::Place::lot().map(|(_, ch)| (ch.area)().clone()))
                .collect(),
        }
    }

    /// A real-road scene: its guard rails, end barriers, walls and buildings to hit (each
    /// with the height range it stands in), and its start pose. The ground is the scene's
    /// own terrain (not `terrain()`).
    pub fn road(scene: &m7_scene::Scene) -> Layout {
        use m7_scene::format::{roof, wall};
        let mut l = Layout::default();
        // Rails: the beam (`RAIL_BEAM` above their base); barriers `BARRIER_Y`.
        for (lines, r, range, kind) in [
            (&scene.rails, 0.12, RAIL_BEAM, ObstacleKind::Rail),
            (&scene.barriers, 0.35, BARRIER_Y, ObstacleKind::Barrier),
        ] {
            for line in lines {
                for w in line.pts.windows(2) {
                    let (a, b) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
                    if (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-6 {
                        let y = [
                            w[0][1].min(w[1][1]) + range[0],
                            w[0][1].max(w[1][1]) + range[1],
                        ];
                        l.obstacles.push(Obstacle {
                            shape: Shape::Segment { a, b, r, y },
                            kind,
                        });
                    }
                }
            }
        }
        // Walls: foot to top; a retaining wall's top is level with the ground above it, so
        // its range ends 0.25 m below the top (a car up there drives past it).
        for wl in &scene.walls {
            if wl.kind == wall::TERRACE {
                // Hillside terrace walls are drawn only (see `wall::TERRACE`).
                continue;
            }
            for i in 0..wl.pts.len().saturating_sub(1) {
                let (a, b) = (wl.pts[i], wl.pts[i + 1]);
                if (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6 {
                    continue;
                }
                let lo = wl.foot[i].min(wl.foot[i + 1]);
                let mut hi = wl.top[i].max(wl.top[i + 1]);
                if wall::holds_ground(wl.kind) {
                    hi -= 0.25;
                }
                l.obstacles.push(Obstacle {
                    shape: Shape::Segment {
                        a,
                        b,
                        r: 0.5 * wl.thick,
                        y: [lo, hi],
                    },
                    kind: ObstacleKind::Wall,
                });
            }
        }
        // Buildings: each side from the foot to the roof top; open shelters: their posts.
        for bd in &scene.buildings {
            let y = [bd.foot, bd.floor + bd.height + bd.roof_h];
            if bd.roof == roof::SHELTER {
                for p in m7_scene::shapes::shelter_posts(bd) {
                    l.obstacles.push(Obstacle {
                        shape: Shape::Segment {
                            a: p,
                            b: p,
                            r: 0.15,
                            y,
                        },
                        kind: ObstacleKind::Wall,
                    });
                }
                continue;
            }
            let n = bd.pts.len();
            for i in 0..n {
                let (a, b) = (bd.pts[i], bd.pts[(i + 1) % n]);
                if (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-6 {
                    l.obstacles.push(Obstacle {
                        shape: Shape::Segment { a, b, r: 0.1, y },
                        kind: ObstacleKind::Wall,
                    });
                }
            }
        }
        l.grid = Some(ObstacleGrid::build(&l.obstacles));
        l.spawn = ([scene.start[0], scene.start[1]], scene.start[2]);
        l
    }

    /// The layout of a made-up place: `road` plus the colliders of its parked vehicles
    /// (`parking`, `vehicle_kinds::obstacle`).
    #[cfg(test)]
    pub fn road_scene(road: &crate::scene::RoadScene) -> Layout {
        let mut l = Layout::road(&road.scene);
        l.obstacles.extend(road.parked.iter().map(|p| crate::vehicle_kinds::obstacle(p.kind, p.c, p.yaw)));
        l.grid = Some(ObstacleGrid::build(&l.obstacles));
        l
    }

    /// True if the ground point is inside the lot walls.
    pub fn inside(&self, p: [f64; 2]) -> bool {
        p[0].abs() < LOT_HALF_X && p[1].abs() < LOT_HALF_Z
    }
}

/// The bounds (x0, x1, z0, z1) of the place a ground spot is in: the Test Yard's or the
/// Scrub Loop's when inside theirs, else the lot's (between its walls' inner faces).
pub fn place_bounds(at: [f64; 2]) -> [f64; 4] {
    let inside = |b: [f64; 4]| at[0] >= b[0] && at[0] <= b[1] && at[1] >= b[2] && at[1] <= b[3];
    if inside(crate::test_yard::BOUNDS) {
        crate::test_yard::BOUNDS
    } else if inside(crate::circuit::BOUNDS) {
        crate::circuit::BOUNDS
    } else {
        [-LOT_HALF_X, LOT_HALF_X, -LOT_HALF_Z, LOT_HALF_Z]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_physics::Terrain;

    /// Obstacles of every shape in a 200 m square round `at`, spread by a fixed rule.
    fn some_obstacles(at: [f64; 2]) -> Vec<Obstacle> {
        let model = Layout::parking_lot().obstacles[0];
        (0..60)
            .map(|i| {
                let f = |k: usize| ((i * k) % 200) as f64 - 100.0;
                let c = [at[0] + f(37), at[1] + f(53)];
                let shape = match i % 3 {
                    0 => Shape::Circle { c, r: 0.3 },
                    1 => Shape::Aabb {
                        c,
                        half: [2.0, 9.0],
                    },
                    _ => Shape::Segment {
                        a: c,
                        b: [c[0] + f(17), c[1] + f(29)],
                        r: 0.2,
                        y: [0.0, 1.0],
                    },
                };
                Obstacle { shape, ..model }
            })
            .collect()
    }

    /// Two places 190 km apart in one frame: the grid holds the squares with something in
    /// them, adding the second place's obstacles later gives what building with all of
    /// them gives, and every obstacle whose bounds hold a point is listed there, in order.
    #[test]
    fn the_obstacle_grid_holds_only_squares_with_something() {
        let mut all = some_obstacles([0.0, 0.0]);
        let mut grown = ObstacleGrid::build(&all);
        let near = grown.cells.len();
        all.extend(some_obstacles([-150_000.0, 120_000.0]));
        grown.add(&all);
        assert!(
            grown.cells.len() <= 3 * near,
            "{} squares, {near} for one place",
            grown.cells.len()
        );
        let whole = ObstacleGrid::build(&all);
        for at in [[0.0, 0.0], [-150_000.0, 120_000.0]] {
            for i in -30..=30 {
                for k in -30..=30 {
                    let p = [at[0] + 5.0 * i as f64, at[1] + 5.0 * k as f64];
                    let touching: Vec<u32> = (0..all.len() as u32)
                        .filter(|&o| {
                            let b = ObstacleGrid::bounds(&all[o as usize]);
                            p[0] >= b[0] && p[0] <= b[1] && p[1] >= b[2] && p[1] <= b[3]
                        })
                        .collect();
                    for g in [&grown, &whole] {
                        let got = g.query(p[0], p[1]);
                        assert!(
                            got.windows(2).all(|w| w[0] < w[1]),
                            "out of order at {p:?}: {got:?}"
                        );
                        assert!(
                            touching.iter().all(|o| got.contains(o)),
                            "{p:?}: {got:?} lacks one of {touching:?}"
                        );
                    }
                }
            }
        }
        assert!(whole.query(50_000.0, 50_000.0).is_empty());
    }

    #[test]
    fn place_bounds_by_spot() {
        assert_eq!(
            place_bounds([0.0, 0.0]),
            [-LOT_HALF_X, LOT_HALF_X, -LOT_HALF_Z, LOT_HALF_Z]
        );
        assert_eq!(place_bounds([50.0, 100.0]), crate::test_yard::BOUNDS);
        assert_eq!(place_bounds([200.0, 0.0]), crate::circuit::BOUNDS);
        // The yard and the loop meet on the line x = 100.6 (the lot's east wall's outer
        // face): on it the yard's where the two overlap in z, the loop's just east of it
        // and south of the yard.
        assert_eq!(crate::test_yard::BOUNDS[1], 100.6);
        assert_eq!(crate::circuit::BOUNDS[0], 100.6);
        assert_eq!(place_bounds([100.6, 100.0]), crate::test_yard::BOUNDS);
        assert_eq!(place_bounds([100.61, 100.0]), crate::circuit::BOUNDS);
        assert_eq!(place_bounds([100.6, 0.0]), crate::circuit::BOUNDS);
        // A spot in neither place (east of the yard, north of the loop) gets the lot's.
        assert_eq!(
            place_bounds([300.0, 200.0]),
            [-LOT_HALF_X, LOT_HALF_X, -LOT_HALF_Z, LOT_HALF_Z]
        );
    }

    #[test]
    fn terrain_matches_features() {
        let l = Layout::parking_lot();
        let t = l.terrain();
        assert_eq!(t.height(-80.0, 0.0), 0.0, "spawn on flat ground");
        assert!((t.height(0.0, 35.0) - ISLAND_H).abs() < 1e-9);
        assert!((t.height(88.0, 18.0) - SMALL_ISLAND_H).abs() < 1e-9);
        assert!((t.height(-20.0, 48.0) - 0.06).abs() < 1e-6, "bump crest");
        assert!((t.height(17.0, -6.0) - 0.15).abs() < 1e-9, "platform");
        assert!(
            t.height(9.5, -6.0) > 0.01 && t.height(9.5, -6.0) < 0.05,
            "ramp foot"
        );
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
        for c in l.cones.iter().filter(|c| l.inside(**c)) {
            assert_eq!(t.height(c[0], c[1]), 0.0);
        }
    }
}

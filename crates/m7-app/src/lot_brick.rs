//! The lot in the world: its ground, its obstacles and its cones where a set of bricks says it
//! stands (`metadata/grounds/`: a name and a point), on the level platform there
//! (`docs/developing.md`, "Where a ground of the game's own stands").
//!
//! The lot is one exact piece of ground: its placement (an offset added to its own metres to give
//! the frame's, a lift added to its heights), its outline in its own metres, its raised features
//! over a flat base (the physics' `Feature`s), and its places (node lattices and height fields with
//! their soils, `training::Area`), which answer before the ground inside their bounds. It answers in
//! the world's physics before the bricks' ground (`m7_scene::world::Exact`), and its obstacles come
//! once, in one block in their written order (the contact model keys its memory by index;
//! `world_store`). All of it is the lot's own record (`Layout::parking_lot`): a set says where, and
//! the game what.
//!
//! The offset is a whole number of metres (and the half of the lot's middle), so a point of the frame
//! goes to the lot's own metres and back without a rounding that is felt. It is never turned: the lot
//! lies along its region's frame wherever it stands.
//!
//! Cones are loose props: the lot's own and its challenges', placed with it (`props`,
//! `world_store`). It is drawn there by `world::sync_lot_on_bricks`, and its ground feels and sounds as
//! the lot's (`Sim::lot_here`).

use crate::layout::{Obstacle, Shape};
use crate::training::{Area, LotTerrain};
use m7_physics::{Composite, Feature};
use std::sync::Arc;

/// Where a piece's own metres lie in the frame: x and z plus `offset`, heights plus
/// `lift`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub offset: [f64; 2],
    pub lift: f64,
}

impl Placement {
    pub fn to_frame(&self, p: [f64; 2]) -> [f64; 2] {
        [p[0] + self.offset[0], p[1] + self.offset[1]]
    }
    /// A box (x0, x1, z0, z1) of its own metres in the frame's.
    pub fn box_to_frame(&self, b: [f64; 4]) -> [f64; 4] {
        [
            b[0] + self.offset[0],
            b[1] + self.offset[0],
            b[2] + self.offset[1],
            b[3] + self.offset[1],
        ]
    }
}

/// An exact piece of ground (see the module's words).
#[derive(Clone, Debug)]
pub struct Piece {
    pub at: Placement,
    /// Its outline in its own metres (x0, x1, z0, z1): it answers inside it.
    pub outline: [f64; 4],
    /// What the game puts on it by name (`LOT`), empty for nothing.
    pub name: String,
    /// The ground: its flat base's height and its raised features.
    pub base: f64,
    pub features: Vec<Feature>,
    /// The places, in the order they are asked.
    pub places: Vec<Area>,
}

impl Piece {
    /// Its terrain in its own metres: the places first, then the ground.
    pub fn terrain(&self) -> LotTerrain {
        LotTerrain {
            lot: Composite::new(self.base, &self.features),
            areas: self.places.clone(),
        }
    }
}

/// The name of the piece that carries the lot: its props, its drawing, its feel.
pub const LOT: &str = "lot";

/// A loose cone placed in the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConeSpot {
    pub at: [f64; 2],
    /// The box it is kept in (x0, x1, z0, z1).
    pub bounds: [f64; 4],
    /// Out from the start (else only while a run has it out).
    pub out: bool,
}

/// The lot's props, its own cones and its challenges' (`Layout::parking_lot`'s cones, the
/// lot's first and out, then the challenges' in the table's order, so the courses' offsets
/// in the list hold), each kept in its spot's place: placed by `at` into the frame.
pub fn props(at: Placement) -> Vec<ConeSpot> {
    let lot = crate::layout::Layout::parking_lot();
    lot.cones
        .iter()
        .enumerate()
        .map(|(i, &c)| ConeSpot {
            at: at.to_frame(c),
            bounds: at.box_to_frame(crate::layout::place_bounds(c)),
            out: i < lot.lot_cones,
        })
        .collect()
}

/// What bricks carry of the game's own, placed in the frame.
pub struct Placed {
    /// The exact pieces, each with its terrain built once.
    pub pieces: Vec<(Piece, Arc<LotTerrain>)>,
    /// The obstacles, in their written order, in the frame's metres.
    pub obstacles: Vec<Obstacle>,
}

impl Placed {
    /// The exact pieces for the world's physics, known by `key` (and their place in the
    /// list after it).
    pub fn exact(&self, key: u64) -> Vec<m7_scene::world::Exact> {
        self.pieces
            .iter()
            .enumerate()
            .map(|(k, (p, t))| m7_scene::world::Exact {
                key: key.wrapping_add(k as u64),
                name: p.name.clone(),
                frame_box: p.at.box_to_frame(p.outline),
                offset: p.at.offset,
                lift: p.at.lift,
                terrain: t.clone(),
            })
            .collect()
    }
}

/// An obstacle of its own metres placed in the frame (a segment's height range lifted).
pub fn placed_obstacle(at: Placement, o: &Obstacle) -> Obstacle {
    let shape = match o.shape {
        Shape::Circle { c, r } => Shape::Circle {
            c: at.to_frame(c),
            r,
        },
        Shape::Aabb { c, half } => Shape::Aabb {
            c: at.to_frame(c),
            half,
        },
        Shape::Turned { c, half, turn } => Shape::Turned {
            c: at.to_frame(c),
            half,
            turn,
        },
        Shape::Segment { a, b, r, y } => Shape::Segment {
            a: at.to_frame(a),
            b: at.to_frame(b),
            r,
            y: [y[0] + at.lift, y[1] + at.lift],
        },
    };
    Obstacle {
        shape,
        kind: o.kind,
    }
}

/// The lot's middle in its own metres: the places reach x -275 to 520 and z -165 to 245.
pub const DECK_CENTRE: [f64; 2] = [122.5, 40.0];
/// Its size [m]: 7.5 m beyond the outermost places along x, 5 m along z.
pub const DECK_SIZE: [f64; 2] = [810.0, 420.0];

/// Its outline in the lot's metres (x0, x1, z0, z1).
pub fn deck() -> [f64; 4] {
    let (c, s) = (DECK_CENTRE, DECK_SIZE);
    [
        c[0] - 0.5 * s[0],
        c[0] + 0.5 * s[0],
        c[1] - 0.5 * s[1],
        c[1] + 0.5 * s[1],
    ]
}

// ---------------------------------------------------------------------------------------
// Where the lot stands in a set of two folders: `metadata/grounds/` says it.

/// The lot's own metres to the frame's, its middle at `p` of the frame to the whole metre.
fn offset_of(p: [f64; 2]) -> [f64; 2] {
    [p[0].round() - DECK_CENTRE[0], p[1].round() - DECK_CENTRE[1]]
}

/// The point `p` of the lot's own metres on the earth (a direction, S2's axes), the lot's middle at
/// `at` (latitude, longitude): where it is in the world, for the lot built in (`about::lot`).
pub fn on_earth(at: [f64; 2], p: [f64; 2]) -> [f64; 3] {
    let f = m7_open_format::frame_of(m7_scene::s2cell::Cell::of_latlon(at[0], at[1], m7_scene::object::LEVEL));
    let o = offset_of(f.local_of(m7_scene::s2cell::xyz_of_latlon(at[0], at[1])));
    f.xyz(p[0] + o[0], p[1] + o[1])
}

/// The lot at the point its set gives, on the level platform there, in its region's frame.
pub struct Standing {
    pub at: Placement,
    /// The point as the set gives it: latitude, longitude [deg].
    pub given: [f64; 2],
    /// The brick of that point: what the lot puts there once is known by it.
    pub home: m7_scene::s2cell::Cell,
    /// Its ground and obstacles, made when the first brick under it is read.
    placed: std::sync::OnceLock<Arc<Placed>>,
}

impl Standing {
    /// The lot at `given`, its middle at `p` of the frame, to the whole metre (its own metres and the
    /// frame's then differ by a number that keeps every bit of a height), if one of `decks`
    /// carries it.
    pub fn on(decks: &[m7_scene::decks::Deck], home: m7_scene::s2cell::Cell, given: [f64; 2], p: [f64; 2]) -> Result<Standing, String> {
        let deck = decks.iter().filter(|d| d.holds(p)).max_by(|a, b| a.top.total_cmp(&b.top)).ok_or(NO_PLATFORM)?;
        let at = Placement { offset: offset_of(p), lift: deck.top };
        let out = Standing { at, given, home, placed: Default::default() };
        // (a platform drawn to the lot's own size ends where it does, to the centimetre: asked for a metre inside)
        let b = m7_scene::world::grow(out.outline(), -1.0);
        let level = |q: [f64; 2]| decks.iter().any(|d| d.top == deck.top && d.holds(q));
        if ![[b[0], b[2]], [b[1], b[2]], [b[1], b[3]], [b[0], b[3]]].into_iter().all(level) {
            return Err("it reaches past the platform under it".into());
        }
        Ok(out)
    }

    /// Its outline in the frame (x0, x1, z0, z1).
    pub fn outline(&self) -> [f64; 4] {
        self.at.box_to_frame(deck())
    }

    /// Its ground and its obstacles, for each brick it lies on the same.
    pub fn placed(&self) -> Arc<Placed> {
        let make = || {
            let lot = crate::layout::Layout::parking_lot();
            let features = lot.ground.iter().map(|g| g.feature).collect();
            let piece = Piece { at: self.at, outline: deck(), name: LOT.into(), base: 0.0, features, places: lot.lot_areas };
            let ground = Arc::new(piece.terrain());
            Arc::new(Placed { pieces: vec![(piece, ground)], obstacles: lot.obstacles.iter().map(|o| placed_obstacle(self.at, o)).collect() })
        };
        self.placed.get_or_init(make).clone()
    }

    /// The platforms' tops end where the lot's own ground lies on them.
    pub fn cover(&self, decks: &mut [m7_scene::decks::Deck]) {
        let b = self.outline();
        for d in decks.iter_mut().filter(|d| d.top == self.at.lift) {
            d.covered.push(vec![[b[0], b[2]], [b[1], b[2]], [b[1], b[3]], [b[0], b[3]]]);
        }
    }

    /// Its places in frame `f`: `lot` at its spawn, where G stops, and its named starts for `--at`
    /// (`gravel`), which G passes by; each with its own start.
    pub fn places(&self, f: &m7_scene::s2frame::S2Frame) -> Vec<m7_scene::places::Place> {
        let lot = crate::layout::Layout::parking_lot();
        let to = |x: f64, z: f64| m7_scene::s2cell::latlon_of_xyz(f.xyz(x, z));
        let of = |name: &str, kind: &str, p: [f64; 2], yaw: f64| {
            let [x, z] = self.at.to_frame(p);
            m7_scene::places::Place::new(name, kind, to(x, z), Some(crate::challenge_file::yaw_bearing(&to, x, z, yaw)))
        };
        let starts = lot.starts.iter().map(|(n, p, yaw)| of(n, "lot-start", *p, *yaw));
        std::iter::once(of(LOT, "lot", lot.spawn.0, lot.spawn.1)).chain(starts).collect()
    }
}

/// What is wrong with a ground at a point no platform is under.
pub const NO_PLATFORM: &str = "no level platform is under its point";

/// The region of the two folders at `w` where the lot stands, and how.
fn standing(w: &crate::world_store::World) -> Option<Arc<crate::world_bricks::Bricks>> {
    crate::world_bricks::regions(&w.root).ok()?.iter().find(|b| b.lot.is_some()).cloned()
}

/// Where the lot lies in the open region's metres, its brick in memory or not; None: it is not in it.
pub fn placement_here(w: &crate::world_store::World) -> Option<Placement> {
    standing(w).filter(|b| b.area == w.area)?.lot.as_ref().map(|l| l.at)
}

/// Whether `name` is the lot's or one of its starts', letter case aside.
pub fn is_place(name: &str) -> bool {
    std::iter::once(LOT).chain(crate::layout::Layout::parking_lot().starts.iter().map(|s| s.0.as_str())).any(|n| n.eq_ignore_ascii_case(name.trim()))
}

/// The region of a world of bricks that has the lot, its brick in memory or not.
pub fn region(w: &crate::world_store::World) -> Option<String> {
    standing(w).map(|b| b.area.clone())
}

#[cfg(test)]
pub(crate) use tests::{elsewhere, here, open, placement, settle, world_sim};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layout::Layout;
    use crate::world_folders::area;
    use m7_open_format::{platform, Far, Ground, Object, Platform, FAR_LEVEL};
    use m7_physics::Terrain;
    use m7_scene::object::LEVEL;
    use m7_scene::s2cell::{latlon_of_xyz, xyz_of_latlon, Cell};
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    /// A made-up set of two folders for one test: its folder, taken away with it.
    pub(crate) struct Set(pub PathBuf);

    impl Drop for Set {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The point `d` metres (x, z) from the middle of the brick that holds `at`, as latitude and longitude.
    fn beside_middle(at: [f64; 2], d: [f64; 2]) -> [f64; 2] {
        let c = Cell::of_latlon(at[0], at[1], LEVEL);
        let f = m7_open_format::frame_of(c);
        let b = f.bbox(c);
        latlon_of_xyz(f.xyz(0.5 * (b[0] + b[1]) + d[0], 0.5 * (b[2] + b[3]) + d[1]))
    }

    /// The objects of a platform `size` metres large with its middle at `at` and its top `top` metres up,
    /// where nothing was measured: as `m7-open` writes them, but whole in one brick.
    fn platform_at(at: [f64; 2], size: [f64; 2], top: f64) -> Vec<Object> {
        let home = Cell::of_latlon(at[0], at[1], LEVEL);
        let f = m7_open_format::frame_of(home);
        let p = f.local_of(xyz_of_latlon(at[0], at[1]));
        let (hx, hz) = (0.5 * size[0], 0.5 * size[1]);
        let outline = [[-hx, -hz], [hx, -hz], [hx, hz], [-hx, hz]].map(|d| [0, 1].map(|k| ((p[k] + d[k]) * 100.0).round() as i32)).to_vec();
        let one = Platform { outline, top: (top * 100.0) as i32, thick: 400, surface: platform::Surface::Concrete };
        let on: Vec<Cell> = f.cells_in([p[0] - hx, p[0] + hx, p[1] - hz, p[1] + hz], LEVEL, 1000.0);
        let far: std::collections::BTreeSet<Cell> = on.iter().map(|c| c.parent(FAR_LEVEL)).collect();
        let mut out = vec![platform::object(&[one], home)];
        out.extend(on.iter().flat_map(|c| [Ground::default().object(*c), Far::default().object(*c)]));
        out.extend(far.into_iter().map(|c| Far::default().object(c)));
        out
    }

    /// The made-up village the sets have beside the lot: the region a folder opens in.
    const VILLAGE: ([f64; 2], &str) = ([-33.4, 19.9], "Valfinta");

    /// A set with the made-up village, those platforms, and that text as the grounds of the level-5 cell of
    /// `at`, if any.
    fn set(name: &str, platforms: Vec<Object>, at: [f64; 2], grounds: Option<&str>) -> Set {
        let root = std::env::temp_dir().join(format!("7m-lot-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (osm, mut open) = area(VILLAGE.0, VILLAGE.1, "village", "Via di Valfinta");
        open.extend(platforms);
        m7_osm_format::write(osm, &root).unwrap();
        m7_open_format::write(open, &root).unwrap();
        if let Some(text) = grounds {
            let c = Cell::of_latlon(at[0], at[1], m7_scene::object::LIST_LEVEL);
            let to = root.join(m7_scene::metadata::grounds_path(c));
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, text).unwrap();
            std::fs::write(root.join(m7_scene::metadata::LICENCE_FILE), m7_scene::metadata::LICENCE).unwrap();
        }
        Set(root)
    }

    fn file(name: &str, at: [f64; 2]) -> String {
        format!("{{\"grounds\": [{{\"name\": \"{name}\", \"at\": [{}, {}]}}]}}", at[0], at[1])
    }

    /// A little larger than the lot.
    const ROOM: [f64; 2] = [DECK_SIZE[0] + 30.0, DECK_SIZE[1] + 20.0];

    /// Where the game's own file puts the lot.
    fn todays() -> [f64; 2] {
        let text = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/metadata/grounds/lot.json")).unwrap();
        m7_scene::metadata::grounds_of(&text).unwrap().into_iter().find(|g| g.name == LOT).unwrap().at
    }

    /// A point in another part of the earth, near a corner of its brick, so that the lot lies on four, its
    /// platform 37.25 m up.
    fn other() -> ([f64; 2], f64) {
        let at = [-20.3, -30.7];
        let c = Cell::of_latlon(at[0], at[1], LEVEL);
        let b = m7_open_format::frame_of(c).bbox(c);
        (beside_middle(at, [0.5 * (b[1] - b[0]) - 90.0, 0.5 * (b[3] - b[2]) - 60.0]), 37.25)
    }

    /// The set with the lot where it stands today.
    pub(crate) fn here() -> &'static Path {
        static SET: OnceLock<Set> = OnceLock::new();
        &SET.get_or_init(|| set("here", platform_at(todays(), DECK_SIZE, 90.0), todays(), Some(&file(LOT, todays())))).0
    }

    /// The set with the lot at the [`other`] point.
    pub(crate) fn elsewhere() -> &'static Path {
        static SET: OnceLock<Set> = OnceLock::new();
        let (at, up) = other();
        &SET.get_or_init(|| set("elsewhere", platform_at(at, ROOM, up), at, Some(&file(LOT, at)))).0
    }

    /// The world of a set, open in the lot's region.
    pub(crate) fn open(root: &Path) -> crate::world_store::World {
        let regions = crate::world_bricks::regions(root).unwrap();
        let lot = regions.iter().find(|b| b.lot.is_some()).expect("the lot stands in the set").area.clone();
        crate::world_store::World::open(root, Some(&lot)).unwrap()
    }

    /// Where the lot lies in that set.
    pub(crate) fn placement(root: &Path) -> Placement {
        crate::world_bricks::regions(root).unwrap().iter().find_map(|b| b.lot.as_ref()).unwrap().at
    }

    /// A simulation in the world `w`, the car at its start.
    pub(crate) fn world_sim(w: &Arc<crate::world_store::World>) -> crate::sim::Sim {
        let mut sim = crate::sim::Sim::new();
        sim.layout = w.layout();
        sim.terrain = w.terrain.clone();
        sim.scene = crate::scene::SceneId::World;
        sim.world = Some(w.clone());
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        sim
    }

    /// Steps until the car is put where it was sent (the ground there read).
    pub(crate) fn settle(sim: &mut crate::sim::Sim) {
        let t0 = std::time::Instant::now();
        while sim.world_place.is_some() || sim.world_hold {
            assert!(t0.elapsed().as_secs() < 60, "not put down");
            sim.advance(1.0 / 60.0, &Default::default());
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// The car's (x, y, z).
    fn car_at(sim: &crate::sim::Sim) -> [f64; 3] {
        let c = sim.cars[0].car.chassis_pose().translation;
        [c.x, c.y, c.z]
    }

    /// `--at` (`Sim::place`) car 0 at `at`: Ok once it is put down there, else why not.
    fn placed(sim: &mut crate::sim::Sim, at: &str) -> Result<(), String> {
        sim.place(0, at)?;
        settle(sim);
        sim.world_said.take().map_or(Ok(()), |(e, _)| Err(e))
    }

    #[test]
    fn the_lot_stands_on_whole_metres_at_its_point_and_on_its_platform_s_top() {
        let up = other().1;
        for (root, at, top) in [(here(), todays(), 90.0), (elsewhere(), other().0, up)] {
            let w = open(root);
            let p = placement(root);
            let mid = p.to_frame(DECK_CENTRE);
            assert!(mid.iter().all(|v| v.fract() == 0.0), "{mid:?}");
            let q = w.frame.local_of(xyz_of_latlon(at[0], at[1]));
            assert!((mid[0] - q[0]).abs() <= 0.5 && (mid[1] - q[1]).abs() <= 0.5, "{mid:?} for {q:?}");
            assert_eq!(p.lift, top);
            assert_eq!(placement_here(&w), Some(p));
        }
        let cells = [todays(), other().0].map(|p| Cell::of_latlon(p[0], p[1], m7_scene::object::LIST_LEVEL));
        assert_ne!(cells[0], cells[1]);
        // (the second lies on four bricks)
        let f = open(elsewhere()).frame;
        let d = placement(elsewhere()).box_to_frame(deck());
        let on: std::collections::BTreeSet<Cell> = [[d[0], d[2]], [d[1], d[2]], [d[0], d[3]], [d[1], d[3]]].iter().map(|p| f.cell(p[0], p[1], LEVEL)).collect();
        assert_eq!(on.len(), 4);
    }

    /// The world where the lot stands: its ground to the bit on a 0.5 m grid against the lot's at the same
    /// point in its own metres, raised by the platform; its obstacles once, in one block, in their order,
    /// whichever of its bricks is read first; its cones, the lot's own out.
    fn is_the_lot(root: &Path) {
        let at = placement(root);
        let lot = Layout::parking_lot();
        let w = open(root);
        let mut layout = w.layout();
        let t0 = std::time::Instant::now();
        while !w.ready_near(at.to_frame(DECK_CENTRE)) || layout.lot_props.is_none() {
            assert!(t0.elapsed().as_secs() < 60, "its ground was not read");
            w.pump(at.to_frame(DECK_CENTRE), &mut layout);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let (t, d, wt) = (lot.terrain(), deck(), &*w.terrain);
        let (step, lift) = (0.5, at.lift);
        let (nx, nz) = (((d[1] - d[0]) / step) as usize, ((d[3] - d[2]) / step) as usize);
        let mut wrong = Vec::new();
        for k in 0..=nz {
            for i in 0..=nx {
                let q = [d[0] + i as f64 * step, d[2] + k as f64 * step];
                let p = at.to_frame(q);
                assert_eq!([p[0] - at.offset[0], p[1] - at.offset[1]], q);
                let mut same = wt.height(p[0], p[1]).to_bits() == (t.height(q[0], q[1]) + lift).to_bits();
                same &= wt.mu_scale(p[0], p[1]).to_bits() == t.mu_scale(q[0], q[1]).to_bits();
                for y in [0.0, 0.5, -0.5, 10.0] {
                    same &= wt.height_near(p[0], p[1], y + lift).to_bits() == (t.height_near(q[0], q[1], y) + lift).to_bits();
                    same &= wt.mu_near(p[0], p[1], y + lift).to_bits() == t.mu_near(q[0], q[1], y).to_bits();
                    same &= format!("{:?}", wt.ground_near(p[0], p[1], y + lift)) == format!("{:?}", t.ground_near(q[0], q[1], y));
                }
                if i < nx && k < nz {
                    let flat = t.flat_region(q[0], q[0] + step, q[1], q[1] + step).map(|h| h + lift);
                    same &= wt.flat_region(p[0], p[0] + step, p[1], p[1] + step) == flat;
                }
                if !same && wrong.len() < 10 {
                    wrong.push(q);
                }
            }
        }
        assert!(wrong.is_empty(), "the ground differs from the lot's at {wrong:?}");
        // (no flat region over its edge)
        let c = at.to_frame([d[1] - 1.0, 40.0]);
        assert_eq!(wt.flat_region(c[0], c[0] + 2.0, c[1], c[1] + 1.0), None);
        let want: Vec<_> = lot.obstacles.iter().map(|o| crate::world_store::bits(&placed_obstacle(at, o))).collect();
        let bits = |l: &Layout| l.obstacles.iter().map(crate::world_store::bits).collect::<Vec<_>>();
        let got = bits(&layout);
        let first = got.iter().position(|b| *b == want[0]).expect("the lot's first obstacle");
        assert_eq!(&got[first..first + want.len()], &want[..]);
        // (its other bricks read as well: none twice)
        for q in [[d[0], d[2]], [d[1], d[2]], [d[1], d[3]], [d[0], d[3]]] {
            for _ in 0..20 {
                w.pump(at.to_frame(q), &mut layout);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        assert_eq!(bits(&layout), got, "read again adds no obstacles");
        assert_eq!(layout.cones.len(), lot.cones.len());
        for (i, &c) in lot.cones.iter().enumerate() {
            assert_eq!(layout.cones[i], at.to_frame(c));
            assert_eq!(layout.placed_cones[i], (at.box_to_frame(crate::layout::place_bounds(c)), i < lot.lot_cones));
        }
    }

    #[test]
    fn the_world_gives_the_lot_where_it_stands_today() {
        is_the_lot(here());
    }

    #[test]
    fn the_same_program_gives_the_lot_at_another_point() {
        is_the_lot(elsewhere());
    }

    /// G stops at `lot` and passes its named starts by; `--at` each start puts the car within a
    /// millimetre of the lot's own, in whichever region the folder opens; the ground there feels and
    /// sounds as in the lot; and off the platform a car comes back to its start with the restart key.
    fn places_of(root: &Path) {
        let at = placement(root);
        let lot = Layout::parking_lot();
        let w = Arc::new(crate::world_store::World::open(root, None).unwrap());
        assert_eq!(w.area, crate::world_bricks::AREA, "a folder opens in its village");
        assert_ne!(region(&w), Some(w.area.clone()));
        let mut stops: Vec<String> = crate::scene::stops(&w).unwrap().into_iter().filter(|p| p.kind != "challenge").map(|p| p.name).collect();
        stops.sort();
        assert_eq!(stops, [VILLAGE.1, LOT]);
        let list = crate::scene::places(&w).unwrap();
        for (n, ..) in &lot.starts {
            let p = list.iter().find(|p| p.name == *n).unwrap_or_else(|| panic!("{n} not listed"));
            assert!(!p.stop && p.kind == "lot-start", "{n}");
        }
        let mut sim = world_sim(&w);
        let mut far = Vec::new();
        for (n, p, yaw) in std::iter::once(&(LOT.to_string(), lot.spawn.0, lot.spawn.1)).chain(&lot.starts) {
            sim.set_start(0, n).unwrap_or_else(|e| panic!("--at {n}: {e}"));
            settle(&mut sim);
            let q = at.to_frame(*p);
            let pose = sim.cars[0].car.chassis_pose();
            let (c, f) = (pose.translation, pose.rotation * m7_physics::nalgebra::Vector3::x());
            let d = (c.x - q[0]).hypot(c.z - q[1]);
            let turn = ((-f.z).atan2(f.x) - yaw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
            if d > 1e-3 || turn.abs() > 1e-3 {
                far.push(format!("{n}: {d:.4} m, {turn:.5} rad"));
            }
        }
        assert!(far.is_empty(), "{far:?}");
        assert_eq!(Some(sim.world.as_ref().unwrap().area.clone()), region(&w));
        // (a wheel on the ground: the car stands on it, as high as in the lot)
        sim.set_start(0, LOT).unwrap();
        settle(&mut sim);
        for _ in 0..600 {
            sim.tick(&Default::default());
        }
        let mut in_lot = crate::sim::Sim::new();
        in_lot.set_start(0, "lot").or_else(|_| in_lot.set_start(0, &format!("{},{},{},free", lot.spawn.0[0], lot.spawn.0[1], lot.spawn.1.to_degrees()))).unwrap();
        for _ in 0..600 {
            in_lot.tick(&Default::default());
        }
        let (a, b) = (car_at(&sim), car_at(&in_lot));
        assert!((a[1] - at.lift - b[1]).abs() < 1e-3, "{a:?} on the platform, {b:?} in the lot");
        assert!(sim.cars[0].car.telemetry().wheels.iter().all(|w| w.fz > 500.0), "a wheel in the air");
        // Feel and sound at every start and on a 5 m grid.
        let d = deck();
        let mut points: Vec<[f64; 2]> = lot.starts.iter().map(|s| s.1).collect();
        for k in 0..=((d[3] - d[2]) / 5.0) as usize {
            points.extend((0..=((d[1] - d[0]) / 5.0) as usize).map(|i| [d[0] + 5.0 * i as f64, d[2] + 5.0 * k as f64]));
        }
        let mut kinds = std::collections::BTreeSet::new();
        for q in points {
            let p = at.to_frame(q);
            // (the point back in the lot's metres, as its ground takes it)
            let own = sim.lot_here(p[0], p[1]).expect("on the lot");
            assert!((own[0] - q[0]).abs() < 1e-9 && (own[1] - q[1]).abs() < 1e-9, "{q:?}: {own:?}");
            let (a, b) = [crate::feel::at(&sim, p[0], p[1], at.lift), crate::feel::at(&in_lot, own[0], own[1], 0.0)].map(|f| format!("{f:?}")).into();
            assert_eq!(a, b, "{q:?}");
            kinds.insert(b);
        }
        assert!(kinds.len() > 2, "{kinds:?}");
        // Off the platform and back.
        let gravel = lot.starts.iter().find(|s| s.0 == "gravel").unwrap();
        sim.set_start(0, "gravel").unwrap();
        settle(&mut sim);
        let off = at.to_frame([d[1] + 40.0, 40.0]);
        sim.teleport(0, off, 0.0);
        for _ in 0..60 {
            sim.advance(1.0 / 60.0, &Default::default());
        }
        let low = car_at(&sim);
        assert!(low[1] < at.lift - 20.0, "not off the platform: {low:?}");
        sim.reset_to_start(0);
        settle(&mut sim);
        let (c, want) = (car_at(&sim), at.to_frame(gravel.1));
        assert!((c[0] - want[0]).hypot(c[2] - want[1]) < 1e-3 && c[1] > at.lift - 1.0, "back at {c:?}, not {want:?}");
    }

    #[test]
    fn the_lot_s_places_where_it_stands_today() {
        places_of(here());
    }

    #[test]
    fn the_lot_s_places_at_another_point() {
        places_of(elsewhere());
    }

    /// G from the village reaches the lot in its other region, and a dive from the globe to its place
    /// puts the car down on it.
    #[test]
    fn g_and_the_globe_reach_the_lot() {
        for root in [here(), elsewhere()] {
            let at = placement(root);
            let spawn = at.to_frame(Layout::parking_lot().spawn.0);
            let w = Arc::new(crate::world_store::World::open(root, None).unwrap());
            let mut sim = world_sim(&w);
            sim.reset_to_start(0);
            let mut seen = Vec::new();
            for _ in 0..4 {
                match crate::globe_jump::next_place(&mut sim) {
                    Some(Ok(n)) => seen.push(n),
                    o => panic!("G: {o:?}"),
                }
                if seen.last().is_some_and(|n| n == LOT) {
                    break;
                }
            }
            assert!(seen.iter().any(|n| n == LOT), "G went to {seen:?}");
            settle(&mut sim);
            let c = car_at(&sim);
            assert!((c[0] - spawn[0]).hypot(c[2] - spawn[1]) < 1e-3 && c[1] > at.lift - 1.0, "G put the car at {c:?}");
            let latlon = latlon_of_xyz(sim.world.as_ref().unwrap().frame.xyz(spawn[0], spawn[1]));
            let mut sim = world_sim(&w);
            sim.reset_to_start(0);
            settle(&mut sim);
            let p = crate::globe_jump::start(&mut sim, root, latlon).expect("the dive asked for");
            let w = sim.world.clone().unwrap();
            assert_eq!(region(&w), Some(w.area.clone()));
            let there = crate::globe_world::list(&crate::globe_world::Folder(root.to_path_buf())).on_disk;
            let t0 = std::time::Instant::now();
            while !crate::globe_jump::ground_is_there(&w, &there, p) {
                assert!(t0.elapsed().as_secs() < 60, "its ground was not read");
                w.pump(p, &mut sim.layout);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            match crate::globe_jump::landing(&w, p, None) {
                Some((q, yaw, level, _)) => sim.teleport_level(0, q, yaw, level),
                None => drop(sim.set_start(0, &format!("{:.3},{:.3},0,free", p[0], p[1])).unwrap()),
            }
            settle(&mut sim);
            let c = car_at(&sim);
            assert!(sim.lot_here(c[0], c[2]).is_some() && c[1] > at.lift - 1.0, "the dive put the car at {c:?}");
        }
    }

    /// Tests side by side that go to one region of the same bricks: each has a world of its own there, so each gets the
    /// lot's props.
    #[test]
    fn two_tests_in_the_lot_s_region_each_have_its_props() {
        // (each waits until the other is in the region too; one that failed before that lets the other go on)
        let one = |here_too: std::sync::mpsc::Sender<()>, other: std::sync::mpsc::Receiver<()>| {
            let w = Arc::new(crate::world_store::World::open(here(), None).unwrap());
            let mut sim = world_sim(&w);
            sim.set_world_area(&region(&w).unwrap()).unwrap();
            let early = sim.layout.lot_props.is_some();
            let _ = here_too.send(());
            let _ = other.recv();
            sim.put_in_box(0, placement(here()).to_frame([0.0, 0.0]), 0.0).unwrap();
            settle(&mut sim);
            (early, sim.layout.lot_props.is_some(), Arc::as_ptr(sim.world.as_ref().unwrap()) as usize)
        };
        let ((to_b, from_a), (to_a, from_b)) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
        let one = &one;
        let (a, b) = std::thread::scope(|s| {
            let (a, b) = (s.spawn(move || one(to_b, from_b)), s.spawn(move || one(to_a, from_a)));
            (a.join().unwrap(), b.join().unwrap())
        });
        assert!(a.1 && b.1, "the lot's props: {a:?}, {b:?}");
        assert_ne!(a.2, b.2, "one world for both");
    }

    /// A place refused after its region was opened: the car's old place means nothing in the
    /// new metres, so it goes to that region's start. The reset key while the car waits for
    /// ground does nothing, until the wait has gone on for `world_give_up`: then it takes
    /// the car back to where it stood, or to the region's start where that was left.
    #[test]
    fn a_car_between_two_regions_ends_at_the_new_one_s_start() {
        let w = Arc::new(crate::world_store::World::open(here(), None).unwrap());
        let there = region(&w).unwrap();
        let sent = || {
            let mut sim = world_sim(&w);
            sim.reset_to_start(0);
            settle(&mut sim);
            sim.set_world_area(&there).unwrap();
            sim
        };
        let at_start = |sim: &crate::sim::Sim, what: &str| {
            let (p, s) = (car_at(sim), sim.layout.spawn.0);
            assert!((p[0] - s[0]).hypot(p[2] - s[1]) < 3.0, "{what}: at {p:?}, not {s:?}");
        };
        // No brick there.
        let mut sim = sent();
        assert!(sim.put_in_box(0, placement(here()).to_frame([60_000.0, 0.0]), 0.0).is_err());
        settle(&mut sim);
        at_start(&sim, "refused at once");
        // The reset key while it waits.
        let mut sim = sent();
        let deck = placement(here()).to_frame(DECK_CENTRE);
        let goal = crate::sim::Goal::At { p: deck, yaw: Some(0.0), put: crate::cli::Where::Free };
        sim.world_left = true;
        sim.world_place = Some(("deck".into(), goal, bevy::platform::time::Instant::now()));
        sim.reset_in_place(0);
        assert_eq!(sim.world_place.as_ref().map(|w| w.0.as_str()), Some("deck"));
        sim.world_give_up = -1.0;
        sim.reset_in_place(0);
        assert!(sim.world_place.as_ref().is_none_or(|w| w.0 != "deck"), "still waiting");
        settle(&mut sim);
        at_start(&sim, "given up");
    }

    /// A set that has no lot: it opens where it always does, G does not stop at one, `--at lot` says so in
    /// plain words. And so it is with a platform and no file, a name this game does not know, a file that
    /// says more than a name and a point, a point no platform is under and a platform too small; but the
    /// check of a set names the last three, and a newer game's name is no fault.
    #[test]
    fn a_set_without_the_lot_has_none() {
        let at = todays();
        let deck = |size| platform_at(at, size, 90.0);
        let turned = file(LOT, at).replace("}]", ", \"heading_deg\": 30}]");
        for (name, platforms, grounds, fault) in [
            ("no-platform-no-file", vec![], None, None),
            ("no-file", deck(ROOM), None, None),
            ("newer", deck(ROOM), Some(file("yard", at)), None),
            ("turned", deck(ROOM), Some(turned), Some("heading_deg")),
            ("newer-in-the-air", deck(ROOM), Some(file("yard", beside_middle(at, [900.0, 0.0]))), Some(NO_PLATFORM)),
            ("in-the-air", deck(ROOM), Some(file(LOT, beside_middle(at, [900.0, 0.0]))), Some(NO_PLATFORM)),
            ("too-small", deck([DECK_SIZE[0] - 20.0, DECK_SIZE[1]]), Some(file(LOT, at)), Some("reaches past the platform")),
        ] {
            let s = set(name, platforms, at, grounds.as_deref());
            let w = Arc::new(crate::world_store::World::open(&s.0, None).unwrap());
            assert_eq!((w.area.as_str(), region(&w)), (crate::world_bricks::AREA, None), "{name}");
            let mut sim = world_sim(&w);
            let stops: Vec<String> = crate::scene::stops(&w).unwrap().into_iter().map(|p| p.name).collect();
            assert_eq!(stops, [VILLAGE.1], "{name}");
            for start in [LOT, "gravel"] {
                let e = placed(&mut sim, start).unwrap_err();
                assert!(e.contains("parking lot") && e.contains("stands nowhere in these scene bricks") && e.contains(VILLAGE.1), "{name}: {e}");
            }
            let e = placed(&mut sim, "nowhere-else").unwrap_err();
            assert!(!e.contains("parking lot"), "{e}");
            assert!(crate::scene::places(&w).unwrap().iter().all(|p| p.kind != "lot" && p.kind != "lot-start"), "{name}");
            let said = crate::world_bricks::check_whole(&s.0.to_string_lossy());
            match (fault, said) {
                (None, Ok(_)) => {}
                (Some(f), Err(e)) => assert!(e.contains(f) && e.contains("metadata/grounds/477c.json"), "{name}: {e}"),
                (f, said) => panic!("{name}: {f:?}, {said:?}"),
            }
        }
        for root in [here(), elsewhere()] {
            crate::world_bricks::check_whole(&root.to_string_lossy()).unwrap();
        }
    }
}

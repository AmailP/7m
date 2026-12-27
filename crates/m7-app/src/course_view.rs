//! The coast road's timed run in the world (`road_course`). Its start box, painted on the
//! ground, and its flag stand at all times, placed from the list of challenges
//! (`challenge_list`): nothing of the run is baked into the scene or read from it to place
//! them, so the run is a file and an entry, with no rebake. Box, flag and board are drawn
//! by the one path every challenge's start takes (`world::spawn_start`): on a scene file
//! by `world` with the lot's starts', in a world scene by `world_starts`. A start is drawn
//! only for a course built on the ground (`course_run::built`, the list the run reads): a
//! list entry whose course is not built here, or that has none, has no box and no flag.
//!
//! The rest of the course appears once the run is accepted (the start pressed in the box,
//! `course_run::accepted`) and goes when the run is left: a band painted across the
//! carriageway at the start line, at each split and at the finish line, and a gate over the
//! road at the start and at the finish (two posts on the pavements and a plain banner
//! between them, green at the start, chequered at the finish); the START board beside the
//! box comes with them (`world`). They build up from the start box outward along the
//! course in the second the run takes to be armed (`courses::CONE_FADE_S`), each springing
//! up out of the road with a small overshoot, and go the same way backwards
//! (`update_marks`).
//!
//! Drawn only, not solid: the posts stand on the pavement behind the kerb, or beside the
//! verge, where a car that runs wide is already on the scene's own kerbs and ground, and
//! the contact model's
//! obstacles all come from the baked scene (a gate made solid here would be a thing the
//! scene file does not know, and a post hit would end a run that the timing line
//! already judges). They are drawn within `MARK_RANGE` of the camera, and cast the sun's
//! shadow only on the presets that have one (`marks_cast`).
//!
//! The marks are drawn from the run's file on the roads there (`course_marks`), one way for a
//! scene file and for scene bricks: each when the ground under it is in memory, all of them
//! again for another scene, another reading of the list or the files
//! (`challenge_list::generation`, `--watch-challenges`) or other courses built.

use crate::meshes::MeshBuilder;
use crate::road_course::{self, Resolved, POST_HALF};
use crate::road_view::PAINT_LIFT;
use crate::scene::RoadScene;
use bevy::prelude::*;
use m7_scene::roads::{Roads, Stretch};
use m7_scene::SceneTerrain;

/// What a mark is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Start,
    Split,
    Finish,
}

/// A line of the course as drawn: the line as timed, the OpenStreetMap way of the street it
/// crosses (none: the route), how far along the course it is and what it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub line: [[f64; 2]; 2],
    pub way: Option<u64>,
    /// From the start along the course [m].
    pub m: f64,
    pub kind: Kind,
    /// Its gate's posts' middles (x, z), left and right (the file's; none at a split).
    pub posts: Option<[[f64; 2]; 2]>,
}

impl Mark {
    /// Its line's middle (x, z).
    pub fn mid(&self) -> [f64; 2] {
        let [a, b] = self.line;
        [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]
    }
}

/// The course's lines as drawn: the start's, the splits' that are shown, the finish's.
pub fn marks(r: &Resolved) -> Vec<Mark> {
    let gate = |k: usize, line, m, kind| Mark {
        line,
        way: Some(r.line_ways[k]),
        m,
        kind,
        posts: Some(r.posts[k]),
    };
    let splits = r.splits.iter().zip(&r.split_lines).zip(&r.split_shown);
    std::iter::once(gate(0, r.start_line, r.start.m, Kind::Start))
        .chain(splits.filter(|(_, &shown)| shown).map(|((p, &line), _)| Mark {
            line,
            way: None,
            m: p.m,
            kind: Kind::Split,
            posts: None,
        }))
        .chain([gate(1, r.finish_line, r.finish.m, Kind::Finish)])
        .collect()
}

/// The painted band's depth along the road [m] (a choice: a wide band that reads at
/// speed; the timing line is its middle). Start and finish: two rows of squares.
pub const BAND: f64 = 1.0;
/// The squares of the start and finish bands, and of the finish banner [m] (a choice).
pub const SQUARE: f64 = 0.5;
/// The banner's lowest edge above the highest point of the carriageway and verges under
/// it [m] (a choice: the usual headroom of a gantry over a road; the tallest car, the bus,
/// stands 1.94 m, so 3 m clear of it, and of a car over a crest).
pub const HEADROOM: f64 = 5.0;
/// The banner's height and thickness [m] (a choice).
pub const BANNER_H: f64 = 1.0;
pub const BANNER_T: f64 = 0.12;
const START_GREEN: [f32; 4] = [0.16, 0.52, 0.27, 1.0];
const WHITE: [f32; 4] = [0.93, 0.93, 0.91, 1.0];
const BLACK: [f32; 4] = [0.08, 0.08, 0.09, 1.0];
/// The splits' band: a yellow apart from the road's white lines.
const SPLIT_YELLOW: [f32; 4] = [0.93, 0.78, 0.18, 1.0];
const POST_GREY: [f32; 4] = [0.55, 0.56, 0.58, 1.0];

/// The start box as drawn: its middle on the road (world x, y, z: the minimap's dot and
/// the HUD's arrow) and its turn, both from the list (`challenge_list::Entry::start`); the
/// START board's foot and turn (`world`'s board, read by a driver heading +Z at turn 0),
/// from the run's file, if it fits the scene; and the flag, from the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StartBox {
    pub mid: [f64; 3],
    pub yaw: f64,
    pub board: Option<([f64; 3], f32)>,
    /// The start flag's pole: its foot (world x, y, z, sunk 10 cm into the ground under
    /// it) and its turn (its cloth along the turned +X, `world::flag_sweep`).
    pub flag: ([f64; 3], f32),
}

impl StartBox {
    /// As placed for the one drawing path (`world::spawn_start`), the start of `place`: a
    /// start box on a road is `road_course::BOX_SIDE` square (the size its file gives,
    /// `size_m`, which the run's file must have, `road_course::place`), with no START
    /// word, and its start line the course's own band, drawn with the course
    /// (`course_marks`).
    pub fn placed(&self, place: crate::challenges::Place) -> crate::world::PlacedStart {
        crate::world::PlacedStart {
            place,
            mid: [self.mid[0], self.mid[2]],
            yaw: self.yaw,
            size: [crate::road_course::BOX_SIDE; 2],
            line: None,
            word: false,
            board: self.board.map(|(q, t)| ([q[0], q[2]], t)),
            flag: Some(([self.flag.0[0], self.flag.0[2]], self.flag.1)),
        }
    }
}

/// The start box's painted sides' width [m] (as the Scrub Loop's box).
pub const BOX_LINE: f64 = 0.3;

/// The coast run's start box, flag and START board on a scene file (none without its run:
/// `road_course::for_scene`): the box and the board from the run's file, the flag from its
/// entry in the list.
pub fn start_box(road: &RoadScene) -> Option<StartBox> {
    let r = road_course::for_scene(road)?;
    let (_, m) = crate::challenge_list::on_scene(&road.scene)
        .into_iter()
        .find(|(e, _)| e.id == road_course::PLACE.key)?;
    Some(run_box(road.terrain.as_ref(), m, &r))
}

/// The coast run's start as drawn on either ground: its flag from the list (`m`), its box
/// and its START board from the run's file, the box the run is judged by: a list whose box
/// lies more than `LIST_BOX_OFF` from it is reported, and the file's is drawn.
fn run_box(t: &dyn Ground, m: crate::challenge_list::Marks, r: &Resolved) -> StartBox {
    let ((a, yaw), b) = (r.box_at, m.box_at);
    let off = (a[0] - b[0]).hypot(a[1] - b[1]);
    if off > LIST_BOX_OFF {
        bevy::log::warn_once!(
            "the list's start box for {} is {off:.1} m off its file's; the file's is drawn and judged",
            road_course::PLACE.key
        );
    }
    let m = crate::challenge_list::Marks {
        box_at: a,
        box_yaw: yaw,
        ..m
    };
    drawn_box(t, m, r.board)
}

/// How far the list's start box may lie from its file's before it is reported [m] (a
/// choice: the list's figures are rounded to 1e-8 degrees, about a millimetre, so this
/// is a box moved by hand).
pub const LIST_BOX_OFF: f64 = 0.5;

/// A list entry's box and flag as drawn, with a START board at `board` if it has one.
fn drawn_box(t: &dyn Ground, m: crate::challenge_list::Marks, board: Option<[f64; 2]>) -> StartBox {
    let (mid, yaw) = (m.box_at, m.box_yaw);
    // (The board's face looks along +Z at turn 0: turned to look along the run's way.)
    let board_turn = yaw.cos().atan2(-yaw.sin()) as f32;
    let q = m.flag_at;
    StartBox {
        mid: [mid[0], t.drawn_y(mid), mid[1]],
        yaw,
        board: board.map(|q| ([q[0], t.bare_y(q), q[1]], board_turn)),
        flag: ([q[0], t.bare_y(q) - 0.1, q[1]], m.flag_yaw as f32),
    }
}

/// The ground the start boxes and flags stand on, as a scene file's terrain and a world
/// scene's bricks both answer it: one path for both.
pub trait Ground {
    /// The drawn ground's height at `p` (world x, z): a road's surface where a road holds
    /// it, else the ground's.
    fn drawn_y(&self, p: [f64; 2]) -> f64;
    /// The bare ground's height at `p` (a pole's foot, a board's).
    fn bare_y(&self, p: [f64; 2]) -> f64;
}

impl Ground for SceneTerrain {
    fn drawn_y(&self, p: [f64; 2]) -> f64 {
        ground_y(self, p)
    }
    fn bare_y(&self, p: [f64; 2]) -> f64 {
        self.height_at_bare(p[0], p[1])
    }
}

/// A world scene's ground: the loaded tile's own terrain under the point (as the physics
/// asks it, `WorldTerrain`'s `Terrain`), `NO_GROUND` where none is loaded (the caller
/// waits for the ground first, `world_starts`).
impl Ground for m7_scene::world::WorldTerrain {
    fn drawn_y(&self, p: [f64; 2]) -> f64 {
        self.tile_at(p[0], p[1])
            .map_or(m7_scene::world::NO_GROUND, |t| t.terrain.drawn_y(p))
    }
    fn bare_y(&self, p: [f64; 2]) -> f64 {
        self.tile_at(p[0], p[1])
            .map_or(m7_scene::world::NO_GROUND, |t| t.terrain.bare_y(p))
    }
}

/// The start flag's cloth keeps this far from every building and wall seen from above
/// [m] (a choice: its swing, 0.22 m either way at most, and a little air).
#[cfg(test)]
pub const CLOTH_CLEAR: f64 = 0.5;

/// Whether `q` lies within `clear` of a building or a wall (a kerb is not one).
#[cfg(test)]
pub(crate) fn near_built(scene: &m7_scene::Scene, q: [f64; 2], clear: f64) -> bool {
    use crate::road_course::near_line;
    scene
        .buildings
        .iter()
        .any(|b| near_line(&b.pts, true, q, clear))
        || scene
            .walls
            .iter()
            .filter(|w| w.kind != m7_scene::format::wall::KERB)
            .any(|w| near_line(&w.pts, false, q, clear))
}

/// The drawn ground's height at `p`: a road's surface where a road holds it, else the
/// ground's.
fn ground_y(t: &SceneTerrain, p: [f64; 2]) -> f64 {
    match t.owner_road(p[0], p[1]) {
        Some(road) => t
            .nearest_on(road, p[0], p[1])
            .map_or(t.height_at_bare(p[0], p[1]), |(s, d, _)| {
                surface_y(t, road, s, d, p)
            }),
        None => t.height_at_bare(p[0], p[1]),
    }
}

/// The course's street under one of its lines, for what is drawn across it: the street at
/// the line's middle and the ground there, each point's asked of the part it lies on (a
/// line may reach over a brick's edge).
struct Across<'a> {
    roads: &'a dyn Roads,
    on: Stretch,
}

impl Across<'_> {
    /// The point `d` to the right of the street's middle and `a` along it (x, z).
    fn at(&self, d: f64, a: f64) -> [f64; 2] {
        let (p, n) = (self.on.at.p, self.on.at.n);
        [p[0] + n[0] * d + n[1] * a, p[1] + n[1] * d - n[0] * a]
    }

    /// How far to the right of the street's middle the point `q` lies [m].
    fn offset(&self, q: [f64; 2]) -> f64 {
        let (p, n) = (self.on.at.p, self.on.at.n);
        (q[0] - p[0]) * n[0] + (q[1] - p[1]) * n[1]
    }

    /// `f` of the ground's own terrain at `q`.
    fn ground(&self, q: [f64; 2], f: impl Fn(&SceneTerrain) -> f64) -> f64 {
        match self.roads.part_at(q[0], q[1]) {
            Some(p) => f(p.terrain()),
            None => f(self.on.on_part().0),
        }
    }

    /// The street's surface at `q`, `d` off its middle: the level nearest the road's design
    /// height, 0.3 m up as `road_view::road_y` asks (the deck on a bridge, not the valley
    /// under it).
    fn road_y(&self, q: [f64; 2], d: f64) -> f64 {
        let (t, ri) = self.on.on_part();
        let level = t.design_y(ri, self.on.s, d) + 0.3;
        self.ground(q, |t| t.level_height_bare(q[0], q[1], level))
    }

    /// The lowest edge of a gate's banner (world y): `HEADROOM` over the highest point
    /// between the posts, `[l, r]` off the middle, of the street and the ground beside it.
    fn banner_bottom(&self, [l, r]: [f64; 2]) -> f64 {
        let smp = &self.on.at;
        let n = ((r - l) / 0.5).ceil() as usize;
        (0..=n)
            .map(|i| {
                let d = l + (r - l) * i as f64 / n as f64;
                let (q, k) = (self.at(d, 0.0), usize::from(d >= 0.0));
                if d.abs() <= smp.hw[k] + smp.verge + smp.kerb[k] {
                    self.road_y(q, d)
                } else {
                    self.ground(q, |t| t.height_at_bare(q[0], q[1]))
                }
            })
            .fold(f64::MIN, f64::max)
            + HEADROOM
    }
}

/// The drawn surface's height at (s, d) of road `road` (`road_view::road_y`), or the
/// ground's beyond the formation.
fn surface_y(t: &SceneTerrain, road: usize, s: f64, d: f64, p: [f64; 2]) -> f64 {
    let smp = road_course::sample_on(t, road, s);
    let edge = if d < 0.0 {
        smp.hw[0] + smp.verge + smp.kerb[0]
    } else {
        smp.hw[1] + smp.verge + smp.kerb[1]
    };
    if d.abs() <= edge {
        // (The level nearest the road's design height, 0.3 m up as `road_view::road_y`
        // asks: the deck on a bridge, not the valley under it.)
        t.level_height_bare(p[0], p[1], t.design_y(road, s, d) + 0.3)
    } else {
        t.height_at_bare(p[0], p[1])
    }
}

/// A start box and flag of a world scene (`world_starts`).
#[derive(Component)]
pub struct WorldStart;

/// How far round a box's middle the ground must be in memory before it is drawn [m]: the
/// box's half diagonal and a little (`BOX_SIDE` 6 m: 4.2 m).
const BOX_GROUND: f64 = 5.0;

/// How far round a line's middle the ground must be in memory before its mark is drawn [m]
/// (a choice: past the posts, some 8 m off the widest street's middle).
const MARK_GROUND: f64 = 15.0;

/// What `world_starts` and `course_marks` drew for: the scene, the reading of the list, and what the courses
/// were built for (`course_run::built_for`).
type StartsKey = (u32, u64, Option<crate::course_run::Built>);

fn starts_key(sim: &crate::sim::Sim, runs: Option<&crate::course_run::Runs>) -> StartsKey {
    (
        sim.scene_gen,
        crate::challenge_list::generation(),
        runs.and_then(crate::course_run::built_for),
    )
}

/// The start boxes and flags of the list's challenges a world scene holds
/// (`challenge_list::in_world`) whose course is built on its ground (`course_run::built`,
/// the list the run reads: a box nothing keeps is not drawn), on the ground of its bricks
/// as a road scene's are on its file's (`drawn_box`, `world::spawn_start`: one path): each
/// drawn once the ground under its box and its flag is in memory (`World::ready_within`),
/// all again for another scene, another reading of the list or other courses built; the
/// coast run's from its own file (`run_box`). A box whose ground is read but holds no tile
/// under it (the world's edge) is not drawn.
#[allow(clippy::type_complexity)]
pub fn world_starts(
    mut commands: Commands,
    sim: Res<crate::SimRes>,
    runs: Option<Res<crate::course_run::Runs>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<WorldStart>>,
    // (what was drawn for; the entries the world holds, built and not yet drawn)
    mut left: Local<
        Option<(
            StartsKey,
            Vec<(
                String,
                crate::challenges::Place,
                crate::challenge_list::Marks,
            )>,
        )>,
    >,
) {
    let runs = runs.as_deref();
    let key = starts_key(&sim.0, runs);
    if left.as_ref().is_none_or(|(k, _)| *k != key) {
        for e in &old {
            commands.entity(e).despawn();
        }
        let todo = match (&sim.0.world, runs) {
            (Some(w), Some(runs)) => crate::challenge_list::in_world(w)
                .into_iter()
                .filter_map(|(e, m)| {
                    let place = crate::course_run::place_of(&e)?;
                    crate::course_run::built(runs, place).then_some((e.id, place, m))
                })
                .collect(),
            _ => Vec::new(),
        };
        *left = Some((key, todo));
    }
    let (Some(w), Some((_, todo))) = (&sim.0.world, left.as_mut()) else {
        return;
    };
    if todo.is_empty() {
        return;
    }
    let coarse = crate::quality::current().light_lot();
    let mut i = 0;
    while i < todo.len() {
        let (id, place, m) = todo[i].clone();
        if !w.ready_within(m.box_at, BOX_GROUND) || !w.ready_within(m.flag_at, 1.0) {
            i += 1;
            continue;
        }
        todo.swap_remove(i);
        let coast = runs.and_then(|r| r.coast.as_ref());
        let b = match coast.filter(|_| place == crate::challenges::Place::Coast) {
            Some(r) => run_box(w.terrain.as_ref(), m, r),
            None => drawn_box(w.terrain.as_ref(), m, None),
        };
        if !on_ground(w.terrain.as_ref(), &b) {
            warn!("world scene: no ground under the start box or flag of {id}: not drawn");
            continue;
        }
        // (The one path, `world::spawn_start`; kept by this system, not the scene's.)
        let spawned = crate::world::spawn_start(
            &mut commands,
            &mut meshes,
            &mut materials,
            &b.placed(place),
            w.terrain.as_ref(),
            coarse,
        );
        for e in spawned {
            commands
                .entity(e)
                .remove::<crate::world::WorldEntity>()
                .insert(WorldStart);
        }
        info!("world scene: the start of {id} drawn");
    }
}

/// Whether a box's middle, its corners and its flag's foot all have ground under them
/// (not `NO_GROUND`, which a world scene answers where no tile is loaded).
fn on_ground(t: &dyn Ground, b: &StartBox) -> bool {
    let h = 0.5 * crate::road_course::BOX_SIDE;
    let (sn, cs) = b.yaw.sin_cos();
    let at = |u: f64, v: f64| [b.mid[0] + cs * u + sn * v, b.mid[2] - sn * u + cs * v];
    let ground = |p: [f64; 2]| t.drawn_y(p) > 0.5 * m7_scene::world::NO_GROUND;
    [at(0.0, 0.0), at(-h, -h), at(-h, h), at(h, -h), at(h, h)]
        .into_iter()
        .all(ground)
        && t.bare_y([b.flag.0[0], b.flag.0[2]]) > 0.5 * m7_scene::world::NO_GROUND
}

/// A mark of the course on screen: its foot (world x, y, z: the middle of its line on
/// the road) and how far along the build-up it comes (0 at the start, 1 at the finish).
#[derive(Component)]
pub struct CourseMark {
    pub foot: [f64; 3],
    pub at: f32,
    /// The start gate's banner's middle (world x, y, z), where the paper falls from as the
    /// run is armed (`burst`); none on the other marks.
    pub burst: Option<[f64; 3]>,
}

/// The build-up's wave: the share of `courses::CONE_FADE_S` it takes to run from the
/// start to the finish; each mark then springs up in the rest (a drawing choice: the
/// last mark is up as the run is armed).
pub const WAVE: f32 = 0.6;

/// The course's marks (bands, gates, banners) are drawn this far from the camera at most
/// [m] (a choice: as far as a band can be made out; at 400 m a banner 1 m high is about 2
/// pixels of a 1080-line view at the chase camera's 62 degrees, `camera.rs`, a band 1 m
/// deep on the road less than one). Measured from the mark's foot, the middle of its line.
pub const MARK_RANGE: f32 = 400.0;

/// Whether the course's marks cast the sun's shadow on this preset: not on `low` (it has
/// no sun shadows, `quality::Preset::shadow`), on the others within `MARK_RANGE` (past it
/// they are not drawn).
pub fn marks_cast(p: crate::quality::Preset) -> bool {
    p.shadow().is_some()
}

/// The course's marks still to be drawn: what for (`StartsKey`), the lines whose ground is
/// not in memory yet, the course's length [m] and the marks' material.
type MarksLeft = (StartsKey, Vec<Mark>, f64, Handle<StandardMaterial>);

/// The marks of the coast run built here (`course_run::Runs::coast`), on a scene file as on
/// scene bricks: each spawned once the ground round it is in memory, all again for another
/// `StartsKey`. A line that does not lie on this ground's street (`Resolved::fits`) is
/// reported and not drawn.
#[allow(clippy::too_many_arguments)]
pub(crate) fn course_marks(
    mut commands: Commands,
    sim: Res<crate::SimRes>,
    runs: Option<Res<crate::course_run::Runs>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<CourseMark>>,
    mut left: Local<Option<MarksLeft>>,
) {
    let Some(runs) = runs else { return };
    let key = starts_key(&sim.0, Some(&runs));
    if left.as_ref().is_none_or(|l| l.0 != key) {
        for e in &old {
            commands.entity(e).despawn();
        }
        let mat = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.8,
            ..default()
        });
        let r = runs.coast.as_deref();
        *left = Some((key, r.map_or(Vec::new(), marks), r.map_or(1.0, |r| r.length()), mat));
    }
    let (Some((_, todo, length, mat)), Some(r), Some(roads)) =
        (left.as_mut(), runs.coast.as_deref(), sim.0.roads())
    else {
        return;
    };
    todo.retain(|m| {
        let p = m.mid();
        if sim.0.world.as_ref().is_some_and(|w| !w.ready_within(p, MARK_GROUND)) {
            return true;
        }
        let fits = r.fits(&road_course::street_of(roads), Some(p)).map_err(|e| e.to_string());
        match fits.and_then(|_| mark_mesh(roads, m).ok_or("no street under it".into())) {
            Ok((mesh, foot, burst)) => {
                let mut e = commands.spawn((
                    CourseMark {
                        foot,
                        at: (m.m / *length).clamp(0.0, 1.0) as f32,
                        burst,
                    },
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_translation(crate::origin::to_render(foot[0], foot[1], foot[2]))
                        .with_scale(Vec3::ZERO),
                    Visibility::Hidden,
                    bevy::camera::visibility::VisibilityRange::abrupt(0.0, MARK_RANGE),
                ));
                if !marks_cast(crate::quality::current()) {
                    e.insert(bevy::light::NotShadowCaster);
                }
            }
            Err(e) => warn!("timed run: the line at km {:.2} is not drawn: {e}", m.m / 1000.0),
        }
        false
    });
}

/// A mark's mesh about its foot (its band, and its gate at the start and the finish), so it
/// can spring up out of the road (`update_marks`); its foot; and the start gate's banner's
/// middle, where the paper falls from (`CourseMark`). None with no street under it. Where the line lies
/// between the carriageways of a divided road, the band is on both and its foot is the line's middle.
pub(crate) fn mark_mesh(roads: &dyn Roads, m: &Mark) -> Option<(Mesh, [f64; 3], Option<[f64; 3]>)> {
    let mid = m.mid();
    let x = Across {
        roads,
        on: roads.street_at(mid[0], mid[1], MARK_GROUND, road_course::which(m.way))?,
    };
    let other = road_course::other_carriageway(roads, &x.on, mid).map(|on| Across { roads, on });
    let y = x.road_y(x.on.at.p, 0.0);
    let p = if other.is_some() { mid } else { x.on.at.p };
    // (The posts by their offsets from the street's middle, left first.)
    let posts = m.posts.map(|p| {
        let [a, b] = p.map(|q| x.offset(q));
        [a.min(b), a.max(b)]
    });
    let mut b = crate::meshes::with_origin(p, || {
        let mut b = MeshBuilder::new();
        std::iter::once(&x).chain(&other).for_each(|x| band(&mut b, x, m.kind));
        if let Some(posts) = posts {
            gate(&mut b, &x, m.kind, posts);
        }
        b
    });
    for v in b.pos.iter_mut() {
        v[1] -= y as f32;
    }
    let burst = posts.filter(|_| m.kind == Kind::Start).map(|posts| {
        let q = x.at(0.5 * (posts[0] + posts[1]), 0.0);
        [q[0], x.banner_bottom(posts) + 0.5 * BANNER_H, q[1]]
    });
    Some((b.build(), [p[0], y, p[1]], burst))
}

/// How much of a mark shows at `level` (0..1, `course_run::accepted` eased) when it comes
/// at `at` along the build-up: 0 until the wave reaches it, then up to 1 over the rest of
/// the build-up with an overshoot of about a tenth that settles (a drawing choice).
pub fn spring(level: f32, at: f32) -> f32 {
    let k = ((level - at * WAVE) / (1.0 - WAVE)).clamp(0.0, 1.0);
    // (Back-out easing: 1 + c3 (k - 1)^3 + c1 (k - 1)^2, the overshoot 10 % at c1 = 1.70158.)
    let (c1, c3) = (1.70158f32, 2.70158f32);
    let u = k - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

/// The course's marks follow the run (`course_run::accepted`): hidden until it is
/// accepted, then built up from the start outward, and taken down from the finish back
/// when it is left. Placed in render space every frame (the origin moves with the car).
/// A new preset casts their shadows or not (`marks_cast`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_marks(
    mut commands: Commands,
    time: Res<Time>,
    runs: Res<crate::course_run::Runs>,
    mut q: Query<(Entity, &CourseMark, &mut Transform, &mut Visibility)>,
    mut cast: Local<Option<(bool, usize)>>,
    mut eased: Local<f32>,
    mut paper: Local<Option<(Handle<Mesh>, Vec<Handle<StandardMaterial>>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // (The marks of a new scene are spawned as the preset says; a new preset, or new
    // marks, set again.)
    let now = (marks_cast(crate::quality::current()), q.iter().count());
    if *cast != Some(now) {
        *cast = Some(now);
        for (e, _, _, _) in &q {
            if now.0 {
                commands.entity(e).remove::<bevy::light::NotShadowCaster>();
            } else {
                commands.entity(e).insert(bevy::light::NotShadowCaster);
            }
        }
    }
    let want = crate::course_run::accepted(&runs, crate::challenges::Place::Coast) as f32;
    // (Rising, it follows the run's own clock; falling, it takes the same second back.)
    let rate = time.delta_secs() / crate::courses::CONE_FADE_S as f32;
    let before = *eased;
    *eased = if want >= *eased {
        want
    } else {
        (*eased - rate).max(want)
    };
    // Armed: the paper falls from the start gate.
    if before < 1.0 && *eased >= 1.0 {
        if let Some(at) = q.iter().find_map(|(_, m, _, _)| m.burst) {
            let (mesh, mats) = paper.get_or_insert_with(|| {
                (
                    meshes.add(Rectangle::new(PAPER[0], PAPER[1])),
                    PAPER_COLOURS
                        .iter()
                        .map(|c| {
                            materials.add(StandardMaterial {
                                base_color: Color::srgb(c[0], c[1], c[2]),
                                perceptual_roughness: 0.7,
                                double_sided: true,
                                cull_mode: None,
                                ..default()
                            })
                        })
                        .collect(),
                )
            });
            burst(&mut commands, at, mesh, mats, time.elapsed_secs_f64());
        }
    }
    for (_, m, mut t, mut vis) in &mut q {
        let k = if *eased > 0.0 { spring(*eased, m.at) } else { 0.0 };
        let v = if k > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != v {
            *vis = v;
        }
        let at = crate::origin::to_render(m.foot[0], m.foot[1], m.foot[2]);
        let s = Vec3::splat(k);
        if t.translation != at || t.scale != s {
            t.translation = at;
            t.scale = s;
        }
    }
}

/// A piece of the paper that falls from the start gate as the coast run is armed: where
/// it is (world x, y, z), how it moves [m/s] and turns [rad/s], and how long it has been
/// falling [s].
#[derive(Component)]
pub struct Paper {
    pub at: [f64; 3],
    pub v: Vec3,
    pub spin: Vec3,
    pub age: f32,
    /// The road's height under the banner: a piece lies there once down.
    pub floor: f64,
}

/// A piece of paper's size [m] (a choice: a scrap that reads at a few car lengths).
const PAPER: [f32; 2] = [0.07, 0.05];
/// How many pieces fall (a choice), and their colours.
const PAPER_N: usize = 120;
const PAPER_COLOURS: [[f32; 3]; 6] = [
    [0.93, 0.78, 0.18],
    [0.16, 0.52, 0.27],
    [0.85, 0.22, 0.20],
    [0.20, 0.42, 0.80],
    [0.93, 0.93, 0.91],
    [0.90, 0.45, 0.15],
];
/// How long a piece lasts [s] (a choice: down from the banner's 5 m and a few seconds on
/// the road), and how fast paper this light falls in still air at most [m/s] (an estimate:
/// light paper flutters down at about 1 to 2 m/s).
const PAPER_LIFE: f32 = 7.0;
const PAPER_FALL: f32 = 1.5;

/// The paper's pieces, spread along the banner and thrown out a little either way
/// (`seed`: a different fall each time).
fn burst(
    commands: &mut Commands,
    at: [f64; 3],
    mesh: &Handle<Mesh>,
    mats: &[Handle<StandardMaterial>],
    seed: f64,
) {
    // (A small generator of its own: the fall needs no more, and no dependency.)
    let mut x = (seed.to_bits() ^ 0x9E37_79B9_7F4A_7C15) | 1;
    let mut rnd = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as f32 / (1u64 << 53) as f32
    };
    for i in 0..PAPER_N {
        let (a, b, c) = (rnd() - 0.5, rnd() - 0.5, rnd());
        commands.spawn((
            crate::world::WorldEntity,
            Paper {
                at: [at[0] + 4.0 * a as f64, at[1], at[2] + 4.0 * b as f64],
                v: Vec3::new(3.0 * a, 1.0 + 2.0 * c, 3.0 * b),
                spin: Vec3::new(8.0 * (rnd() - 0.5), 8.0 * (rnd() - 0.5), 8.0 * (rnd() - 0.5)),
                age: 0.0,
                floor: at[1] - HEADROOM - 0.5 * BANNER_H + 0.02,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mats[i % mats.len()].clone()),
            Transform::from_translation(crate::origin::to_render(at[0], at[1], at[2])),
        ));
    }
}

/// The paper falls: thrown out, slowed by the air to its fluttering pace, turning as it
/// goes, lying on the road once down, and gone after `PAPER_LIFE`.
pub(crate) fn update_paper(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Paper, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (e, mut p, mut t) in &mut q {
        p.age += dt;
        if p.age > PAPER_LIFE {
            commands.entity(e).despawn();
            continue;
        }
        // (Drag towards the falling pace: a time constant of a quarter second, a choice.)
        let target = Vec3::new(0.0, -PAPER_FALL, 0.0);
        let k = (dt / 0.25).min(1.0);
        p.v = p.v + (target - p.v) * k;
        if p.at[1] <= p.floor {
            continue;
        }
        let v = p.v;
        p.at = [
            p.at[0] + (v.x * dt) as f64,
            p.at[1] + (v.y * dt) as f64,
            p.at[2] + (v.z * dt) as f64,
        ];
        let spin = p.spin * dt;
        t.rotation = (t.rotation * Quat::from_euler(EulerRot::XYZ, spin.x, spin.y, spin.z)).normalize();
        t.translation = crate::origin::to_render(p.at[0], p.at[1], p.at[2]);
    }
}

/// The band across the asphalt, draped on the surface: squares of `SQUARE`, chequered at
/// the start and finish, yellow at a split.
fn band(b: &mut MeshBuilder, x: &Across, kind: Kind) {
    let smp = &x.on.at;
    let at = |d: f64, a: f64| {
        let q = x.at(d, a);
        // (Lifted over the road's own paint, at `PAINT_LIFT`, so the band is drawn over a
        // centre line it crosses: a choice.)
        crate::road_view::v3(q[0], x.road_y(q, d) + 1.6 * PAINT_LIFT, q[1])
    };
    let (l, r) = (-smp.hw[0], smp.hw[1]);
    let cols = ((r - l) / SQUARE).round().max(1.0) as usize;
    let rows = (BAND / SQUARE).round().max(1.0) as usize;
    for i in 0..cols {
        let (d0, d1) = (
            l + (r - l) * i as f64 / cols as f64,
            l + (r - l) * (i + 1) as f64 / cols as f64,
        );
        for j in 0..rows {
            let (a0, a1) = (
                -0.5 * BAND + BAND * j as f64 / rows as f64,
                -0.5 * BAND + BAND * (j + 1) as f64 / rows as f64,
            );
            b.colour = match kind {
                Kind::Split => SPLIT_YELLOW,
                _ if (i + j) % 2 == 0 => WHITE,
                _ => BLACK,
            };
            let c = at(0.5 * (d0 + d1), 0.5 * (a0 + a1));
            b.quad(
                at(d0, a0),
                at(d1, a0),
                at(d1, a1),
                at(d0, a1),
                Some(c - Vec3::Y),
            );
        }
    }
}

/// Two slim posts on the pavements (the file's) and the banner between them.
fn gate(b: &mut MeshBuilder, x: &Across, kind: Kind, posts: [f64; 2]) {
    let n = x.on.at.n;
    let [l, r] = posts;
    let bottom = x.banner_bottom(posts) as f32;
    let top = bottom + BANNER_H as f32;
    let across = Vec3::new(n[0] as f32, 0.0, n[1] as f32);
    let rot = Quat::from_rotation_arc(Vec3::X, across);
    let pt = |d: f64| x.at(d, 0.0);
    // The posts, from 0.2 m into the ground (no gap on a slope) to 0.1 m over the
    // banner's top (choices).
    b.colour = POST_GREY;
    for d in [l, r] {
        let q = pt(d);
        let g = x.ground(q, |t| t.height_at_bare(q[0], q[1])) as f32 - 0.2;
        let h = 0.5 * (top + 0.1 - g);
        let half = POST_HALF as f32;
        b.cuboid(
            crate::road_view::v3(q[0], (g + h) as f64, q[1]),
            Vec3::new(half, h, half),
            rot,
        );
    }
    // The banner: a panel between the posts' inner faces.
    let post = POST_HALF;
    let (l_in, r_in) = (l + post, r - post);
    let span = r_in - l_in;
    let mid = pt(0.5 * (l_in + r_in));
    let centre = crate::road_view::v3(mid[0], (0.5 * (bottom + top)) as f64, mid[1]);
    let half = Vec3::new(
        0.5 * span as f32,
        0.5 * BANNER_H as f32,
        0.5 * BANNER_T as f32,
    );
    match kind {
        Kind::Start => {
            // Green, a white band 0.12 m deep along its top and bottom edges (a choice).
            b.colour = START_GREEN;
            b.cuboid(centre, half, rot);
            b.colour = WHITE;
            for k in [-1.0f32, 1.0] {
                let c = centre + Vec3::Y * k * (0.5 * BANNER_H as f32 - 0.06);
                b.cuboid(c, Vec3::new(half.x + 0.005, 0.06, half.z + 0.01), rot);
            }
        }
        _ => {
            // Chequered: two rows of squares about `SQUARE` wide.
            let cols = (span / SQUARE).round().max(1.0) as usize;
            let w = span / cols as f64;
            for i in 0..cols {
                for j in 0..2 {
                    b.colour = if (i + j) % 2 == 0 { WHITE } else { BLACK };
                    let d = l_in + w * (i as f64 + 0.5);
                    let q = pt(d);
                    let y = bottom + (BANNER_H as f32) * (0.25 + 0.5 * j as f32);
                    b.cuboid(
                        crate::road_view::v3(q[0], y as f64, q[1]),
                        Vec3::new(0.5 * w as f32, 0.25 * BANNER_H as f32, half.z),
                        rot,
                    );
                }
            }
        }
    }
}

/// One of the route hints' cones on screen: its index in `Sim::hint_cones`, and how far
/// along the course's build-up it comes (`spring`; 0 at the start, 1 at the finish).
#[derive(Component)]
pub struct HintCone(pub usize, pub f32);

/// The route hints' cones are drawn this far from the camera at most [m] (a choice: they
/// matter at a junction ahead; past it a cone is a few pixels).
pub const HINT_RANGE: f32 = 350.0;

/// The route hints' cones (`Sim::hint_cones`) on screen: spawned when they are put out,
/// gone when they are taken in, moved with the physics every frame (render space). While
/// the run is being armed each springs up as the build-up's wave reaches it (`spring`).
pub(crate) fn show_hint_cones(
    mut commands: Commands,
    sim: Res<crate::SimRes>,
    runs: Res<crate::course_run::Runs>,
    rewind: Res<crate::telemetry::Rewind>,
    mut seen: Local<Option<u32>>,
    mut assets: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(Entity, &HintCone, &mut Transform)>,
) {
    let sim = &sim.0;
    if *seen != Some(sim.hint_gen) {
        *seen = Some(sim.hint_gen);
        for (e, _, _) in &q {
            commands.entity(e).despawn();
        }
        let (mesh, mat) = assets
            .get_or_insert_with(|| {
                (
                    meshes.add(crate::world::cone_mesh()),
                    materials.add(StandardMaterial {
                        base_color: Color::WHITE,
                        perceptual_roughness: 0.5,
                        ..default()
                    }),
                )
            })
            .clone();
        // (How far along the course each cone's side road meets it, as a share of the
        // course.)
        // (Spawned at the size they spring to now, so none shows whole for a frame.)
        let level = crate::course_run::accepted(&runs, crate::challenges::Place::Coast) as f32;
        for (i, c) in sim.hint_cones.iter().enumerate() {
            let p = c.base_position();
            let at = runs
                .coast
                .as_ref()
                .and_then(|r| {
                    let (m, _) = r.locate(runs.hint_spot(i)?)?;
                    Some((m / r.length().max(1.0)).clamp(0.0, 1.0) as f32)
                })
                .unwrap_or(0.0);
            commands.spawn((
                HintCone(i, at),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(crate::origin::to_render(p.x, p.y, p.z))
                    .with_scale(Vec3::splat(match sim.hint_is_out(i) {
                        true if level > 0.0 => spring(level, at),
                        true => 1.0,
                        false => 0.0,
                    })),
                bevy::camera::visibility::VisibilityRange::abrupt(0.0, HINT_RANGE),
            ));
        }
        return;
    }
    // (No run accepted: the cones are out for a picture, `M7_HINT_CONES`, and stand.)
    let level = crate::course_run::accepted(&runs, crate::challenges::Place::Coast) as f32;
    let shown = crate::changes::At::shown(&rewind);
    for (_, h, mut t) in &mut q {
        // (One whose ground is not in memory is not there.)
        if !sim.hint_is_out(h.0) {
            t.scale = Vec3::ZERO;
            continue;
        }
        if let Some(c) = sim.cone_at(h.0, true, shown) {
            let at = crate::origin::to_render(c.base[0], c.base[1], c.base[2]);
            let rot = Quat::from_array(c.q.map(|v| v as f32));
            let scale = Vec3::splat(if level > 0.0 { spring(level, h.1) } else { 1.0 });
            if t.translation != at || t.rotation != rot || t.scale != scale {
                t.translation = at;
                t.rotation = rot;
                t.scale = scale;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::SceneId;
    use crate::sim::Sim;

    /// A world scene of bricks (`M7_WORLD`, cut from the coast road's scene) draws the coast
    /// run's start as the scene file does: its box, START board and flag on the same spots
    /// (1 cm, as the bricks' other answers, `parity_tests`), as high over its own ground (the two
    /// grounds are not the same to the centimetre), the box's
    /// painted sides over it by the paint's lift, with the start's spot for the minimap's dot
    /// and the arrow; nothing of it before its ground is read. Skipped without the bricks or
    /// the scene (`M7_SCENES`); the test never reads the network.
    #[test]
    fn a_world_of_bricks_draws_the_coast_start_as_the_scene_file_does() {
        use crate::challenges::Place;
        let mut file = Sim::new();
        if std::env::var_os("M7_WORLD").is_none() || file.set_scene(SceneId::TusaCefalu).is_err() {
            eprintln!("no bricks (M7_WORLD) or no coast scene (M7_SCENES): skipped");
            return;
        }
        let mut bricks = crate::road_bricks_tests::on_the_coast().expect("the coast's bricks");
        let r = road_course::here(&bricks).expect("the coast run on these bricks");
        let a = start_box(&file.road.clone().unwrap()).expect("the file's start box");
        let w = bricks.world.clone().unwrap();
        let mut runs = crate::course_run::Runs::for_tests();
        // (Far from the box, on the route.)
        assert!(w.read_round(r.route.pts[1_000], &mut bricks.layout));
        crate::course_run::step(&mut runs, &mut bricks, false);
        assert!(crate::course_run::built(&runs, Place::Coast));
        let list = crate::challenge_list::list();
        let entry = list.iter().find(|e| e.id == Place::Coast.key()).unwrap();
        let here = crate::course_run::marks_here(&bricks, entry).expect("the entry's marks");

        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        let there = w.ready_within(r.box_at.0, BOX_GROUND);
        world.insert_resource(crate::SimRes(bricks));
        world.insert_resource(runs);
        let draw = world.register_system(world_starts);
        let spots = |world: &mut World| {
            let mut q = world.query::<&crate::world::StartSpot>();
            q.iter(world).map(|s| (s.place, s.at)).collect::<Vec<_>>()
        };
        world.run_system(draw).unwrap();
        assert_eq!(spots(&mut world).is_empty(), !there, "with its ground");
        assert!(w.read_round(r.box_at.0, &mut world.resource_mut::<crate::SimRes>().0.layout));
        world.run_system(draw).unwrap();
        let [(place, at)] = spots(&mut world)[..] else {
            panic!("one start");
        };
        assert_eq!((place, at), (Place::Coast, run_box(w.terrain.as_ref(), here.clone(), &r).mid));

        let b = run_box(w.terrain.as_ref(), here, &r);
        assert!((a.yaw - b.yaw).abs() < 1e-3, "{} against {}", a.yaw, b.yaw);
        let (fb, bb) = (a.board.expect("a board"), b.board.expect("a board"));
        for (what, p, q) in [("box", a.mid, b.mid), ("flag", a.flag.0, b.flag.0), ("board", fb.0, bb.0)] {
            // (over the ground under it)
            let up = |g: &dyn Ground, p: [f64; 3]| [p[0], p[1] - g.bare_y([p[0], p[2]]), p[2]];
            let (p, q) = (up(file.road.as_ref().unwrap().terrain.as_ref(), p), up(w.terrain.as_ref(), q));
            let off = (0..3).map(|k| (p[k] - q[k]).abs()).fold(0.0, f64::max);
            assert!(off <= 0.01, "{what}: {p:?} against {q:?}");
        }
        // The painted sides on the bricks' ground, over it by the paint's lift.
        let m = crate::world::start_paint(&b.placed(Place::Coast), w.terrain.as_ref());
        assert!(!m.pos.is_empty());
        let o = crate::meshes::origin();
        for v in &m.pos {
            let q = [v[0] as f64 + o[0], v[2] as f64 + o[1]];
            let up = v[1] as f64 - w.terrain.drawn_y(q);
            assert!(up > 0.0 && up < 0.1, "{up} m over the ground at {q:?}");
        }
    }
}

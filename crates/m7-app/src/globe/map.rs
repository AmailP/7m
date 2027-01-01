//! The map close in on the globe, drawn from the scene bricks in memory: the relief from the heights of the
//! `open/` folder, the water, the land cover, the roads and the houses from the map of `osm/`. Two looks, light and dark
//! ([`Ink`]): the dark one has the game's own ground colours.
//!
//! **Pictures.** A level-9 cell and a brick (level 11) each have a picture of relief, water and cover, laid on the sphere.
//! Only those in view are drawn, those nearest the middle first, a few at a time beside the game ([`stream`]), as large as
//! the screen can show ([`side_for`]); a cell's squares go as its picture comes in. Those out of view go when all
//! take more than [`KEPT`] bytes, and none is left when the globe is closed. Nothing is written to a file: a picture holds what the two folders'
//! licences keep apart.
//!
//! **Lines.** Roads, streams, rails and houses are one mesh, made beside the game for the height and the cells in view, so
//! that a road is about as wide on screen from every height.
//!
//! The drawing is `picture` and `lines`, plain functions of the bricks' records; here is when what is drawn.

use super::*;
use crate::road_view;
use lines::{ears, lines_mesh, rank_of, Lines, Way, RAIL, STREAM, TRACK};
use m7_open_format::Far;
use m7_osm_format::{key, line, over, way, Brick as Map};
use m7_scene::s2frame::S2Frame;
use picture::{coarse_field, fine_field, image, node_of, picture, sheet, soft, Box2, Slow, FADE};
use crate::world_folders::{held, Held};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};

mod lines;
mod picture;

type C3 = [f32; 3];
type P = [f64; 2];

/// The map fades in between these heights [km]; above, the squares alone. (Chosen from pictures.)
const FROM: [f64; 2] = [420.0, 260.0];
/// The bricks' own pictures fade in over the cells' between these [km].
const BRICKS_FROM: [f64; 2] = [90.0, 65.0];
/// Under this height the roads are the bricks' own, all of them; above, the far maps' main roads [km].
const STREETS_FROM: f64 = 45.0;
/// Pictures out of view are let go of past this [bytes]. Those in view stay: at most some 80 MB with the bricks of 30 December 2026
/// (at 3840x2160 twelve bricks at 1024 pixels and seven cells at 512).
const KEPT: usize = 128_000_000;
/// So many cells' lines are kept beyond those in view: past it, only those.
const LINES_KEPT: usize = 128;
/// The pictures handed to the graphics card in a frame at most, beyond the first [bytes].
const A_FRAME: usize = 6_000_000;

/// The colours of the globe and its map in a look (sRGB). A choice, by eye.
pub(super) struct Ink {
    pub sea: C3,
    pub land: C3,
    pub coast: Color,
    pub grid: C3,
    water: C3,
    shore: C3,
    house: C3,
    edge: C3,
}

const PALE: Ink = Ink {
    sea: SEA,
    land: LAND,
    coast: Color::WHITE,
    grid: GRID,
    water: [0.60, 0.78, 0.90],
    shore: [0.36, 0.55, 0.70],
    house: [0.70, 0.60, 0.55],
    edge: [0.50, 0.42, 0.36],
};
const DARK: Ink = Ink {
    sea: [0.105, 0.185, 0.265],
    land: [0.300, 0.330, 0.225],
    coast: Color::srgb(0.85, 0.95, 1.0),
    grid: [0.80, 0.86, 0.92],
    water: [0.150, 0.270, 0.380],
    shore: [0.320, 0.460, 0.560],
    house: [0.680, 0.590, 0.530],
    edge: [0.120, 0.105, 0.085],
};

impl Ink {
    pub fn of(dark: bool) -> &'static Ink {
        if dark { &DARK } else { &PALE }
    }
}

/// `M7_GLOBE_MAP=light`, `dark` or `off`, for pictures.
fn asked_look() -> Option<&'static str> {
    static M: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::env::var("M7_GLOBE_MAP").ok()).as_deref()
}

fn file() -> PathBuf {
    crate::paths::dirs().config.join("globe.json")
}

/// Whether the globe starts dark: as asked for, else as last left (`kept`: not in a tool's run), else dark.
pub(super) fn starts_dark(kept: bool) -> bool {
    match asked_look() {
        Some(l) => l == "dark",
        None => !kept || crate::store::read_to_string(&file()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).is_none_or(|v| v["dark"] != false),
    }
}

pub(super) fn keep_dark(dark: bool) {
    let path = file();
    if let Some(d) = path.parent() {
        let _ = crate::store::create_dir_all(d);
    }
    if let Err(e) = crate::store::write(&path, &serde_json::json!({ "dark": dark }).to_string()) {
        warn!("cannot save {}: {e}", path.display());
    }
}

/// How much of the map is seen from a height.
pub(super) fn seen_from(up: f64) -> f32 {
    if asked_look() == Some("off") {
        return 0.0;
    }
    between(FROM, up)
}

/// 0 at the first height and above, 1 at the second and under.
fn between(h: [f64; 2], up: f64) -> f32 {
    soft(0.0, 1.0, ((h[0] / up).ln() / (h[0] / h[1]).ln()) as f32)
}

/// Whether something of the map in view is still on its way (a screenshot waits for it).
static COMING: AtomicBool = AtomicBool::new(false);

pub fn coming() -> bool {
    COMING.load(Ordering::Relaxed)
}

/// One opening of the map, to its end: when the globe is closed or shows another folder. Its jobs look at it, so as not to go
/// on for a map that is gone, and what they send is known by it.
#[derive(Clone, Default)]
struct Turn(Arc<AtomicBool>);

impl Turn {
    fn end(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// An error once it has ended.
    fn lasts(&self) -> Result<(), String> {
        if self.0.load(Ordering::Relaxed) { Err("the map is gone".into()) } else { Ok(()) }
    }
}

/// The bricks the map is drawn from.
struct Set {
    /// Looked at before each cell is read: a cell of an address may take long.
    turn: Turn,
    regions: Arc<[Arc<crate::world_bricks::Bricks>]>,
    /// The level-9 cells with ground, each with the region that lists it.
    far: BTreeMap<Cell, usize>,
    bricks: BTreeSet<Cell>,
    /// The cells whose roads and houses are drawn: the bricks and those round them.
    streets: BTreeSet<Cell>,
    /// What was read last for the map, apart from what the game holds of the same bricks for the car's ground.
    fars: Held<Far>,
    maps: Held<Map>,
}

/// So many of each are held: a cell's picture needs the eight round it, on every thread.
const HELD: usize = 96;

/// The cells a view needs: the pictures of the level-9 cells and of the bricks, and the cells whose streets are drawn.
struct Needs {
    nines: Vec<Cell>,
    bricks: Vec<Cell>,
    streets: Vec<Cell>,
}

fn round(c: Cell) -> impl Iterator<Item = Cell> {
    std::iter::once(c).chain(c.neighbours().into_iter().flatten())
}

impl Set {
    fn open(home: &std::path::Path, turn: Turn) -> Result<Set, String> {
        let regions = crate::world_bricks::regions(home)?;
        let mut far = BTreeMap::new();
        for (n, b) in regions.iter().enumerate() {
            for (c, _) in b.far_cells() {
                far.entry(c).or_insert(n);
            }
        }
        let bricks: BTreeSet<Cell> = regions.iter().flat_map(|b| b.brick_cells()).filter_map(Cell::from_id).collect();
        let streets = bricks.iter().flat_map(|c| round(*c)).collect();
        Ok(Set { turn, regions, far, bricks, streets, fars: default(), maps: default() })
    }

    fn own(&self, c: Cell) -> Option<&crate::world_bricks::Bricks> {
        self.regions.iter().find(|b| b.cell == c.parent(b.cell.level)).map(|b| &**b)
    }

    /// The cells a view of `w` by `h` points needs, the nearest to its middle first: none from too far up.
    fn needs(&self, v: View, w: f64, h: f64) -> Needs {
        let near = |c: &Cell| {
            let k = c.corners_xyz();
            g::angle(unit([0, 1, 2].map(|i| k[0][i] + k[1][i] + k[2][i] + k[3][i])), v.middle())
        };
        let seen = |cells: &mut dyn Iterator<Item = &Cell>, on: bool| -> Vec<Cell> {
            let on = on && seen_from(v.height) > 0.0;
            let mut out: Vec<Cell> = if on { cells.filter(|c| in_view(v, **c, w, h)).copied().collect() } else { Vec::new() };
            out.sort_by(|a, b| near(a).total_cmp(&near(b)));
            out
        };
        Needs {
            nines: seen(&mut self.far.keys(), true),
            bricks: seen(&mut self.bricks.iter(), between(BRICKS_FROM, v.height) > 0.0),
            streets: seen(&mut self.streets.iter(), v.height < STREETS_FROM),
        }
    }

    /// The heights of `c` and of the cells round it that have any.
    fn heights(&self, c: Cell) -> Result<Vec<Arc<Far>>, String> {
        let one = |n: Cell| match n.level {
            9 => self.far.get(&n).map(|r| &*self.regions[*r]),
            _ => (self.bricks.contains(&n) && n.parent(5) == c.parent(5)).then(|| self.own(n)).flatten(),
        };
        round(c).filter_map(|n| Some((n, one(n)?))).map(|(n, b)| self.turn.lasts().and_then(|_| held(&self.fars, HELD, n, || b.two.read_far(n)))).collect()
    }

    /// The maps of `c` and of the cells round it in its frame.
    fn maps(&self, c: Cell) -> Result<Vec<Arc<Map>>, String> {
        round(c).filter(|n| n.parent(5) == c.parent(5)).filter_map(|n| self.map(n)).collect()
    }

    /// The map of a cell: seen from far of a level-9 one. None outside the regions.
    fn map(&self, c: Cell) -> Option<Result<Arc<Map>, String>> {
        let two = &self.own(c)?.two;
        Some(self.turn.lasts().and_then(|_| held(&self.maps, HELD, c, || if c.level == 9 { two.read_far_map(c) } else { two.read_map(c) })))
    }

    /// The picture of a cell, `side` pixels wide, and what it is laid on.
    fn draw(&self, c: Cell, side: usize, dark: bool) -> Result<(Image, Mesh), String> {
        let f = m7_open_format::frame_of(c);
        let nine = c.parent(9);
        let listed: BTreeSet<Cell> = round(nine).filter(|n| self.far.contains_key(n)).collect();
        let field = coarse_field(&f, nine, &self.heights(nine)?, &listed);
        let coarse = |x: f64, z: f64| {
            let [u, v] = node_of(f.xyz(x, z));
            field.at(u, v)
        };
        let b = Box2::round(f.bbox(c), side);
        let look = dark.then(|| self.own(c).and_then(|b| b.look())).flatten();
        let tinted = |f: &dyn Fn() -> Vec<C3>| road_view::with_area_look(look.clone(), f);
        let maps = self.maps(c)?;
        let (pixels, mesh) = if c.level == 9 {
            let gone: Vec<_> = c.neighbours().into_iter().flatten().filter(|n| !self.far.contains_key(n)).map(|n| f.corners(n)).collect();
            let clear = |p: P| gone.iter().map(|k| crate::landmarks::off(p, k)).fold(f64::INFINITY, f64::min);
            let slow = Slow::of(&b, |x, z| coarse(x, z).0, |_| 0.0);
            (tinted(&|| picture(&b, coarse, &slow, &maps, false, dark)), sheet(&f, c, &b, |p| soft(0.0, 1.0, (clear(p) / FADE) as f32)))
        } else {
            let (fine, t) = fine_field(&b, &self.heights(c)?, &coarse);
            let inner = |p: P| {
                let nk = t.len() / fine.ni;
                let at = |d: usize, first: i64, n: usize| ((p[d] / 16.0).round() as i64 - first).clamp(0, n as i64 - 1) as usize;
                t[at(1, fine.k0, nk) * fine.ni + at(0, fine.i0, fine.ni)]
            };
            let slow = Slow::of(&b, |x, z| coarse(x, z).0, inner);
            (tinted(&|| picture(&b, |x, z| fine.at(x / 16.0, z / 16.0), &slow, &maps, true, dark)), sheet(&f, c, &b, |_| 1.0))
        };
        Ok((image(pixels, side), mesh))
    }

    /// The lines of a cell: of a level-9 one the far map's main roads, of a finer one all, and the houses.
    fn lines(&self, c: Cell) -> Result<Lines, String> {
        let Some(m) = self.map(c).transpose()? else { return Ok(Lines::default()) };
        let f = m7_osm_format::frame_of(c);
        let there = |p: &[i32; 2]| unit(f.xyz(p[0] as f64 * 0.01, p[1] as f64 * 0.01));
        let mut out = Lines::default();
        for l in m.lines.iter().filter(|l| l.kind == line::MAIN_ROAD) {
            // (cut by the finer cell each piece lies in: it gives way to that cell's own roads)
            out.ways.extend(by_cell(&l.pts.iter().map(there).collect::<Vec<_>>()));
        }
        for r in m.roads.iter().filter(|r| !r.pts.is_empty()) {
            for (n, w) in r.ways.iter().enumerate() {
                let place = |from: u32| (from.saturating_sub(r.first) as usize + r.cut[0] as usize).min(r.pts.len() - 1);
                let (a, b) = (if n == 0 { 0 } else { place(w.from) }, r.ways.get(n + 1).map_or(r.pts.len() - 1, |w| place(w.from)));
                if b > a {
                    out.ways.push(Way { rank: rank_of(w.kind), under: w.tags.is(key::OVER, over::TUNNEL), of: None, pts: r.pts[a..=b].iter().map(there).collect() });
                }
            }
        }
        for l in m.paths.iter().filter(|l| l.kind == way::TRACK) {
            out.ways.push(Way { rank: TRACK, under: l.tags.is(key::OVER, over::TUNNEL), of: None, pts: l.pts.iter().map(there).collect() });
        }
        for l in m.lines.iter().filter(|l| l.kind == line::RAILWAY || l.kind == line::STREAM) {
            out.ways.push(Way { rank: if l.kind == line::STREAM { STREAM } else { RAIL }, under: l.tags.is(key::OVER, over::TUNNEL), of: None, pts: l.pts.iter().map(there).collect() });
        }
        for h in m.houses.iter().filter(|h| h.pts.len() > 2) {
            let p: Vec<P> = h.pts.iter().map(|p| [(p[0] - h.pts[0][0]) as f64, (p[1] - h.pts[0][1]) as f64]).collect();
            out.houses.extend(ears(&p).into_iter().flatten().map(|i| there(&h.pts[i])));
        }
        Ok(out)
    }
}

/// What the lines' mesh was made for.
#[derive(Clone, PartialEq)]
struct Made {
    up: f64,
    dark: bool,
    of: BTreeSet<Cell>,
}

/// A main road seen from far as pieces, each with the level-11 cell it lies in, to some 100 m.
fn by_cell(l: &[[f64; 3]]) -> Vec<Way> {
    let mut out: Vec<Way> = Vec::new();
    for w in l.windows(2) {
        let n = (g::angle(w[0], w[1]) * R / 0.2).ceil().max(1.0);
        let at = |k: f64| [0, 1, 2].map(|i| w[0][i] + (w[1][i] - w[0][i]) * k / n);
        for k in 0..n as usize {
            let (a, b) = (at(k as f64), at(k as f64 + 1.0));
            let of = Some(Cell::of_xyz([0, 1, 2].map(|i| a[i] + b[i]), 11));
            match out.last_mut().filter(|l| l.of == of) {
                Some(l) => l.pts.push(b),
                None => out.push(Way { rank: 2, under: false, of, pts: vec![a, b] }),
            }
        }
    }
    out
}

/// What is asked for of a cell.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum What {
    Picture,
    Lines,
}

/// What comes back from beside the game.
enum Done {
    Open(Result<Set, String>),
    Picture { cell: Cell, side: usize, dark: bool, made: Result<(Image, Mesh), String> },
    Lines(Cell, Result<Lines, String>),
    Mesh(Made, Option<Mesh>),
}

/// A cell's picture on the globe.
struct Piece {
    entity: Entity,
    look: Handle<StandardMaterial>,
    side: usize,
    dark: bool,
    /// When it was first shown, and last in view [s].
    born: f64,
    seen: f64,
    alpha: f32,
}

fn bytes(side: usize) -> usize {
    side * side * 16 / 3
}

/// The map there is, and what is on its way.
#[derive(Resource)]
pub(super) struct Drawn {
    /// The folder it is of; what comes of an earlier one is dropped (`turn`).
    home: Option<PathBuf>,
    turn: Turn,
    set: Option<Arc<Set>>,
    /// The folder's lists could not be read: there is no map.
    refused: bool,
    give: Sender<(Turn, Done)>,
    take: Mutex<Receiver<(Turn, Done)>>,
    pieces: BTreeMap<Cell, Piece>,
    asked: BTreeSet<Cell>,
    lines: BTreeMap<Cell, Arc<Lines>>,
    lines_asked: BTreeSet<Cell>,
    /// Those that could not be read: how often, and when they are asked for again [s].
    failed: HashMap<(Cell, What), (u32, f64)>,
    mesh: Option<(Entity, Made)>,
    mesh_asked: bool,
    ways: Option<Handle<StandardMaterial>>,
}

impl Default for Drawn {
    fn default() -> Drawn {
        let (give, take) = channel();
        Drawn { home: None, turn: default(), set: None, refused: false, give, take: Mutex::new(take), pieces: default(), asked: default(), lines: default(), lines_asked: default(), failed: default(), mesh: None, mesh_asked: false, ways: None }
    }
}

impl Drawn {
    /// How much of a lit square is seen: what its cell's picture leaves, so that one goes as the other comes in.
    pub fn square(&self, c: Cell) -> f32 {
        let picture = if c.level >= 9 { self.pieces.get(&c.parent(9)) } else { None };
        1.0 - picture.map_or(0.0, |p| p.alpha)
    }

    /// It could not be read: asked for again after the store's pauses, longer each time (an address may have no answer for
    /// long). Whether it is the first time.
    fn fail(&mut self, c: Cell, what: What, now: f64) -> bool {
        let f = self.failed.entry((c, what)).or_default();
        *f = (f.0 + 1, now + crate::world_store::retry_wait(f.0 + 1));
        f.0 == 1
    }

    fn waits(&self, c: Cell, what: What, now: f64) -> bool {
        self.failed.get(&(c, what)).is_some_and(|f| f.1 > now)
    }

    fn clear(&mut self, commands: &mut Commands) {
        std::mem::take(&mut self.turn).end();
        for p in std::mem::take(&mut self.pieces).into_values() {
            commands.entity(p.entity).despawn();
        }
        if let Some((e, _)) = self.mesh.take() {
            commands.entity(e).despawn();
        }
        (self.home, self.set, self.refused, self.mesh_asked) = (None, None, false, false);
        self.asked.clear();
        self.lines.clear();
        self.lines_asked.clear();
        self.failed.clear();
    }

    /// `work` beside the game, and what comes of it as `done`: a failure too when it broke off, so that nobody waits for it.
    fn job<T>(&self, work: impl FnOnce() -> Result<T, String> + Send + 'static, done: impl FnOnce(Result<T, String>) -> Done + Send + 'static) {
        crate::aside::spawn(self.task(work, done));
    }

    /// The job itself: nothing, when its map is gone before it begins.
    fn task<T>(&self, work: impl FnOnce() -> Result<T, String> + Send + 'static, done: impl FnOnce(Result<T, String>) -> Done + Send + 'static) -> impl FnOnce() + Send + 'static {
        let (give, turn) = (self.give.clone(), self.turn.clone());
        move || {
            if turn.lasts().is_err() {
                return;
            }
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
            let _ = give.send((turn, done(made.unwrap_or_else(|_| Err("the drawing broke off".into())))));
        }
    }
}

/// How many pictures are drawn side by side: half the machine's threads, the game keeps the rest.
fn workers() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| if cfg!(target_arch = "wasm32") { 1 } else { std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 8) })
}

/// The side of a cell's picture where a pixel of the screen covers `metres`: a level-9 cell's heights hold some 50 m, a
/// brick's 16, its land cover more.
fn side_for(level: u8, metres: f64) -> usize {
    let (wide, sides): (f64, &[usize]) = if level == 9 { (18_000.0, &[256, 512]) } else { (4_600.0, &[256, 512, 1024]) };
    sides.iter().copied().find(|s| wide / *s as f64 <= metres).unwrap_or(sides[sides.len() - 1])
}

/// Whether some of a cell is in the view, or within a tenth of its size beside it.
fn in_view(v: View, c: Cell, w: f64, h: f64) -> bool {
    let k: Vec<_> = c.corners_xyz().iter().filter_map(|p| v.project(*p, w, h)).collect();
    let (lo, hi) = k.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |a, p| ([a.0[0].min(p.0), a.0[1].min(p.1)], [a.1[0].max(p.0), a.1[1].max(p.1)]));
    k.len() == 4 && lo[0] < 1.1 * w && hi[0] > -0.1 * w && lo[1] < 1.1 * h && hi[1] > -0.1 * h
}

/// The globe's view: its size [points], and its picture's height [pixels].
pub(super) fn view_size(hud: HudCams, image: Res<GlobeImage>, images: Res<Assets<Image>>) -> Option<(Vec2, f64)> {
    let size = view_points(&hud)?;
    Some((size, images.get(&image.0).map_or(size.y as f64, |i| i.height() as f64)))
}

/// Takes in what was drawn, asks for what the view lacks, and lets go of what it left.
#[allow(clippy::too_many_arguments)]
pub(super) fn stream(
    size: In<Option<(Vec2, f64)>>,
    mut commands: Commands,
    mut globe: ResMut<Globe>,
    source: Res<Source>,
    mut map: ResMut<Drawn>,
    jump: Res<crate::globe_jump::Jump>,
    time: Res<Time<Real>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let map = &mut *map;
    let home = source.reader.as_ref().and_then(|r| r.home()).filter(|_| globe.open && globe.loaded);
    if home != map.home {
        map.clear(&mut commands);
        map.home = home.clone();
        globe.drawn = None;
        if let Some(home) = home {
            let turn = map.turn.clone();
            map.job(move || Set::open(&home, turn), Done::Open);
        }
    }
    COMING.store(globe.open && !globe.loaded, Ordering::Relaxed);
    if map.home.is_none() {
        // (what still comes of the map before, pictures of some megabytes, would wait here until the globe is opened again)
        while map.take.lock().unwrap().try_recv().is_ok() {}
    }
    let (true, Some((size, pixels))) = (map.home.is_some(), *size) else { return };
    let now = time.elapsed_secs_f64();
    let laid = || (Transform::default(), RenderLayers::layer(LAYER), bevy::light::NotShadowCaster, bevy::light::NotShadowReceiver);

    // What has come.
    let mut taken = 0;
    while taken < A_FRAME {
        let Ok((turn, done)) = map.take.lock().unwrap().try_recv() else { break };
        if turn.lasts().is_err() {
            continue;
        }
        match done {
            Done::Open(Ok(s)) => map.set = Some(Arc::new(s)),
            Done::Open(Err(e)) => {
                warn!("globe: no map: {e}");
                map.refused = true;
            }
            Done::Picture { cell, side, dark, made } => {
                map.asked.remove(&cell);
                let (im, mesh) = match made {
                    Ok(m) => m,
                    Err(e) => {
                        // (said once, asked again and again)
                        if map.fail(cell, What::Picture, now) {
                            warn!("globe: no picture of {}: {e}", cell.token());
                        }
                        continue;
                    }
                };
                map.failed.remove(&(cell, What::Picture));
                taken += bytes(side);
                let (im, mesh) = (images.add(im), meshes.add(mesh));
                if let Some(p) = map.pieces.get_mut(&cell) {
                    // (the look was changed again meanwhile: it is asked for in the one shown)
                    if dark != globe.dark {
                        continue;
                    }
                    if let Some(mut m) = materials.get_mut(&p.look) {
                        m.base_color_texture = Some(im);
                    }
                    commands.entity(p.entity).insert(Mesh3d(mesh));
                    (p.side, p.dark) = (side, dark);
                    continue;
                }
                // (These meshes' middles differ in depth by some kilometres, and the drawing goes by middle and order
                // together: orders far apart. The earth-wide layers' middle is the earth's, 6,371 km deeper: under these.)
                let mut look = layer(Color::WHITE.with_alpha(0.0), if cell.level == 9 { -300.0 } else { -260.0 });
                look.base_color_texture = Some(im);
                let look = materials.add(look);
                let entity = commands.spawn((Mesh3d(mesh), MeshMaterial3d(look.clone()), laid())).id();
                map.pieces.insert(cell, Piece { entity, look, side, dark, born: now, seen: now, alpha: 0.0 });
                globe.drawn = None;
            }
            Done::Lines(c, made) => {
                map.lines_asked.remove(&c);
                match made {
                    Ok(l) => {
                        map.failed.remove(&(c, What::Lines));
                        map.lines.insert(c, Arc::new(l));
                    }
                    Err(e) => {
                        if map.fail(c, What::Lines, now) {
                            warn!("globe: no roads of {}: {e}", c.token());
                        }
                    }
                }
            }
            Done::Mesh(made, mesh) => {
                map.mesh_asked = false;
                if let Some((e, _)) = map.mesh.take() {
                    commands.entity(e).despawn();
                }
                let look = map.ways.get_or_insert_with(|| materials.add(layer(Color::WHITE, -150.0))).clone();
                let e = match mesh {
                    Some(m) => commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(look), laid(), bevy::camera::visibility::NoFrustumCulling)).id(),
                    None => commands.spawn_empty().id(),
                };
                map.mesh = Some((e, made));
            }
        }
    }
    let Some(set) = map.set.clone() else {
        COMING.store(!map.refused, Ordering::Relaxed);
        return;
    };

    // What the view needs, the middle first.
    let (v, dark) = (globe.view, globe.dark);
    let (w, h) = (size.x as f64, size.y as f64);
    let up = v.height;
    let km = v.km_per_point(h);
    let metres = 1000.0 * v.km_per_point(pixels);
    let all = seen_from(up);
    let Needs { nines, bricks, streets } = set.needs(v, w, h);
    // (Nothing is read on the way down to a place: the threads are the ground's there, and the globe soon goes.)
    let ask = globe.shot.is_none() && !jump.pending();
    let mut free = if ask { workers().saturating_sub(map.asked.len() + map.lines_asked.len()) } else { 0 };
    let mut coming = !map.asked.is_empty() || !map.lines_asked.is_empty();
    for c in nines.iter().chain(&bricks) {
        let side = side_for(c.level, metres);
        let there = map.pieces.get_mut(c).map(|p| {
            p.seen = now;
            p.side >= side && p.dark == dark
        });
        if there == Some(true) || map.asked.contains(c) || map.waits(*c, What::Picture, now) {
            continue;
        }
        coming = true;
        if free > 0 {
            free -= 1;
            map.asked.insert(*c);
            let (set, c) = (set.clone(), *c);
            map.job(move || set.draw(c, side, dark), move |made| Done::Picture { cell: c, side, dark, made });
        }
    }
    let lines = nines.iter().chain(&streets);
    for c in lines.clone() {
        if map.lines.contains_key(c) || map.lines_asked.contains(c) || map.waits(*c, What::Lines, now) {
            continue;
        }
        coming = true;
        if free > 0 {
            free -= 1;
            map.lines_asked.insert(*c);
            let (set, c) = (set.clone(), *c);
            map.job(move || set.lines(c), move |made| Done::Lines(c, made));
        }
    }

    let of: BTreeSet<Cell> = lines.filter(|c| map.lines.contains_key(c)).copied().collect();
    let fits = map.mesh.as_ref().is_some_and(|(_, m)| (up / m.up).ln().abs() < if ask { 0.1 } else { 0.3 } && m.dark == dark && if ask { m.of == of } else { of.is_subset(&m.of) });
    // (On the way down too, in larger steps, whatever leaves the view: so that the roads keep their width.)
    if !fits && all > 0.0 {
        coming = true;
        if !map.mesh_asked {
            map.mesh_asked = true;
            let with: Vec<_> = of.iter().map(|c| (*c, map.lines[c].clone())).collect();
            let made = Made { up, dark, of };
            map.job(move || Ok(lines_mesh(&with, up, km, dark)), move |mesh| Done::Mesh(made, mesh.unwrap_or_default()));
        }
    }

    // How much of each is seen, and what is let go.
    let mut changing = false;
    for (c, p) in &mut map.pieces {
        let grown = soft(0.0, 0.3, (now - p.born) as f32);
        changing |= grown < 1.0;
        let a = all * grown * if c.level == 9 { 1.0 } else { between(BRICKS_FROM, up) };
        if (a - p.alpha).abs() > 0.004 || (a != p.alpha && (a == 0.0 || a == 1.0)) {
            p.alpha = a;
            if c.level == 9 {
                // (the squares go by it)
                globe.drawn = None;
            }
            if let Some(mut m) = materials.get_mut(&p.look) {
                m.base_color = Color::WHITE.with_alpha(a);
            }
            commands.entity(p.entity).insert(if a > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
        }
    }
    if let Some(h) = &map.ways {
        let want = Color::WHITE.with_alpha(all);
        if materials.get(h).is_some_and(|m| m.base_color != want) {
            if let Some(mut m) = materials.get_mut(h) {
                m.base_color = want;
            }
        }
    }
    if map.lines.len() > LINES_KEPT {
        map.lines.retain(|c, _| nines.contains(c) || streets.contains(c));
    }
    let mut held: usize = map.pieces.values().map(|p| bytes(p.side)).sum();
    if held > KEPT {
        let mut old: Vec<(f64, Cell)> = map.pieces.iter().filter(|p| p.1.seen < now).map(|(c, p)| (p.seen, *c)).collect();
        old.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, c) in old {
            if held <= KEPT {
                break;
            }
            if let Some(p) = map.pieces.remove(&c) {
                held -= bytes(p.side);
                commands.entity(p.entity).despawn();
                globe.drawn = None;
            }
        }
    }
    COMING.store(ask && (coming || changing), Ordering::Relaxed);
}

/// The outline of what can be driven to: the sides of the tiles with no tile beside them, two points wide, in the light
/// colours of "on this disk" and "in the cloud"; each piece with its colour (linear).
pub(super) fn outline(tiles: &GlobeTiles, v: View, h: f64, cap: f64, dark: bool) -> Vec<([[f64; 3]; 4], [f32; 4])> {
    let much = seen_from(v.height);
    if much <= 0.0 {
        return Vec::new();
    }
    let half = v.km_per_point(h) / R;
    let mut out = Vec::new();
    for c in tiles.cloud.iter().filter(|c| near_cap(**c, v.middle(), cap)) {
        let n = c.neighbours();
        let sides = [(1, 0, 1), (4, 1, 2), (6, 2, 3), (3, 3, 0)].into_iter().filter(|s| !n[s.0].is_some_and(|n| tiles.cloud.contains(&n)));
        let mut k = None;
        for (_, a, b) in sides {
            let k = k.get_or_insert_with(|| c.corners_xyz().map(unit));
            let rgb = match (tiles.disk.contains(c), dark) {
                (true, false) => [0.0, 0.50, 0.28],
                (true, true) => [0.35, 0.85, 0.60],
                (false, false) => [0.88, 0.40, 0.0],
                (false, true) => [1.0, 0.65, 0.25],
            };
            let side = unit(cross(k[a], k[b])).map(|x| x * half);
            let off = |p: [f64; 3], s: f64| [0, 1, 2].map(|i| p[i] + s * side[i]);
            out.push(([off(k[a], 1.0), off(k[a], -1.0), off(k[b], -1.0), off(k[b], 1.0)], linear([rgb[0], rgb[1], rgb[2], 0.85 * much])));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_folders::{town_at, write_areas};

    const AT: [f64; 2] = [37.98, 14.23];

    fn over(height: f64) -> View {
        View { lat: AT[0], lon: AT[1], height }
    }

    /// A made-up town's bricks, 100 m up, in a folder of the test's own.
    fn town(name: &str) -> (PathBuf, Set) {
        let root = crate::world_bricks::tests::scratch(name);
        write_areas([town_at(AT, "South Town", 10_000)], &root);
        let set = Set::open(&root, Turn::default()).unwrap();
        (root, set)
    }

    /// The mean colour of a picture's largest copy.
    fn mean(im: &Image) -> [f32; 3] {
        let n = 4 * (im.width() * im.height()) as usize;
        let p = &im.data.as_ref().unwrap()[..n];
        [0, 1, 2].map(|i| p.chunks(4).map(|c| c[i] as f32).sum::<f32>() / (n / 4) as f32)
    }

    #[test]
    fn the_map_comes_in_on_the_way_down() {
        assert_eq!((seen_from(1000.0), seen_from(FROM[0]), seen_from(FROM[1]), seen_from(2.0)), (0.0, 0.0, 1.0, 1.0));
        let half = seen_from((FROM[0] * FROM[1]).sqrt());
        assert!((half - 0.5).abs() < 1e-3, "{half}");
    }

    /// A picture is as large as the screen can show, and no larger than its heights are worth.
    #[test]
    fn a_picture_is_as_large_as_it_is_seen() {
        assert_eq!([200.0, 49.0, 19.0, 2.0].map(|m| side_for(9, m)), [256, 512, 512, 512]);
        assert_eq!([49.0, 10.0, 5.0, 2.0].map(|m| side_for(11, m)), [256, 512, 1024, 1024]);
    }

    /// From far up nothing is read; lower the cell, then its brick, then its streets, the nearest first; and nothing of it
    /// from over another place.
    #[test]
    fn only_what_is_in_view_is_needed() {
        let (root, set) = town("map-needs");
        let c = Cell::of_latlon(AT[0], AT[1], 11);
        let of = |v: View| {
            let n = set.needs(v, 1600.0, 900.0);
            (n.nines.contains(&c.parent(9)), n.bricks.contains(&c), n.streets.first() == Some(&c))
        };
        assert_eq!(of(over(500.0)), (false, false, false));
        assert_eq!(of(over(200.0)), (true, false, false));
        assert_eq!(of(over(60.0)), (true, true, false));
        assert_eq!(of(over(10.0)), (true, true, true));
        assert_eq!(of(View { lat: 45.9, lon: 10.9, height: 10.0 }), (false, false, false));
        std::fs::remove_dir_all(root).ok();
    }

    /// A cell and a brick are drawn in both looks, the dark one darker, each with its smaller copies; the town's road is a
    /// line where the town is.
    #[test]
    fn a_town_is_drawn_light_and_dark() {
        let (root, set) = town("map-drawn");
        let c = Cell::of_latlon(AT[0], AT[1], 11);
        for (c, side) in [(c.parent(9), 256), (c, 256)] {
            let [pale, dark] = [false, true].map(|d| set.draw(c, side, d).unwrap().0);
            assert_eq!((pale.width(), pale.height(), pale.texture_descriptor.mip_level_count), (256, 256, 9));
            let bytes = (0..9).map(|l| 4 * (256usize >> l).pow(2)).sum::<usize>();
            assert_eq!(pale.data.as_ref().unwrap().len(), bytes);
            let (p, d) = (mean(&pale), mean(&dark));
            assert!((0..3).all(|i| p[i] > d[i] + 30.0), "{}: {p:?} {d:?}", c.token());
        }
        let l = set.lines(c).unwrap();
        let town = s2cell::xyz_of_latlon(AT[0], AT[1]);
        let nearest = l.ways.iter().flat_map(|w| &w.pts).map(|p| g::angle(*p, town) * R).fold(f64::MAX, f64::min);
        assert!(nearest < 0.02, "{nearest} km");
        assert!(lines_mesh(&[(c, Arc::new(l))], 5.0, 0.004, true).is_some());
        assert!(lines_mesh(&[], 5.0, 0.004, true).is_none());
        std::fs::remove_dir_all(root).ok();
    }

    /// Ground that is listed and cannot be read is no sea: the picture fails, to be asked for again.
    #[test]
    fn ground_that_cannot_be_read_is_not_drawn_as_sea() {
        let (root, set) = town("map-unread");
        let far = std::fs::read_dir(root.join("open/11")).unwrap().flatten().find(|f| f.file_name().to_string_lossy().contains(".far.")).unwrap();
        std::fs::remove_file(far.path()).unwrap();
        let e = set.draw(Cell::of_latlon(AT[0], AT[1], 11), 256, false).err().unwrap();
        assert!(e.contains(".far."), "{e}");
        std::fs::remove_dir_all(root).ok();
    }

    /// The outline goes round the tiles together, not round each: two side by side have six sides, in the disk's colour
    /// where they are on it; from far up there is none.
    #[test]
    fn the_outline_goes_round_the_tiles() {
        let a = Cell::of_latlon(AT[0], AT[1], TILE);
        let b = a.neighbours()[4].unwrap();
        let tiles = GlobeTiles { cloud: [a, b].into(), disk: [a].into(), fetches: true };
        let of = |height| outline(&tiles, over(height), 900.0, 0.01, false);
        assert_eq!(of(10.0).len(), 6);
        // (each side has a tile on one hand and none on the other)
        for (k, _) in of(10.0) {
            let across: Vec<f64> = (0..3).map(|i| (k[0][i] + k[3][i] - k[1][i] - k[2][i]) / 2.0).collect();
            let mid = [0, 1, 2].map(|i| k.iter().map(|p| p[i]).sum::<f64>() / 4.0);
            let there = [30.0, -30.0].map(|s| tiles.cloud.contains(&Cell::of_xyz([0, 1, 2].map(|i| mid[i] + s * across[i]), TILE)));
            assert_ne!(there[0], there[1]);
        }
        let colours: BTreeSet<_> = of(10.0).iter().map(|k| k.1.map(f32::to_bits)).collect();
        assert_eq!(colours.len(), 2);
        assert!(of(1000.0).is_empty());
    }

    /// A main road seen from far gives way, piece by piece, to the roads of the finer cells that are read, and stays where
    /// there are none.
    #[test]
    fn main_roads_stay_where_no_street_is_read() {
        let (here, there) = (Cell::of_latlon(AT[0], AT[1], 11), Cell::of_latlon(AT[0], AT[1] + 0.2, 11));
        let road = |of, lon: f64| Way { rank: 2, under: false, of, pts: [0.0, 0.01].map(|d| s2cell::xyz_of_latlon(AT[0], lon + d)).to_vec() };
        let far = Arc::new(Lines { ways: vec![road(Some(here), AT[1]), road(Some(there), AT[1] + 0.2)], houses: Vec::new() });
        let own = Arc::new(Lines { ways: vec![road(None, AT[1])], houses: Vec::new() });
        let corners = |all: &[(Cell, Arc<Lines>)]| lines_mesh(all, 10.0, 0.01, false).unwrap().count_vertices();
        let two = corners(&[(here.parent(9), far.clone())]);
        // (the far road here gives way to its own; an empty cell takes nothing away)
        assert_eq!(corners(&[(here.parent(9), far.clone()), (here, own)]), two);
        assert_eq!(corners(&[(here.parent(9), far), (here, Arc::default())]), two);
    }

    /// A straight road over several cells is cut near their sides, each piece in its own, and no piece is lost.
    #[test]
    fn a_far_road_is_cut_by_the_cells_it_crosses() {
        let l = [0.0, 0.2].map(|d| s2cell::xyz_of_latlon(AT[0], AT[1] + d));
        let ways = by_cell(&l);
        assert!(ways.len() >= 4, "{}", ways.len());
        assert!(ways.windows(2).all(|w| w[0].of != w[1].of && w[0].pts.last() == w[1].pts.first()));
        assert!(ways[0].pts[0] == l[0] && g::angle(*ways.last().unwrap().pts.last().unwrap(), l[1]) < 1e-9);
        for w in &ways {
            let middle = w.pts[w.pts.len() / 2];
            assert!(w.pts.len() < 4 || w.of == Some(Cell::of_xyz(middle, 11)));
        }
    }

    /// What cannot be read is asked for less and less often, and by the kind: a cell's roads do not wait for its picture.
    #[test]
    fn what_cannot_be_read_is_asked_for_less_and_less() {
        let c = Cell::of_latlon(AT[0], AT[1], 11);
        let mut d = Drawn::default();
        let mut now = 100.0;
        for (n, wait) in [2.0, 5.0, 10.0, 30.0, 30.0].into_iter().enumerate() {
            assert_eq!(d.fail(c, What::Picture, now), n == 0);
            assert!(d.waits(c, What::Picture, now + wait - 0.1) && !d.waits(c, What::Picture, now + wait));
            assert!(!d.waits(c, What::Lines, now));
            now += wait;
        }
    }

    /// The globe open 10 km over the made-up town of a folder.
    fn globe_over(root: &std::path::Path) -> World {
        let mut w = World::new();
        w.insert_resource(Globe::new(Some(over(10.0)), false, Side::Local));
        w.insert_resource(Source { reader: Some(Arc::new(crate::globe_world::Folder(root.into()))), ..default() });
        w.init_resource::<Drawn>();
        w.init_resource::<crate::globe_jump::Jump>();
        w.init_resource::<Time<Real>>();
        w.init_resource::<Assets<Mesh>>();
        w.init_resource::<Assets<Image>>();
        w.init_resource::<Assets<StandardMaterial>>();
        w.resource_mut::<Globe>().loaded = true;
        w
    }

    const SIZE: Vec2 = Vec2::new(1600.0, 900.0);

    /// A frame, 5 ms after the one before by the game's clock, however long it took.
    fn frame(w: &mut World, size: Option<Vec2>) {
        use bevy::ecs::system::RunSystemOnce;
        let ms = std::time::Duration::from_millis(5);
        w.resource_mut::<Time<Real>>().update_with_duration(ms);
        w.run_system_once_with(stream, size.map(|s| (s, s.y as f64))).unwrap();
        std::thread::sleep(ms);
    }

    fn step(w: &mut World) {
        frame(w, Some(SIZE));
    }

    fn until(w: &mut World, what: &str, ok: &dyn Fn(&Drawn) -> bool) {
        for _ in 0..4000 {
            step(w);
            if ok(w.resource::<Drawn>()) {
                return;
            }
        }
        panic!("{what}: waited for in vain");
    }

    /// Over the town with its folder open and nothing on its way: on the way down to a place nothing is asked for.
    fn at_rest(root: &std::path::Path) -> World {
        let mut w = globe_over(root);
        w.resource_mut::<Globe>().shot = Some(Shot::Dive { still: 0.0 });
        until(&mut w, "the folder", &|d| d.set.is_some() && d.mesh.is_some());
        w
    }

    /// The globe over the made-up town: its pictures come, change their look, and are gone when it is closed; on the way
    /// down to a place nothing is asked for.
    #[test]
    fn the_map_comes_changes_and_goes() {
        let (root, _) = town("map-stream");
        let mut w = at_rest(&root);
        let drawn = |w: &mut World| w.query::<&Mesh3d>().iter(w).count();
        let brick = Cell::of_latlon(AT[0], AT[1], 11);
        (0..5).for_each(|_| step(&mut w));
        assert!(w.resource::<Drawn>().asked.is_empty() && drawn(&mut w) == 0);
        w.resource_mut::<Globe>().shot = None;
        until(&mut w, "the pictures", &|d| d.mesh.is_some() && [brick, brick.parent(9)].iter().all(|c| d.pieces.contains_key(c)));
        let n = drawn(&mut w);
        w.resource_mut::<Globe>().dark = true;
        until(&mut w, "the dark look", &|d| d.pieces.values().all(|p| p.dark) && d.mesh.as_ref().is_some_and(|m| m.1.dark));
        assert_eq!(drawn(&mut w), n, "each in the place of the one before");
        // Closed while more is on its way: all is gone, and what still comes is dropped.
        w.resource_mut::<Globe>().dark = false;
        step(&mut w);
        w.resource_mut::<Globe>().open = false;
        for _ in 0..100 {
            step(&mut w);
        }
        assert_eq!(drawn(&mut w), 0);
        assert!(w.resource::<Drawn>().pieces.is_empty() && w.resource::<Drawn>().set.is_none());
        std::fs::remove_dir_all(root).ok();
    }

    /// A job whose map is gone before it begins does nothing and sends nothing; one whose map is there does both.
    #[test]
    fn a_job_of_a_map_that_is_gone_is_not_begun() {
        let mut w = World::new();
        for gone in [false, true] {
            let mut d = Drawn::default();
            let begun = Arc::new(AtomicBool::new(false));
            let mark = begun.clone();
            let c = Cell::of_latlon(AT[0], AT[1], 11);
            let task = d.task(move || Ok(mark.store(true, Ordering::Relaxed)), move |_| Done::Lines(c, Ok(Lines::default())));
            if gone {
                d.clear(&mut w.commands());
            }
            task();
            assert_eq!(begun.load(Ordering::Relaxed), !gone);
            assert_eq!(d.take.lock().unwrap().try_recv().is_ok(), !gone);
        }
    }

    /// A job under way when the globe is closed reads no further cell: of the heights, of the maps.
    #[test]
    fn nothing_more_is_read_once_the_globe_is_closed() {
        let (root, _) = town("map-closed");
        let mut w = at_rest(&root);
        let set = w.resource::<Drawn>().set.clone().unwrap();
        let brick = Cell::of_latlon(AT[0], AT[1], 11);
        w.resource_mut::<Globe>().open = false;
        step(&mut w);
        assert!(set.heights(brick).is_err(), "heights");
        assert!(set.maps(brick).is_err(), "maps");
        assert!(set.lines(brick).is_err(), "lines");
        assert!(set.draw(brick, 256, false).is_err(), "a picture");
        assert!(set.fars.lock().unwrap().is_empty() && set.maps.lock().unwrap().is_empty());
        std::fs::remove_dir_all(root).ok();
    }

    /// What a job sends after the globe is closed is let go of at once; what it sends to an open one that has no view for a
    /// frame waits for the next.
    #[test]
    fn what_comes_to_a_closed_globe_is_not_kept() {
        let (root, _) = town("map-late");
        let mut w = at_rest(&root);
        let c = Cell::of_latlon(AT[0], AT[1], 11);
        let (give, turn) = (w.resource::<Drawn>().give.clone(), w.resource::<Drawn>().turn.clone());
        let send = || give.send((turn.clone(), Done::Lines(c, Ok(Lines::default())))).unwrap();
        send();
        frame(&mut w, None);
        assert!(!w.resource::<Drawn>().lines.contains_key(&c));
        step(&mut w);
        assert!(w.resource::<Drawn>().lines.contains_key(&c), "lost while there was no view");
        w.resource_mut::<Globe>().open = false;
        step(&mut w);
        send();
        step(&mut w);
        assert!(w.resource::<Drawn>().take.lock().unwrap().try_recv().is_err(), "kept while the globe is closed");
        std::fs::remove_dir_all(root).ok();
    }

    /// A square goes as its cell's picture comes in, so that no bare land shows between the two, and the squares are drawn
    /// anew for as long as that takes, no longer.
    #[test]
    fn a_square_goes_as_its_picture_comes_in() {
        let (root, _) = town("map-fade");
        let mut w = globe_over(&root);
        let brick = Cell::of_latlon(AT[0], AT[1], 11);
        let (tile, nine) = (brick.child(0, 0, 2), brick.parent(9));
        let square = |w: &World| w.resource::<Drawn>().square(tile);
        // (as if the squares had been drawn for this view; whether they are to be drawn again)
        let anew = |w: &mut World| {
            let v = w.resource::<Globe>().view;
            w.resource_mut::<Globe>().drawn = Some((v, [1600, 900]));
            step(w);
            w.resource::<Globe>().drawn.is_none()
        };
        until(&mut w, "the cell's picture", &|d| d.pieces.contains_key(&nine));
        let mut last = square(&w);
        assert_eq!(last, 1.0, "the picture is not seen yet");
        let mut between = 0;
        for _ in 0..70 {
            let again = anew(&mut w);
            let (now, seen) = (square(&w), w.resource::<Drawn>().pieces[&nine].alpha);
            assert!((now + seen - 1.0).abs() < 1e-6, "{now} of the square with {seen} of the picture");
            assert!(again || now == last, "the squares stay as they were drawn");
            between += (now > 0.0 && now < 1.0) as usize;
            last = now;
        }
        assert_eq!(last, 0.0);
        assert!(between > 40, "{between} frames of 5 ms in 0.3 s");
        until(&mut w, "all of it", &|d| d.asked.is_empty() && d.pieces.contains_key(&brick));
        assert!(!anew(&mut w), "drawn anew with nothing changed");
        w.resource_mut::<Globe>().view = over(1000.0);
        step(&mut w);
        assert_eq!(square(&w), 1.0, "from far up the squares alone");
        std::fs::remove_dir_all(root).ok();
    }
}

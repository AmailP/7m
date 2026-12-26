//! The world scene's bricks, format v11 (docs/superpowers/specs/2026-12-20-scene-bricks-v11.md):
//! written from a baked world area (`7m --bake-world FILE`), read by the
//! game, which builds the pictures from them with the chunk builder the real-road scenes use.
//!
//! - **Bricks (level 11, `BRICK_LEVEL`)**: per cell, in the map's set (`osm/11`, kind
//!   `brick`) the cell's cut of the scene (`world::cut_in`, `BRICK_MARGIN` beyond it)
//!   without its ground's heights and without the coarse grids, with the carving of
//!   its 2 m ground (zero runs, `bricks::carve_runs`), its parked vehicles and the look of its
//!   pictures (`scenery_view::Look`); in the heights' set (`open/11`, kind `heights`) its 2 m
//!   ground as measured. The cut's frame is the bake's: the level-5 cell's, its origin at
//!   the cell's centre (`geo::Tangent::cells`); a folder holds one frame (`bake_road`
//!   refuses another).
//! - **Coarse cells (level 11)**: the 16 m far field's carving, its land cover and the
//!   water cells (`osm/11`, kind `coarse`), the far field as measured (`open/11`, kind
//!   `coarseheights`), each round its cell by `COARSE_MARGIN`: apart from the bricks, so
//!   the middle view, which reaches 6 km, never reads the 2 m ground.
//! - **Coarse cells (level 9)**: the panorama's carving and the cell's header (frame,
//!   credits, sea level, the places in the cell and the starts among them, the outline of
//!   the routes there, `head_of`)
//!   (`osm/9`), the panorama as measured (`open/9`), round the cell by `PANO_MARGIN`.
//!
//! Nothing in a folder names a larger whole than a brick: each building, tree and road
//! keeps its own number (`world::building_key`, `world::tree_key`, `world::road_keys`), a
//! brick places its own parked vehicles, and a bake writes the coarse cells over what is
//! published (`coarse_over`).
//! - **Lists and index** (`m7_scene::bricks::List`): written after the objects, the index
//!   last.
//!
//! The game cuts its level-13 felt tiles out of a brick read whole (`Bricks::full`,
//! `Bricks::tile_scene`: inside the brick the cut of the whole scene), builds their
//! level-15 pictures from them with the split chunk builder (`Bricks::chunks`), and
//! its middle and far views from the coarse cells (`Bricks::distant`). `World` (in
//! `world_store`) and `world_view` ask through `of`.

use crate::road_view::{self, CHUNK};
use crate::scene::RoadScene;
use crate::world_bake::{self, CHUNK_LEVEL, FAR_CELL, FAR_LEVEL, MID_CELL, MID_LEVEL, MID_REACH};
use m7_scene::bricks::{self, Crop, IntLattice, Kind as BKind, List, Object, Row};
use m7_scene::lattice::{Dense, Lattice};
use m7_scene::meshfile::{Kind, MeshObject};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use m7_scene::topview::{TopList, TopPicture};
use m7_scene::world::{self, TILE_LEVEL};
use m7_scene::{Scene, SceneTerrain};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[path = "world_bricks_border.rs"]
mod border;

/// How far beyond its cell a level-11 coarse object holds the far field, its cover and the
/// water [m]: at least the water's margin round a brick (`world::WATER_MARGIN`, 480 m) is
/// covered by the coarse cells meeting it; 256 m more than the mid view's slope reach
/// (estimate, starting figure: design note "Expected sizes").
pub const COARSE_MARGIN: f64 = 256.0;
/// How far beyond its cell a level-9 object holds the panorama [m] (four panorama cells and
/// more: the far view samples it a node beyond its cell; starting figure).
pub const PANO_MARGIN: f64 = 1024.0;

/// The bricks' S2 level (about 4.5 km): 16 of the game's felt tiles (`world::TILE_LEVEL`)
/// each.
pub const BRICK_LEVEL: u8 = bricks::LEVEL;
/// How far beyond its cell a brick's content reaches [m]; whatever meets that band is kept
/// whole (`world::cut_in`). The felt tiles the game cuts from a brick reach
/// `world::MARGIN` beyond their cell inside the brick, this much beyond the brick's edge.
pub const BRICK_MARGIN: f64 = 32.0;
/// How far beyond its cell a brick holds its 2 m ground and 4 m cover [m]: the chunk
/// builder draws a 250 m square's ground whole and gives each cell its part, so a cell on the
/// brick's edge is drawn as in the whole scene only where the square's ground beyond the edge is
/// there. Measured on the coast road (design note): the pictures on the bricks' edges equal
/// `v10`'s in 287 of 472 at 8 m, 381 at 32 m, 438 at 128 m, for 1.7 MB more heights.
pub const BRICK_GROUND_MARGIN: f64 = 128.0;

/// The name `World` knows a folder of bricks by (the files name no larger whole than a
/// brick).
pub const AREA: &str = "world";

/// The sections of the objects.
const SCEN: &[u8; 4] = b"SCEN";
const CARV: &[u8; 4] = b"CARV";
const COVR: &[u8; 4] = b"COVR";
const HGTS: &[u8; 4] = b"HGTS";
const FCRV: &[u8; 4] = b"FCRV";
const FHGT: &[u8; 4] = b"FHGT";
const CFAR: &[u8; 4] = b"CFAR";
const WATR: &[u8; 4] = b"WATR";
const PCRV: &[u8; 4] = b"PCRV";
const PHGT: &[u8; 4] = b"PHGT";
const HEAD: &[u8; 4] = b"HEAD";
const PARK: &[u8; 4] = b"PARK";
const LOOK: &[u8; 4] = b"LOOK";

fn empty_lattice() -> Lattice {
    Lattice::new(0.0, 0.0, 1.0, 2, 2, 2)
}

/// A lattice of `l`'s geometry with no tiles.
fn geometry_of(l: &Lattice) -> Lattice {
    Lattice::new(l.x0, l.z0, l.cell, l.nx, l.nz, l.tile)
}

/// The box of two lattices whose nodes meet (`world::GRID_ANCHOR`), with no tiles: where
/// the bakes over a level-9 cell had fine ground, on which the near ground is drawn
/// (`road_view::near_extent`). One without nodes gives the other's.
fn span(a: &Lattice, b: &Lattice) -> Result<Lattice, String> {
    if a.nx < 2 || a.nz < 2 || a.tile_count() == 0 && a.nx == 2 && a.nz == 2 {
        return Ok(geometry_of(b));
    }
    if b.nx < 2 || b.nz < 2 || b.tile_count() == 0 && b.nx == 2 && b.nz == 2 {
        return Ok(geometry_of(a));
    }
    let whole = |v: f64| (v / a.cell).fract() == 0.0;
    if a.cell.to_bits() != b.cell.to_bits() || !whole(b.x0 - a.x0) || !whole(b.z0 - a.z0) {
        return Err("two bakes' ground whose nodes do not meet".into());
    }
    let (x0, z0) = (a.x0.min(b.x0), a.z0.min(b.z0));
    let (x1, z1) = (a.x_max().max(b.x_max()), a.z_max().max(b.z_max()));
    Ok(Lattice::new(x0, z0, a.cell, ((x1 - x0) / a.cell).round() as usize + 1, ((z1 - z0) / a.cell).round() as usize + 1, a.tile))
}

/// A brick's identity for the game's lists of children (its two objects' checksums; never
/// 0, which means none).
fn identity(a: u64, b: u64) -> u64 {
    (a ^ b.rotate_left(17)).max(1)
}

fn write(root: &Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let path = root.join(rel);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    // (an object of the same name holds the same bytes: written once)
    if rel.ends_with(".m7z") && path.is_file() {
        return Ok(());
    }
    let part = path.with_extension("part");
    std::fs::write(&part, bytes).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, &path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The bricks of a world area: the level-11 cells holding its tiles and every level-13
/// cell its square chunks reach.
pub fn brick_cells(road: &RoadScene, f: &S2Frame) -> Vec<Cell> {
    let mut v = world::tile_cells(&road.scene);
    v.extend(f.cells_in(crate::stream::grid_box(road), TILE_LEVEL, 200.0));
    let mut v: Vec<Cell> = v.into_iter().map(|c| c.parent(BRICK_LEVEL)).collect();
    v.sort();
    v.dedup();
    v
}

/// Sizes of what a bake wrote, by kind and set.
#[derive(Default)]
struct Sizes {
    count: BTreeMap<(String, u8), (usize, usize)>,
}

impl Sizes {
    fn add(&mut self, o: &Object, bytes: usize) {
        let e = self.count.entry((format!("{}/{}", o.kind.set(), o.kind.name()), o.cell.level)).or_default();
        e.0 += 1;
        e.1 += bytes;
    }
    fn lines(&self) -> String {
        let mut s = String::new();
        let mut total = 0;
        for ((k, l), (n, b)) in &self.count {
            s += &format!("  level {l:2} {k:14} {n:5} objects {:8.2} MB\n", *b as f64 / 1e6);
            total += b;
        }
        s + &format!("  in all {:.2} MB", total as f64 / 1e6)
    }
}

/// `--bake-world FILE`: the area baked in `file` (with its ground as
/// measured beside it, `FILE.heights`, written by `m7-bake --scene NAME`) as bricks into
/// `out/v11/`. A folder that holds bricks already takes these beside them: every border with
/// a brick there that this bake does not make is measured and reported (`borders`), never
/// stopping the bake; then the objects, the lists (this bake's rows win) and the index.
/// Of a scene baked for chosen bricks (`FILE.bricks` beside it, `m7-bake --bricks`) those
/// alone are written.
pub fn bake(file: &str, out: &str) -> Result<String, String> {
    let (road, f, _) = world_bake::load_area(Path::new(file))?;
    let hfile = Path::new(file).with_extension("heights");
    let heights = Scene::load(&hfile).map_err(|e| format!("{}: {e} (bake the area again with m7-bake --scene NAME: it writes the ground as measured beside it)", hfile.display()))?;
    if heights.world.frame != road.scene.world.frame {
        return Err(format!("{}: not of {file}'s frame", hfile.display()));
    }
    let list = Path::new(file).with_extension(bricks::CHOSEN);
    let chosen = match std::fs::read_to_string(&list) {
        Ok(s) => Some(bricks::chosen(&s).map_err(|e| format!("{}: {e}", list.display()))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", list.display())),
    };
    if let Some(c) = chosen.iter().flatten().find(|c| !brick_cells(&road, &f).contains(c)) {
        return Err(format!("{}: the scene has nothing in brick {}", list.display(), c.token()));
    }
    bake_road(&road, &heights, &f, &Path::new(out).join(bricks::FOLDER), chosen.as_deref())
}

/// `bake` of a scene read, its ground as measured `heights`, into version folder `root`:
/// every brick of the scene, or with `section` only those bricks (and the coarse cells
/// round them).
pub fn bake_road(road: &RoadScene, heights: &Scene, f: &S2Frame, root: &Path, section: Option<&[Cell]>) -> Result<String, String> {
    bake_road_with(road, heights, f, root, section, &Extra::default())
}

/// What a bake writes beyond what its scene gives (`lot_brick::bake`): sections of their
/// own in bricks' objects of the map's set (brick, tag, bytes: the exact ground and
/// the fixed obstacles, `lot_brick`), and the region's name in its headers (the area
/// the game knows it by; none: [`AREA`] for a folder's first, else its cell).
#[derive(Default)]
pub struct Extra {
    pub sections: Vec<(Cell, [u8; 4], Vec<u8>)>,
    pub name: Option<String>,
}

/// `bake_road` with `extra`.
pub fn bake_road_with(road: &RoadScene, heights: &Scene, f: &S2Frame, root: &Path, section: Option<&[Cell]>, extra: &Extra) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let (road, f, root) = (road, *f, root.to_path_buf());
    let whole = &road.scene;
    let mut cells = brick_cells(road, &f);
    if let Some(only) = section {
        cells.retain(|c| only.contains(c));
    }
    // (the bricks' frame is the level-5 cell's, from its centre: a scene of format v10, in a
    // frame of its own, is baked again for them)
    if !world_bake::in_cell_frame(&f) {
        return Err("the scene is baked in a frame of its own (format v10): bake it again with m7-bake --scene NAME".into());
    }
    // The folder's bricks in this scene's frame, and the level-5 cells it holds in others:
    // those are not added to (one frame per level-5 cell).
    let (published, others): (Vec<Bricks>, Vec<Bricks>) = match is_bricks(&root) {
        true => Bricks::regions_uncached(&root)?.into_iter().partition(|b| same_frame(&b.frame, &f)),
        false => Default::default(),
    };
    let published = published.into_iter().next();
    let free = |c: Cell| match others.iter().find(|b| b.cells.contains(&c)) {
        None => Ok(()),
        Some(b) => {
            let cell = |g: &S2Frame| g.cell(0.0, 0.0, m7_scene::geo::FRAME_LEVEL).token();
            Err(format!(
                "{}: its bricks in level-5 cell {} are in the frame of cell {}, this scene in cell {}'s: {}",
                root.display(),
                c.token(),
                cell(&b.frame),
                cell(&f),
                if cell(&b.frame) == cell(&f) {
                    "a frame of an older bake: bake the folder's bricks again with this baker, or this scene into another folder"
                } else if b.area == crate::lot_brick::LOT {
                    // (the lot's platform joins the frame of a region already there, `lot_brick::frame_for`, not the other way)
                    "the lot's platform is there in a frame of its own: bake the lot last (this scene into a folder without it, then 7m --bake-lot into that folder)"
                } else {
                    "another scene's ground reaches there: bake this one into another folder"
                }
            ))
        }
    };
    for c in &cells {
        free(c.parent(bricks::LIST_LEVEL))?;
    }
    // (the parking rows of the file beside the scene: the marked rows the bricks fill)
    crate::parking::load_rows(road);
    let keys = world::road_keys(whole);
    // Bricks, side by side: the cut, the ground, the look and the brick's own parked
    // vehicles first; the vehicles round each brick, its neighbours' too, go into its cut
    // after.
    struct Made {
        cut: Scene,
        carve: IntLattice,
        over: bricks::Overrides,
        hg: IntLattice,
        look: crate::scenery_view::Look,
        own: Vec<crate::parking::Parked>,
    }
    let next = AtomicUsize::new(0);
    let made: Mutex<Vec<Result<(Cell, Made), String>>> = Mutex::new(Vec::new());
    let repeat: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(&c) = cells.get(n) else { break };
                let r = (|| {
                    let (cut, look, own) = brick_cut(road, &keys, &f, c);
                    let mes = world::rebased(&world::cut_ground_in(&heights.grid.fine, &f, c, BRICK_GROUND_MARGIN));
                    let (hg, carve, over) = bricks::split_ground(&cut.grid.fine, &mes)?;
                    // (what the margin costs: the map's cut of the cell alone, deflated, against
                    // the brick's)
                    let bare = |m: f64| {
                        let mut t = world::cut_in(whole, c, "", 0, m, BRICK_GROUND_MARGIN);
                        t.grid.fine = empty_lattice();
                        t.grid.far = Dense::default();
                        t.cover.far = Dense::default();
                        t.water = Dense::default();
                        bricks::deflated_len(&t.to_bytes())
                    };
                    repeat.lock().unwrap().push((bare(0.0), bare(BRICK_MARGIN)));
                    Ok((c, Made { cut, carve, over, hg, look, own }))
                })();
                made.lock().unwrap().push(r);
            });
        }
    });
    let mut made = made.into_inner().unwrap().into_iter().collect::<Result<Vec<_>, String>>()?;
    made.sort_by_key(|m| m.0);
    // Every parked vehicle round the bricks made: theirs, and the published neighbours'.
    let mut round: Vec<crate::parking::Parked> = made.iter().flat_map(|(_, m)| m.own.iter().cloned()).collect();
    if let Some(p) = &published {
        let ours: BTreeSet<Cell> = made.iter().map(|(c, _)| *c).collect();
        let near: BTreeSet<Cell> = ours.iter().flat_map(|c| c.neighbours().into_iter().flatten()).filter(|n| !ours.contains(n)).collect();
        for n in near {
            if let Some(o) = p.object(BKind::Brick, n)? {
                round.extend(park_of(o.get(PARK).unwrap_or_default())?);
            }
        }
    }
    // (chosen bricks: the neighbours not published yet are in the scene's own ground)
    if section.is_some() {
        let ours: BTreeSet<Cell> = made.iter().map(|(c, _)| *c).collect();
        let near: BTreeSet<Cell> = ours.iter().flat_map(|c| c.neighbours().into_iter().flatten()).filter(|n| !ours.contains(n)).collect();
        for n in brick_cells(road, &f).into_iter().filter(|n| near.contains(n)) {
            if published.as_ref().map_or(Ok(None), |p| p.object(BKind::Brick, n))?.is_none() {
                round.extend(brick_cut(road, &keys, &f, n).2);
            }
        }
    }
    // (in one order, whichever bricks this bake makes)
    round.sort_by_key(|p| f.cell(p.c[0], p.c[1], BRICK_LEVEL));
    let mut objects: Vec<Object> = Vec::new();
    for (c, m) in made {
        let Made { mut cut, carve, over, hg, look, own } = m;
        let bb = f.bbox(c);
        let mg = BRICK_MARGIN;
        cut.world.parked = round
            .iter()
            .filter(|p| p.c[0] >= bb[0] - mg && p.c[0] <= bb[1] + mg && p.c[1] >= bb[2] - mg && p.c[1] <= bb[3] + mg)
            .map(|p| m7_scene::format::ParkedRec { kind: crate::vehicles::VehicleKind::ALL.iter().position(|k| *k == p.kind).unwrap_or(0) as u8, c: p.c, yaw: p.yaw })
            .collect();
        let mut osm = brick_of(c, cut, &carve, &over);
        osm.put(LOOK, look.to_bytes());
        osm.put(PARK, park_bytes(own.iter()));
        for (_, tag, b) in extra.sections.iter().filter(|x| x.0 == c) {
            osm.put(tag, b.clone());
        }
        let mut open = Object::new(BKind::Heights, c);
        open.put(HGTS, hg.to_bytes(true));
        objects.push(osm);
        objects.push(open);
    }
    let t_bricks = t0.elapsed().as_secs_f64();
    // Coarse cells, level 11: round the bricks (the water's margin) and the mid view's
    // reach round the scene's fine ground. Each grid this bake's within the water's margin
    // of its fine ground, the published values beyond where there are some
    // (`bricks::over`).
    let g = road.terrain.grid();
    let gb = [g.x0 - MID_REACH, g.x_max() + MID_REACH, g.z0 - MID_REACH, g.z_max() + MID_REACH];
    let mut mids: Vec<Cell> = if section.is_some() { Vec::new() } else { f.cells_in(gb, MID_LEVEL, 1000.0) };
    for &c in &cells {
        mids.extend(f.cells_in(world::grow(f.bbox(c), world::WATER_MARGIN), MID_LEVEL, 1000.0));
    }
    mids.sort();
    mids.dedup();
    let had = |kind: BKind, c: Cell| -> Result<Option<Arc<Object>>, String> { published.as_ref().map_or(Ok(None), |p| p.coarse(kind, c)) };
    // (chosen bricks: this bake answers for the ground round them, not for its window's edge)
    let fine = match section {
        None => [g.x0, g.x_max(), g.z0, g.z_max()],
        Some(_) => cells.iter().map(|&c| f.bbox(c)).fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |a, b| [a[0].min(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].max(b[3])]),
    };
    let own = world::grow(fine, world::WATER_MARGIN);
    for &c in &mids {
        let b = world::grow(f.bbox(c), COARSE_MARGIN);
        let (fc, fm) = bricks::split_dense(&whole.grid.far, &heights.grid.far, b, bricks::cm)?;
        let water = Crop::of(&whole.water, b, |v| lake_q(v, &whole.waters));
        let mine = vec![(*FCRV, fc.to_bytes(false)), (*CFAR, Crop::of(&whole.cover.far, b, bricks::whole).to_bytes(false)), (*WATR, water.to_bytes(false))];
        objects.push(coarse_over(BKind::Coarse, c, had(BKind::Coarse, c)?.as_deref(), mine, own)?);
        objects.push(coarse_over(BKind::CoarseHeights, c, had(BKind::CoarseHeights, c)?.as_deref(), vec![(*FHGT, fm.to_bytes(true))], own)?);
    }
    // Level 9: wherever the panorama reaches, and above every level-11 cell; each with its
    // header (`head_of`), the places of this bake's fine ground replaced.
    let pano = &whole.panorama;
    let pb = if pano.is_empty() { world::grow(gb, 26_000.0) } else { [pano.x0, pano.x0 + pano.cell * (pano.nx - 1) as f64, pano.z0, pano.z0 + pano.cell * (pano.nz - 1) as f64] };
    let mut fars = if section.is_some() { Vec::new() } else { f.cells_in(pb, FAR_LEVEL, 4000.0) };
    fars.extend(world_bake::parents(mids.iter().copied(), FAR_LEVEL));
    fars.sort();
    fars.dedup();
    for &c in &fars {
        let b = world::grow(f.bbox(c), PANO_MARGIN);
        let (pc, pm) = bricks::split_dense(&whole.panorama, &heights.panorama, b, bricks::dm)?;
        let mut head = head_of(road, &f, c);
        if section.is_some() {
            // (the routes on this bake's own ground only: their heights beyond it are not read)
            for (mut r, p) in std::mem::take(&mut head.roads).into_iter().zip(std::mem::take(&mut head.world.roads)) {
                r.samples.retain(|q| q.p[0] >= fine[0] && q.p[0] <= fine[1] && q.p[1] >= fine[2] && q.p[1] <= fine[3]);
                add_route(&mut head, r, p);
            }
        }
        let was = had(BKind::Coarse, c)?;
        if let Some(b) = was.as_ref().and_then(|o| o.get(HEAD)) {
            head = head_over(&Scene::from_bytes(b)?, head, fine)?;
        }
        without_single_points(&mut head);
        if let Some(n) = &extra.name {
            head.name = n.clone();
        }
        let mine = vec![(*PCRV, pc.to_bytes(false)), (*HEAD, head.to_bytes())];
        objects.push(coarse_over(BKind::Coarse, c, was.as_deref(), mine, own)?);
        objects.push(coarse_over(BKind::CoarseHeights, c, had(BKind::CoarseHeights, c)?.as_deref(), vec![(*PHGT, pm.to_bytes(true))], own)?);
    }
    // The rows, by level-5 cell.
    let mut sizes = Sizes::default();
    let mut payload: Vec<(String, Vec<u8>)> = Vec::new();
    let mut lists: BTreeMap<Cell, Vec<Row>> = BTreeMap::new();
    for o in &objects {
        let b = o.to_bytes();
        sizes.add(o, b.len());
        let sum = Object::checksum(&b);
        lists.entry(o.cell.parent(bricks::LIST_LEVEL)).or_default().push(Row { id: o.cell.id(), kind: o.kind, sum });
        payload.push((o.path(&b), b));
    }
    let lists: BTreeMap<Cell, List> = lists.into_iter().map(|(c, r)| (c, List::of(r))).collect();
    // (the coarse cells reach farther than the bricks)
    for c in lists.keys() {
        free(*c)?;
    }
    // The borders with bricks already published that this bake does not make, measured.
    let said = borders(&root, &f, &objects)?;
    let (place_lists, places) = m7_scene::places::lists(&root, &f, whole, &road.terrain, &cells)?;
    // Objects with each set's licence, then the lists (merged with what is there), then
    // the index.
    for (rel, b) in payload.iter().chain(&place_lists) {
        write(&root, rel, b)?;
    }
    write(&root, &format!("{}/LICENCE.txt", bricks::OSM), LICENCES[0].1)?;
    write(&root, &format!("{}/LICENCE.txt", bricks::OPEN), LICENCES[1].1)?;
    let mut held: Vec<Cell> = match std::fs::read(root.join(bricks::INDEX)) {
        Ok(b) => bricks::index_of(&b)?,
        Err(_) => Vec::new(),
    };
    for (c, l) in &lists {
        let rel = List::path(*c);
        let old = match std::fs::read(root.join(&rel)) {
            Ok(b) => List::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?,
            Err(_) => List::default(),
        };
        write(&root, &rel, &old.merge(l).to_bytes())?;
        held.push(*c);
    }
    write(&root, bricks::INDEX, &bricks::index_bytes(&held))?;
    Ok(format!(
        "{} bricks, {} coarse cells at level 11, {} at level 9 in {:.1} s (bricks {:.1} s)\n{}\n{}\n{places}\n{said}",
        cells.len(),
        mids.len(),
        fars.len(),
        t0.elapsed().as_secs_f64(),
        t_bricks,
        sizes.lines(),
        {
            let r = repeat.into_inner().unwrap();
            let (a, b) = r.iter().fold((0, 0), |(a, b), &(x, y)| (a + x, b + y));
            format!("the map's cuts, deflated: {:.2} MB with the cells alone, {:.2} MB with the {BRICK_MARGIN} m margin ({:+.1} %)", a as f64 / 1e6, b as f64 / 1e6, 100.0 * (b as f64 / a.max(1) as f64 - 1.0))
        }
    ))
}

/// A brick's cut of the scene of `road` (its roads' own numbers `keys`,
/// `world::road_keys`): the map within `BRICK_MARGIN` of cell `c` and the ground within
/// `BRICK_GROUND_MARGIN`, its roads named by their own numbers, nothing of the scene it
/// was cut from as a whole (no title or start); its look (`Look::of`); and the parked
/// vehicles it places (`parking::place`), those whose centre lies in its cell.
pub(crate) fn brick_cut(road: &RoadScene, keys: &[u32], f: &S2Frame, c: Cell) -> (Scene, crate::scenery_view::Look, Vec<crate::parking::Parked>) {
    let whole = &road.scene;
    let mut cut = world::cut_in(whole, c, "", 0, BRICK_MARGIN, BRICK_GROUND_MARGIN);
    let look = crate::scenery_view::Look::of(whole, &mut cut);
    world::keyed_pieces(&mut cut, keys);
    cut.title = String::new();
    cut.start = [0.0; 3];
    // (the lattices on their own blocks: a brick's bytes name no larger grid, and its vehicles
    // stand on the ground as the brick has it)
    cut.grid.fine = world::rebased(&cut.grid.fine);
    cut.cover.cells = world::rebased(&cut.cover.cells);
    // (a no-exit sign names its street by its place in the whole scene's list)
    cut.props.iter_mut().filter(|p| p.kind == m7_scene::format::prop::NO_EXIT).for_each(|p| p.value = 0.0);
    let mut own = crate::parking::place(&cut, &SceneTerrain::new(&cut), &crate::parking::rows(whole));
    own.retain(|p| f.cell(p.c[0], p.c[1], BRICK_LEVEL) == c);
    (cut, look, own)
}

/// A brick's object in the map's set: the cut without its ground's heights and its coarse
/// grids, its origin left out (the frame says where it is), with the carving.
fn brick_of(c: Cell, mut cut: Scene, carve: &IntLattice, over: &bricks::Overrides) -> Object {
    cut.grid.fine = empty_lattice();
    cut.grid.far = Dense::default();
    cut.cover.far = Dense::default();
    cut.water = Dense::default();
    // (the waters are numbered where the coarse cells' water cells are read)
    cut.waters = Vec::new();
    cut.origin_utm = [0.0, 0.0];
    cut.origin_latlon = [0.0, 0.0];
    let mut o = Object::new(BKind::Brick, c);
    o.put(SCEN, cut.to_bytes());
    o.put(CARV, bricks::carve_runs(carve));
    o.put(COVR, bricks::overrides_bytes(over));
    o
}

/// The parked vehicles of a brick as its pictures draw them (kind, colour, footprint
/// centre and heading, position and rotation as the brick placed them,
/// `parking::place`).
fn park_bytes<'a>(list: impl Iterator<Item = &'a crate::parking::Parked>) -> Vec<u8> {
    let mut b = Vec::new();
    for p in list {
        b.push(crate::vehicles::VehicleKind::ALL.iter().position(|k| *k == p.kind).unwrap_or(0) as u8);
        b.extend_from_slice(&(p.colour as u32).to_le_bytes());
        for v in [p.c[0], p.c[1], p.yaw, p.pos[0], p.pos[1], p.pos[2]] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in p.rot.to_array() {
            b.extend_from_slice(&v.to_le_bytes());
        }
    }
    b
}

fn park_of(b: &[u8]) -> Result<Vec<crate::parking::Parked>, String> {
    const N: usize = 1 + 4 + 6 * 8 + 4 * 4;
    if b.len() % N != 0 {
        return Err("brick: parked vehicles cut short".into());
    }
    let f64_at = |r: &[u8], k: usize| f64::from_le_bytes(r[5 + 8 * k..13 + 8 * k].try_into().unwrap());
    b.chunks_exact(N)
        .map(|r| {
            let kind = *crate::vehicles::VehicleKind::ALL.get(r[0] as usize).ok_or("brick: a parked vehicle of unknown kind")?;
            let q: [f32; 4] = std::array::from_fn(|k| f32::from_le_bytes(r[53 + 4 * k..57 + 4 * k].try_into().unwrap()));
            Ok(crate::parking::Parked {
                kind,
                colour: u32::from_le_bytes(r[1..5].try_into().unwrap()) as usize,
                c: [f64_at(r, 0), f64_at(r, 1)],
                yaw: f64_at(r, 2),
                pos: [f64_at(r, 3), f64_at(r, 4), f64_at(r, 5)],
                rot: bevy::math::Quat::from_array(q),
                area: crate::parking::Area::Street,
                road: usize::MAX,
            })
        })
        .collect()
}

/// How near an open road a place of the map lies to be a start: the globe's jump points
/// and the folder's start (a choice: a village's middle to its streets, estimate) [m].
const START_REACH: f64 = 300.0;

/// The header a level-9 cell carries: the frame, the credits, the sea's level, and the
/// places of the map in the cell, those within `START_REACH` of an open road with their
/// start (their own, else the place itself: the globe lands the car on the road nearest
/// it, `globe_jump::landing`); the routes' outline there (`world::route_outline`).
fn head_of(road: &RoadScene, f: &S2Frame, c: Cell) -> Scene {
    let whole = &road.scene;
    let mut h = world::bare_scene(whole, "");
    h.title = String::new();
    h.start = [0.0; 3];
    h.origin_utm = [0.0, 0.0];
    h.origin_latlon = [0.0, 0.0];
    // (the box of the fine ground and its cover, no nodes: the near ground is drawn on it,
    // `road_view::near_extent`)
    h.grid.fine = geometry_of(&whole.grid.fine);
    h.cover.cells = geometry_of(&whole.cover.cells);
    // (the waters are numbered where the coarse cells' water cells are read)
    h.waters = Vec::new();
    let t = road.terrain.as_ref();
    let near_road = |p: [f64; 2]| {
        t.nearest_section(p[0], p[1]).is_some_and(|(ri, s, _, _)| {
            let q = t.road_point(ri, s, 0.0).0;
            (q[0] - p[0]).hypot(q[1] - p[1]) <= START_REACH
        })
    };
    h.places = whole
        .places
        .iter()
        .filter(|p| f.cell(p.p[0], p.p[1], FAR_LEVEL) == c)
        .map(|p| m7_scene::format::Place { start: near_road(p.p).then(|| p.start.unwrap_or([p.p[0], p.p[1], 0.0])), ..p.clone() })
        .collect();
    by_name(&mut h.places);
    let here = |p: [f64; 2]| f.cell(p[0], p[1], FAR_LEVEL) == c;
    let (roads, pieces) = world::route_outline(whole, here);
    for (r, p) in roads.into_iter().zip(pieces) {
        add_route(&mut h, r, p);
    }
    h
}

/// Cross-sections of a route added to those `s` has of it: the routes in the order of their
/// numbers, the cross-sections in that of their stations, so that a header is the same
/// whatever was written first. (What `s` holds of a route says nothing of its whole length:
/// its ends are those of the cross-sections.)
fn add_route(s: &mut Scene, r: m7_scene::Road, piece: m7_scene::format::RoadPiece) {
    if r.samples.is_empty() {
        return;
    }
    match s.world.roads.iter().position(|p| p.id == piece.id) {
        Some(i) => {
            let ss = &mut s.roads[i].samples;
            ss.extend(r.samples);
            ss.sort_by(|a, b| a.s.total_cmp(&b.s).then(a.p[0].total_cmp(&b.p[0])).then(a.p[1].total_cmp(&b.p[1])));
            ss.dedup_by_key(|q| (q.s, q.p));
        }
        None => {
            let i = s.world.roads.partition_point(|p| p.id < piece.id);
            s.roads.insert(i, r);
            s.world.roads.insert(i, piece);
        }
    }
    for (r, p) in s.roads.iter().zip(&mut s.world.roads) {
        let ss = &r.samples;
        let half = ss.iter().map(|q| q.hw[0].max(q.hw[1])).fold(0.0, f64::max);
        *p = m7_scene::format::RoadPiece { id: p.id, cut: 0, first: 0, s0: ss[0].s, s1: ss[ss.len() - 1].s, half, ds0: 0.0 };
    }
}

/// The routes' outlines as a folder baked now gives them: each level-9 header written, read
/// back, and put together (for tests, and the parity test's bricks from before outlines).
#[cfg(test)]
pub(crate) fn headers_put_together(road: &RoadScene, f: &S2Frame) -> Scene {
    let mains = road.scene.roads.iter().filter(|r| r.kind == m7_scene::RoadKind::Main);
    let cells: BTreeSet<Cell> = mains.flat_map(|r| &r.samples).map(|q| f.cell(q.p[0], q.p[1], FAR_LEVEL)).collect();
    let mut d = world::bare_scene(&road.scene, "");
    for c in cells {
        let mut h = head_of(road, f, c);
        without_single_points(&mut h);
        let h = Scene::from_bytes(&h.to_bytes()).unwrap();
        for (r, p) in h.roads.into_iter().zip(h.world.roads) {
            add_route(&mut d, r, p);
        }
    }
    d
}

/// A header without the routes it has a single point of: no line to draw, and a scene file
/// holds none of one point.
fn without_single_points(s: &mut Scene) {
    let line: Vec<bool> = s.roads.iter().map(|r| r.samples.len() > 1).collect();
    let mut i = line.iter();
    s.roads.retain(|_| *i.next().unwrap());
    let mut i = line.iter();
    s.world.roads.retain(|_| *i.next().unwrap());
}

/// Places in the order headers keep them: by name, then by place.
fn by_name(places: &mut [m7_scene::format::Place]) {
    places.sort_by(|a, b| a.name.cmp(&b.name).then(a.p[0].total_cmp(&b.p[0])).then(a.p[1].total_cmp(&b.p[1])));
}

/// A level-9 header baked again (`new`) over the one published (`old`): the places of the
/// new bake, and those of the old outside the new bake's fine ground (`fine`, [x0, x1, z0,
/// z1]); the credits of both; the higher sea level (an inland scene has none,
/// `format::NO_SEA`); the box of both bakes' fine ground (`span`).
fn head_over(old: &Scene, mut new: Scene, fine: [f64; 4]) -> Result<Scene, String> {
    new.grid.fine = span(&old.grid.fine, &new.grid.fine)?;
    new.cover.cells = span(&old.cover.cells, &new.cover.cells)?;
    let inside = |p: [f64; 2]| p[0] >= fine[0] && p[0] <= fine[1] && p[1] >= fine[2] && p[1] <= fine[3];
    let kept: Vec<m7_scene::format::Place> = old.places.iter().filter(|p| !inside(p.p) && !new.places.iter().any(|q| q.name == p.name && q.p == p.p)).cloned().collect();
    new.places.extend(kept);
    by_name(&mut new.places);
    for (r, p) in old.roads.iter().zip(&old.world.roads) {
        let kept: Vec<_> = r.samples.iter().filter(|q| !inside(q.p)).copied().collect();
        add_route(&mut new, m7_scene::Road { samples: kept, ..r.clone() }, *p);
    }
    for a in old.attribution.iter().rev() {
        if !new.attribution.contains(a) {
            new.attribution.insert(0, a.clone());
        }
    }
    new.sea_level = new.sea_level.max(old.sea_level);
    Ok(new)
}

/// A coarse object of cell `c` from this bake's sections (`mine`) over the object
/// published there (`had`): each grid by `bricks::over` (`own`, the box this bake answers
/// for), the header as it is (put together before, `head_over`).
fn coarse_over(kind: BKind, c: Cell, had: Option<&Object>, mine: Vec<([u8; 4], Vec<u8>)>, own: [f64; 4]) -> Result<Object, String> {
    let diff = |tag: &[u8; 4]| tag == FHGT || tag == PHGT;
    let mut o = Object::new(kind, c);
    for (tag, b) in mine {
        let bytes = match had.and_then(|h| h.get(&tag)) {
            None => b,
            Some(_) if &tag == HEAD => b,
            Some(was) => bricks::over(&Crop::from_bytes(was)?, &Crop::from_bytes(&b)?, own, &tag == WATR)?.to_bytes(diff(&tag)),
        };
        o.put(&tag, bytes);
    }
    Ok(o)
}

/// A water cell as the coarse cells keep it, the same whichever scene's list of waters
/// numbered it (`id`, 0 or 1 + its index in `waters`): 0 dry, else its lake's level, the
/// bits of the f32 the drawing and the shore band use, plus one (never 0 or `NONE_Q`, which
/// are NaNs' bits).
fn lake_q(id: f32, waters: &[m7_scene::format::Water]) -> i32 {
    if id.is_nan() {
        bricks::NONE_Q
    } else if id < 1.0 {
        0
    } else {
        waters.get(id as usize - 1).map_or(0, |w| (w.level as f32).to_bits().wrapping_add(1) as i32)
    }
}

/// The lake's level of a water cell kept by `lake_q` (none when dry or missing).
fn lake_level(q: i32) -> Option<f32> {
    (q != 0 && q != bricks::NONE_Q).then(|| f32::from_bits((q as u32).wrapping_sub(1)))
}

/// Water cells kept by `lake_q` put together and numbered as a scene numbers them: its
/// list of waters, one per level, lowest first, and the cells 0 (dry, or held by no cell:
/// between two bakes' windows) or 1 + a water's index.
fn lakes_numbered(crops: &[Crop]) -> Result<Option<(Vec<m7_scene::format::Water>, Dense)>, String> {
    let mut qs: Vec<i32> = crops.iter().flat_map(|c| c.v.iter().copied()).filter(|&q| lake_level(q).is_some()).collect();
    qs.sort_by(|a, b| lake_level(*a).unwrap().total_cmp(&lake_level(*b).unwrap()));
    qs.dedup();
    let waters = qs.iter().map(|&q| lake_level(q).unwrap() as f64).map(|level| m7_scene::format::Water { name: format!("water at {level:.2} m"), level }).collect();
    let id = |q: i32| qs.iter().position(|&w| w == q).map_or(0.0, |n| (n + 1) as f32);
    Ok(bricks::put_together(crops, id)?.map(|mut d| {
        for v in d.h.iter_mut().filter(|v| v.is_nan()) {
            *v = 0.0;
        }
        (waters, d)
    }))
}

/// The borders of the bricks a bake writes (`objects`) with bricks published in `root`
/// that it does not make: every brick on the outer border of the bake that has a
/// published neighbour, and how much the two differ in their overlap
/// (`border::border`), in words and one line of JSON each (`border-json`). Measured
/// before the bake's objects are written; it never stops the bake.
fn borders(root: &Path, f: &S2Frame, objects: &[Object]) -> Result<String, String> {
    if !root.join(bricks::INDEX).is_file() {
        return Ok("borders: an empty folder, no published neighbours".into());
    }
    let ours: BTreeMap<Cell, (&Object, &Object)> = {
        let mut by: BTreeMap<Cell, (Option<&Object>, Option<&Object>)> = BTreeMap::new();
        for o in objects.iter().filter(|o| matches!(o.kind, BKind::Brick | BKind::Heights)) {
            let e = by.entry(o.cell).or_default();
            if o.kind == BKind::Brick {
                e.0 = Some(o);
            } else {
                e.1 = Some(o);
            }
        }
        by.into_iter().filter_map(|(c, (a, b))| Some((c, (a?, b?)))).collect()
    };
    // (a folder that cannot be read, or a neighbour that cannot, is said, not a stop)
    let published = match Bricks::regions_uncached(root).map(|r| r.into_iter().find(|b| same_frame(&b.frame, f))) {
        Ok(Some(p)) => p,
        Ok(None) => return Ok("borders: no published neighbours in this scene's frame".into()),
        Err(e) => return Ok(format!("borders: the folder's bricks not read ({e}), nothing measured")),
    };
    let (mut same, mut unread, mut lines, mut json) = (0, 0, Vec::new(), Vec::new());
    for (&c, &(osm, open)) in &ours {
        let mut mine: Option<border::Held> = None;
        for n in c.neighbours().into_iter().flatten() {
            if ours.contains_key(&n) || !published.rows.contains_key(&(n.id(), BKind::Brick)) {
                continue;
            }
            if mine.is_none() {
                mine = Some(border::held(osm, open)?);
            }
            let mine = mine.as_ref().unwrap();
            let theirs = (|| {
                let osm = published.object(BKind::Brick, n)?.ok_or("no brick object")?;
                let open = published.object(BKind::Heights, n)?.ok_or("no heights object")?;
                border::held(&osm, &open)
            })();
            let theirs = match theirs {
                Ok(t) => t,
                Err(e) => {
                    unread += 1;
                    lines.push(format!("  {} beside published {}: the neighbour not read ({e})", c.token(), n.token()));
                    json.push(format!("border-json {{\"brick\": \"{}\", \"neighbour\": \"{}\", \"error\": {:?}}}", c.token(), n.token(), e));
                    continue;
                }
            };
            let b = border::border(f, c, mine, n, &theirs);
            if b.same() {
                same += 1;
            } else {
                lines.push(format!("  {} beside published {}: {}", c.token(), n.token(), b.say()));
            }
            json.push(format!("border-json {}", b.json(c, n)));
        }
    }
    let n = json.len();
    let mut out = format!("borders: {n} with published bricks, {same} the same, {} differing, {unread} not read", n - same - unread);
    for l in lines.into_iter().chain(json) {
        out += "\n";
        out += &l;
    }
    Ok(out)
}

/// The coarse grids round a box (`Bricks::coarse_grids`).
#[derive(Default)]
struct Coarse {
    far: Dense,
    cover: Dense,
    water: Dense,
    waters: Vec<m7_scene::format::Water>,
}

/// How many coarse objects a run keeps (estimate: the level-11 cells the middle view
/// reaches round the car and the level-9 cells of the far view, both sets, with room).
const COARSE_HELD: usize = 96;

/// How many felt tiles' pictures a run keeps, by geometry (estimate: the felt tiles whose
/// pictures are drawn round the car, about 3 by 3, at both geometries while the setting
/// changes, with room; each is asked for once per level-15 cell).
const CHUNKS_HELD: usize = 32;

/// How many bricks read whole a run keeps (the felt tiles round the car and the chunk
/// workers' come from two to four; estimate).
const FULL_HELD: usize = 6;

/// A brick read whole (`Bricks::full`).
pub struct Full {
    /// Its cut of the scene with its 2 m ground (no coarse grids).
    pub scene: Scene,
    pub look: crate::scenery_view::Look,
    pub parked: Vec<crate::parking::Parked>,
    /// Its exact ground and fixed obstacles, placed (`lot_brick`), if it carries them.
    pub placed: Option<Arc<crate::lot_brick::Placed>>,
}

/// How many bricks made ready to draw a run keeps (estimate: the brick under
/// the car and its neighbours as the car crosses a corner).
const DRAWN_HELD: usize = 4;

/// A brick made ready to draw (`Bricks::drawn`), with the 250 m squares of the chunk
/// builder built so far: each is built once, from the whole brick, and gives its pieces to
/// the felt tiles it meets as they are asked for.
pub struct Drawn {
    brick: Cell,
    road: RoadScene,
    sh: road_view::Shared,
    look: Arc<crate::scenery_view::Look>,
    /// Per square, level of cells and detail (whether the mid one): the pieces of the brick's cells not yet taken, and the felt
    /// tiles that took theirs.
    squares: Mutex<HashMap<(i32, i32, u8, bool), Arc<Mutex<Option<(world_bake::Pieces, BTreeSet<Cell>)>>>>>,
}

impl Drawn {
    /// The 250 m squares of the chunk builder meeting box `bb`, row by row.
    fn squares_in(bb: [f64; 4]) -> impl Iterator<Item = (i32, i32)> {
        let n = |v: f64| (v / CHUNK).floor() as i32;
        (n(bb[2])..=n(bb[3])).flat_map(move |k| (n(bb[0])..=n(bb[1])).map(move |i| (i, k)))
    }

    /// The pieces of square (i, k), cut in cells of `level`: the brick's own cells only.
    fn square(&self, f: &S2Frame, face: u8, (i, k): (i32, i32), level: u8) -> world_bake::Pieces {
        let all = world_bake::chunk_pieces(&self.road, &self.sh, (i, k), f, face, level);
        all.into_iter().filter(|(cell, _)| (Cell { face, level, i: cell.0, j: cell.1 }).parent(BRICK_LEVEL) == self.brick).collect()
    }

    /// Builds those of felt tile `c`'s squares that nobody has built or is building, until
    /// `done`: threads that ask for one tile at the same time share its squares out this
    /// way. (A tile let go and asked for again while its brick is held is built by one:
    /// `pictures`.) `pictures` puts the pieces together in one order, whoever built them.
    fn help(&self, f: &S2Frame, face: u8, c: Cell, low: bool, level: u8, done: impl Fn() -> bool) {
        road_view::with_low(low, || {
            for (i, k) in Self::squares_in(f.bbox(c)) {
                if done() {
                    return;
                }
                let slot = self.squares.lock().unwrap().entry((i, k, level, low)).or_default().clone();
                let Ok(mut sq) = slot.try_lock() else { continue };
                if sq.is_none() {
                    *sq = Some((self.square(f, face, (i, k), level), BTreeSet::new()));
                }
            }
        })
    }

    /// The pictures of felt tile `c`'s cells of `level` (in this brick): their pieces from
    /// every square meeting it, merged in the bake's order (row by row), skirts added.
    fn pictures(&self, f: &S2Frame, face: u8, c: Cell, low: bool, level: u8) -> BTreeMap<(u32, u32), MeshObject> {
        let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
        road_view::with_low(low, || {
            let mine = |cell: &(u32, u32)| (Cell { face, level, i: cell.0, j: cell.1 }).parent(TILE_LEVEL) == c;
            let mut pending: world_bake::Pieces = BTreeMap::new();
            for (i, k) in Self::squares_in(f.bbox(c)) {
                let slot = self.squares.lock().unwrap().entry((i, k, level, low)).or_default().clone();
                let mut sq = slot.lock().unwrap();
                if sq.as_ref().is_none_or(|(_, took)| took.contains(&c)) {
                    *sq = Some((self.square(f, face, (i, k), level), BTreeSet::new()));
                }
                let (pieces, took) = sq.as_mut().unwrap();
                took.insert(c);
                let keys: Vec<(u32, u32)> = pieces.keys().filter(|k| mine(k)).copied().collect();
                for key in keys {
                    let co = pieces.remove(&key).unwrap();
                    pending.entry(key).or_default().merge(co);
                }
            }
            let mut out = BTreeMap::new();
            for ((i, j), co) in pending {
                if let Some((o, _)) = world_bake::cell_object(f, Cell { face, level, i, j }, kind, co, &self.road.terrain, &self.sh) {
                    out.insert((i, j), o);
                }
            }
            out
        })
    }
}

/// A brick read: its cut (without coarse grids) and its 2 m ground.
pub struct BrickParts {
    pub scene: Scene,
    pub ground: Lattice,
}

fn brick_parts(osm: &Object, open: &Object) -> Result<BrickParts, String> {
    let need = |o: &Object, t: &[u8; 4]| o.get(t).ok_or(format!("brick {}: no {} section", o.cell.token(), String::from_utf8_lossy(t))).map(|b| b.to_vec());
    let scene = Scene::from_bytes(&need(osm, SCEN)?)?;
    let mes = IntLattice::from_bytes(&need(open, HGTS)?)?;
    let carve = bricks::carve_of_runs(&need(osm, CARV)?, &mes)?;
    let over = bricks::overrides_of(&need(osm, COVR)?)?;
    Ok(BrickParts { scene, ground: bricks::join_ground(&mes, &carve, &over)? })
}

// ---- Reading -----------------------------------------------------------------------------

/// Whether `root` is a folder of bricks (its index there), or this run's cache of an
/// address of bricks (`.../v11`, `world_fetch`).
pub fn is_bricks(root: &Path) -> bool {
    if crate::world_fetch::is_fetched(root) {
        return root.ends_with(bricks::FOLDER);
    }
    std::fs::read(root.join(bricks::INDEX)).is_ok_and(|b| bricks::index_of(&b).is_ok())
}

/// The bricks of a folder that share one frame (a region: the level-5 cells baked in it),
/// opened: their rows, their frame, and what has been built from them. A folder holds as
/// many as were put in it ([`regions`]).
pub struct Bricks {
    pub root: PathBuf,
    /// The region's name as an area of the world (`world_store::AreaFrame`): [`AREA`] for the
    /// folder's first, the first level-5 cell's token for the others.
    pub area: String,
    /// The level-5 cells whose lists it has.
    pub cells: Vec<Cell>,
    pub rows: HashMap<(u64, BKind), u64>,
    pub frame: S2Frame,
    pub face: u8,
    /// The first level-9 header listed (its frame is the region's).
    pub head: Scene,
    /// The lists of places, with their level-5 cells: those there are, read with the brick
    /// lists.
    pub places: Vec<(Cell, m7_scene::places::List)>,
    coarse: Mutex<Vec<((u64, BKind), Arc<Object>)>>,
    full: Mutex<Vec<(Cell, Arc<Full>)>>,
    drawn: Mutex<Vec<(Cell, Arc<OnceLock<Result<Arc<Drawn>, String>>>)>>,
    chunks: Mutex<Vec<((Cell, bool, u8), Arc<OnceLock<Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String>>>)>>,
    /// Its directory and its seas put together from its headers (`directory_seas`), and
    /// whether every header could be read (else it is put together again when asked).
    dir: Mutex<Option<Made>>,
}

/// A region's directory and seas, as put together from its headers, and whether all
/// were read.
type Made = (Arc<Scene>, Seas, bool);

/// The level-9 cells whose header could be read, each with its sea level
/// (`format::NO_SEA`: none): the sea is the header's own, as its bake gave it, so a region
/// whose bakes differ (an inland area with the lot's platform at sea in its frame) has it
/// where it is, not everywhere.
pub type Seas = Arc<[(Cell, f64)]>;

/// A folder's regions, once read; locked while they are.
type Opened = Arc<Mutex<Option<Arc<[Arc<Bricks>]>>>>;

/// The folders opened this run, each with its regions. The list is never locked while a
/// folder is read: an address that answers slowly holds up only who asks for that address.
static OPEN: Mutex<Vec<(PathBuf, Opened)>> = Mutex::new(Vec::new());

/// The regions of the bricks at `root`, a folder or a zip of them (opened once per run), in
/// the order of their cells.
pub fn regions(root: &Path) -> Result<Arc<[Arc<Bricks>]>, String> {
    if !OPEN.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|b| b.0 == root) {
        // (a file is always opened as a zip of bricks, so that a damaged one says so)
        match crate::world_fetch::zip(root) {
            Some(z) => drop(z?),
            None if is_bricks(root) => {}
            None => return Err(format!("{}: no scene bricks", root.display())),
        }
    }
    open(root)
}

/// The region of the bricks at `root` that cell `c` (level 5 or finer) lies in.
pub fn of(root: &Path, c: Cell) -> Result<Arc<Bricks>, String> {
    let home = c.parent(bricks::LIST_LEVEL);
    let r = regions(root)?;
    r.iter().find(|b| b.cells.contains(&home)).cloned().ok_or(format!("{}: no bricks round cell {}", root.display(), c.token()))
}

/// The region of the bricks at `root` that is area `name` of the world.
pub fn area(root: &Path, name: &str) -> Option<Arc<Bricks>> {
    regions(root).ok()?.iter().find(|b| b.area == name).cloned()
}

/// The folder of bricks at `root`, opened once per run.
fn open(root: &Path) -> Result<Arc<[Arc<Bricks>]>, String> {
    let slot = {
        let mut v = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        match v.iter().find(|b| b.0 == root) {
            Some(b) => b.1.clone(),
            None => {
                v.push((root.to_path_buf(), Opened::default()));
                v[v.len() - 1].1.clone()
            }
        }
    };
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = &*slot {
        return Ok(r.clone());
    }
    let r: Arc<[Arc<Bricks>]> = Bricks::read_regions(root, true)?.into_iter().map(Arc::new).collect();
    *slot = Some(r.clone());
    Ok(r)
}

/// Whether two frames are the same, bit for bit.
fn same_frame(a: &S2Frame, b: &S2Frame) -> bool {
    let bits = |g: &S2Frame| [g.p0, g.ex, g.ez].map(|v| v.map(f64::to_bits));
    bits(a) == bits(b)
}

impl Bricks {
    /// The folder's first region.
    #[cfg(test)]
    pub fn open_uncached(root: &Path) -> Result<Bricks, String> {
        Ok(Bricks::regions_uncached(root)?.remove(0))
    }

    /// The folder's regions: its level-5 cells in the index's order, those in one frame
    /// together. (One level-5 cell's list is of one bake's frame: `bake_road` adds to it in
    /// no other. The frame is in every level-9 header: the first of each list is read.)
    pub fn regions_uncached(root: &Path) -> Result<Vec<Bricks>, String> {
        Bricks::read_regions(root, false)
    }

    /// The regions; with `some`, a level-5 cell that cannot be read is left out, said in the
    /// log, and the others are there without it.
    fn read_regions(root: &Path, some: bool) -> Result<Vec<Bricks>, String> {
        type Head = (HashMap<(u64, BKind), u64>, Cell, Scene, S2Frame);
        let list = |c: Cell| -> Result<Head, String> {
            let rel = List::path(c);
            let l = List::from_bytes(&crate::world_store::read_object(root, &rel)?).map_err(|e| format!("{rel}: {e}"))?;
            let rows: HashMap<(u64, BKind), u64> = l.rows.into_iter().map(|r| ((r.id, r.kind), r.sum)).collect();
            let nines = rows.keys().filter(|k| k.1 == BKind::Coarse).filter_map(|k| Cell::from_id(k.0)).filter(|c| c.level == FAR_LEVEL);
            let first = nines.min_by_key(|c| c.id()).ok_or(format!("{}: no level-9 cell listed in {rel}", root.display()))?;
            let o = read_listed(root, &rows, BKind::Coarse, first)?.ok_or("no level-9 header")?;
            let head = Scene::from_bytes(o.get(HEAD).ok_or("a level-9 cell without its header")?)?;
            let frame = world::s2frame(&head).ok_or("the header has no frame")?;
            Ok((rows, first, head, frame))
        };
        // (from the folder, or from the address this run's cache stands for)
        let idx = crate::world_store::read_object(root, bricks::INDEX).map_err(|e| format!("{}: {e}", root.display()))?;
        let mut out: Vec<Bricks> = Vec::new();
        let mut unread = None;
        for c in bricks::index_of(&idx)? {
            let (rows, first, head, frame) = match list(c) {
                Ok(l) => l,
                Err(e) if some => {
                    bevy::log::warn!("{}: the bricks of level-5 cell {} are left out: {e}", root.display(), c.token());
                    unread = Some(e);
                    continue;
                }
                Err(e) => return Err(e),
            };
            let k = out.iter().position(|b| same_frame(&b.frame, &frame)).unwrap_or_else(|| {
                // (a region its headers name is known by that name, `Extra::name`; of the
                // others the first is [`AREA`], so a named one put beside them renames none)
                let area = match head.name.as_str() {
                    "" if !out.iter().any(|b| b.area == AREA) => AREA.to_string(),
                    "" => c.token(),
                    n => n.to_string(),
                };
                out.push(Bricks {
                    root: root.to_path_buf(),
                    area,
                    cells: Vec::new(),
                    rows: HashMap::new(),
                    frame,
                    face: first.face,
                    head,
                    places: Vec::new(),
                    coarse: Mutex::new(Vec::new()),
                    full: Mutex::new(Vec::new()),
                    drawn: Mutex::new(Vec::new()),
                    chunks: Mutex::new(Vec::new()),
                    dir: Mutex::new(None),
                });
                out.len() - 1
            });
            let b = &mut out[k];
            b.cells.push(c);
            b.rows.extend(rows);
            let rel = m7_scene::places::List::path(c);
            match crate::world_store::read_object(root, &rel).and_then(|b| m7_scene::places::List::from_bytes(&b)) {
                Ok(l) => b.places.push((c, l)),
                // (bricks from before the lists: the headers' places)
                Err(e) if ["HTTP 404", "(os error 2)", "(os error 3)", "not in the zip"].iter().any(|a| e.contains(a)) => {}
                Err(e) => bevy::log::warn!("places of cell {}: {e}", c.token()),
            }
        }
        if out.is_empty() { Err(unread.unwrap_or(format!("{}: no level-5 cell listed", root.display()))) } else { Ok(out) }
    }

    /// The object of `kind` of `c`, if listed (read and checked against its row).
    pub fn object(&self, kind: BKind, c: Cell) -> Result<Option<Object>, String> {
        read_listed(&self.root, &self.rows, kind, c)
    }

    fn coarse(&self, kind: BKind, c: Cell) -> Result<Option<Arc<Object>>, String> {
        let key = (c.id(), kind);
        if let Some((_, o)) = self.coarse.lock().unwrap().iter().find(|(k, _)| *k == key) {
            return Ok(Some(o.clone()));
        }
        let Some(o) = self.object(kind, c)? else { return Ok(None) };
        let o = Arc::new(o);
        let mut held = self.coarse.lock().unwrap();
        held.retain(|(k, _)| *k != key);
        held.push((key, o.clone()));
        if held.len() > COARSE_HELD {
            held.remove(0);
        }
        Ok(Some(o))
    }

    /// The identity of cell `c`'s objects (both sets), for the lists of children; 0: none.
    /// A felt tile's is its brick's and its own cell's.
    pub fn identity(&self, c: Cell) -> u64 {
        let pair = |c: Cell, a: BKind, b: BKind| match (self.rows.get(&(c.id(), a)), self.rows.get(&(c.id(), b))) {
            (Some(&a), Some(&b)) => identity(a, b),
            _ => 0,
        };
        if c.level == TILE_LEVEL {
            match pair(c.parent(BRICK_LEVEL), BKind::Brick, BKind::Heights) {
                0 => 0,
                b => identity(b, c.id()),
            }
        } else {
            pair(c, BKind::Coarse, BKind::CoarseHeights)
        }
    }

    /// Brick `b` read whole: its scene with its 2 m ground, the look of its pictures, its
    /// parked vehicles (the last few read are kept).
    pub fn full(&self, b: Cell) -> Result<Arc<Full>, String> {
        if let Some((_, f)) = self.full.lock().unwrap().iter().find(|(c, _)| *c == b) {
            return Ok(f.clone());
        }
        let osm = self.object(BKind::Brick, b)?.ok_or(format!("no brick {}", b.token()))?;
        let open = self.object(BKind::Heights, b)?.ok_or(format!("no heights of brick {}", b.token()))?;
        // (stored on its present tiles: laid back in the box of fine ground its level-9
        // cell's header gives, on which the near ground is drawn, `road_view::near_extent`)
        let BrickParts { mut scene, ground } = brick_parts(&osm, &open)?;
        let head = self.head_of_cell(b)?;
        scene.grid.fine = world::placed(&ground, &head.grid.fine).unwrap_or(ground);
        if let Some(c) = world::placed(&scene.cover.cells, &head.cover.cells) {
            scene.cover.cells = c;
        }
        let look = crate::scenery_view::Look::from_bytes(osm.get(LOOK).ok_or(format!("brick {}: no look", b.token()))?)?;
        let parked = park_of(osm.get(PARK).unwrap_or_default())?;
        let placed = crate::lot_brick::read(|t| osm.get(t).map(|b| b.to_vec())).map_err(|e| format!("brick {}: {e}", b.token()))?.map(Arc::new);
        let f = Arc::new(Full { scene, look, parked, placed });
        let mut held = self.full.lock().unwrap();
        held.retain(|(c, _)| *c != b);
        held.push((b, f.clone()));
        if held.len() > FULL_HELD {
            held.remove(0);
        }
        Ok(f)
    }

    /// The far field, its land cover and the water cells with their list of waters round box
    /// `b` (the level-11 cells meeting it put together, `bricks::put_together`: on the
    /// frame's grids, zero elsewhere; the waters numbered by `lakes_numbered`); none where
    /// no level-11 cell meets it (a far view beyond every far field).
    fn coarse_grids(&self, b: [f64; 4]) -> Result<Option<Coarse>, String> {
        let (mut far, mut cover, mut water) = (Vec::new(), Vec::new(), Vec::new());
        for c in self.frame.cells_in(b, MID_LEVEL, 1000.0) {
            let (Some(osm), Some(open)) = (self.coarse(BKind::Coarse, c)?, self.coarse(BKind::CoarseHeights, c)?) else { continue };
            let sec = |o: &Object, t: &[u8; 4]| o.get(t).ok_or(format!("coarse cell {}: no {}", c.token(), String::from_utf8_lossy(t))).and_then(Crop::from_bytes);
            let (fc, fm) = (sec(&osm, FCRV)?, sec(&open, FHGT)?);
            far.push(fc.zip(&fm, |c, m| if c == bricks::NONE_Q || m == bricks::NONE_Q { c } else { c.wrapping_add(m) })?);
            cover.push(sec(&osm, CFAR)?);
            water.push(sec(&osm, WATR)?);
        }
        Ok(match (bricks::put_together(&far, bricks::from_cm)?, bricks::put_together(&cover, bricks::from_whole)?, lakes_numbered(&water)?) {
            (Some(far), Some(cover), Some((waters, water))) => Some(Coarse { far, cover, water, waters }),
            _ => None,
        })
    }

    /// The panorama round box `b` (the level-9 cells meeting it).
    fn panorama(&self, b: [f64; 4]) -> Result<Dense, String> {
        let mut all = Vec::new();
        for c in self.frame.cells_in(b, FAR_LEVEL, 4000.0) {
            let (Some(osm), Some(open)) = (self.coarse(BKind::Coarse, c)?, self.coarse(BKind::CoarseHeights, c)?) else { continue };
            let sec = |o: &Object, t: &[u8; 4]| o.get(t).ok_or(format!("coarse cell {}: no {}", c.token(), String::from_utf8_lossy(t))).and_then(Crop::from_bytes);
            all.push(sec(&osm, PCRV)?.zip(&sec(&open, PHGT)?, |c, m| if c == bricks::NONE_Q || m == bricks::NONE_Q { c } else { c.wrapping_add(m) })?);
        }
        Ok(bricks::put_together(&all, bricks::from_dm)?.unwrap_or_default())
    }

    /// The scene of felt tile `c`, from its brick and the coarse cells round
    /// it: the brick's cut, its ground (heights plus carving), the far field, its cover and
    /// the water kept round the cell as `world::cut` keeps them.
    pub fn tile_scene(&self, c: Cell) -> Result<Scene, String> {
        let full = self.full(c.parent(BRICK_LEVEL))?;
        let mut scene = world::recut(&full.scene, c, world::MARGIN);
        let bb = self.frame.bbox(c);
        let m = world::MARGIN;
        scene.world.parked = full.scene.world.parked.iter().filter(|p| p.c[0] >= bb[0] - m && p.c[0] <= bb[1] + m && p.c[1] >= bb[2] - m && p.c[1] <= bb[3] + m).cloned().collect();
        let (g, gw) = world::tile_boxes(&self.frame, c);
        let k = self.coarse_grids(world::grow(gw, 3.0 * 16.0))?.ok_or("no coarse cell round a brick")?;
        scene.grid.far = world::mask_dense(&k.far, g);
        scene.cover.far = world::mask_dense(&k.cover, g);
        scene.water = world::mask_dense(&k.water, gw);
        scene.waters = k.waters;
        Ok(scene)
    }

    /// The felt tile of `c` for the game, its chunks listed by identity.
    pub fn tile(&self, c: Cell) -> Result<world::Tile, String> {
        let mut scene = self.tile_scene(c)?;
        let id = self.identity(c);
        scene.world.kids = (0..16u64).flat_map(|k| [identity(id, 2 * k + 1), identity(id, 2 * k + 2)]).collect();
        let terrain = SceneTerrain::new(&scene);
        Ok(world::Tile { cell: c, scene, terrain })
    }

    /// The level-15 pictures of brick `c` at `low` or full geometry, built from its scene
    /// with the split chunk builder: every 250 m square chunk meeting the brick, the pieces
    /// of its own level-15 cells merged in the bake's order (row by row), skirts added.
    /// The last `CHUNKS_HELD` built are kept.
    pub fn chunks(&self, c: Cell, low: bool) -> Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String> {
        self.cells(c, low, CHUNK_LEVEL)
    }

    /// `chunks`, cut in cells of `level`.
    fn cells(&self, c: Cell, low: bool, level: u8) -> Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String> {
        let slot = {
            let mut held = self.chunks.lock().unwrap();
            match held.iter().find(|(k, _)| *k == (c, low, level)) {
                Some((_, s)) => s.clone(),
                None => {
                    let s: Arc<OnceLock<_>> = Arc::default();
                    held.push(((c, low, level), s.clone()));
                    if held.len() > CHUNKS_HELD {
                        held.remove(0);
                    }
                    s
                }
            }
        };
        if slot.get().is_none() {
            // (another thread may be at this tile already: its squares are shared out first)
            match self.drawn(c.parent(BRICK_LEVEL)) {
                Ok(d) => self.drawing(&d, c, || d.help(&self.frame, self.face, c, low, level, || slot.get().is_some())),
                Err(e) => {
                    self.chunks.lock().unwrap().retain(|h| !Arc::ptr_eq(&h.1, &slot));
                    return Err(e);
                }
            }
        }
        let out = slot.get_or_init(|| self.build_cells(c, low, level).map(Arc::new)).clone();
        // (a failure is not kept: asked again, it is tried again)
        if out.is_err() {
            self.chunks.lock().unwrap().retain(|h| !Arc::ptr_eq(&h.1, &slot));
        }
        out
    }

    pub fn build_chunks(&self, c: Cell, low: bool) -> Result<BTreeMap<(u32, u32), MeshObject>, String> {
        self.build_cells(c, low, CHUNK_LEVEL)
    }

    /// Runs `draw` as felt tile `c` of the brick `d` is drawn: from the brick's origin
    /// (one for all its tiles, so a square built for one serves its neighbours), with the
    /// brick's look.
    fn drawing<R>(&self, d: &Drawn, c: Cell, draw: impl FnOnce() -> R) -> R {
        crate::meshes::with_origin(world_bake::build_origin(&self.frame, c), || crate::scenery_view::with_look(Some(d.look.clone()), draw))
    }

    fn build_cells(&self, c: Cell, low: bool, level: u8) -> Result<BTreeMap<(u32, u32), MeshObject>, String> {
        let d = self.drawn(c.parent(BRICK_LEVEL))?;
        Ok(self.drawing(&d, c, || d.pictures(&self.frame, self.face, c, low, level)))
    }

    /// Brick `b` made ready to draw, in either detail: its scene with the coarse
    /// grids round it, its physics surface, the drawing's shared part (the last few kept).
    fn drawn(&self, b: Cell) -> Result<Arc<Drawn>, String> {
        let slot = {
            let mut held = self.drawn.lock().unwrap();
            if let Some((_, d)) = held.iter().find(|(c, _)| *c == b) {
                d.clone()
            } else {
                let d: Arc<OnceLock<Result<Arc<Drawn>, String>>> = Arc::default();
                held.push((b, d.clone()));
                if held.len() > DRAWN_HELD {
                    held.remove(0);
                }
                d
            }
        };
        let out = slot.get_or_init(|| {
            let full = self.full(b)?;
            let mut scene = full.scene.clone();
            let (g, gw) = world::tile_boxes(&self.frame, b);
            let k = self.coarse_grids(world::grow(gw, 3.0 * 16.0))?.ok_or("no coarse cell round a brick")?;
            scene.grid.far = world::mask_dense(&k.far, g);
            scene.cover.far = world::mask_dense(&k.cover, g);
            scene.water = world::mask_dense(&k.water, gw);
            scene.waters = k.waters;
            let terrain = Arc::new(SceneTerrain::new(&scene));
            let road = RoadScene { scene, terrain, path: PathBuf::new(), file: Default::default() };
            // (the parked vehicles as the brick's bake placed them, not placed again)
            crate::parking::preset(&road, full.parked.clone());
            let look = Arc::new(full.look.clone());
            let sh = crate::scenery_view::with_look(Some(look.clone()), || road_view::shared(&road.terrain, &road.scene));
            Ok(Arc::new(Drawn { brick: b, road, sh, look, squares: Mutex::new(HashMap::new()) }))
        })
        .clone();
        if out.is_err() {
            self.drawn.lock().unwrap().retain(|h| !Arc::ptr_eq(&h.1, &slot));
        }
        out
    }

    /// Tile `c` seen from straight above, drawn on `canvas` (the draw groups `keep` says):
    /// its brick's pieces at full geometry, the coarse ground where they leave a gap, the
    /// water over both, and the lot where the brick carries it. From the brick and its margin
    /// alone, so the same whatever else the folder holds.
    pub fn draw_from_above(&self, c: Cell, canvas: &mut m7_scene::topview::Canvas, keep: impl Fn(u8) -> bool) -> Result<(), String> {
        for mut o in self.build_chunks(c, false)?.into_values() {
            let origin = world_bake::build_origin(&self.frame, o.cell);
            let unknown = world_bake::expand(&mut o, origin);
            if unknown > 0 {
                return Err(format!("tile {}: {unknown} records this build cannot draw", c.token()));
            }
            canvas.draw(&o, &keep);
        }
        let d = self.drawn(c.parent(BRICK_LEVEL))?;
        let coarse = self.coarse_road(c, world::grow(self.frame.bbox(c), 3.0 * MID_CELL))?;
        canvas.fill(&world_bake::coarse_ground_of(&coarse, &self.frame, c));
        canvas.draw(&world_bake::waters_of(&d.road, &self.frame, c), |_| true);
        // (the lot is drawn by the game on the exact piece that carries it, not stored)
        let bb = self.frame.bbox(c);
        for p in self.full(c.parent(BRICK_LEVEL))?.placed.iter().flat_map(|p| &p.pieces).map(|(p, _)| p).filter(|p| p.name == crate::lot_brick::LOT) {
            let b = p.at.box_to_frame(p.outline);
            if b[0] < bb[1] && b[1] > bb[0] && b[2] < bb[3] && b[3] > bb[2] {
                canvas.draw(&crate::world::lot_from_above(p, c), |_| true);
            }
        }
        Ok(())
    }

    /// The picture of level-15 cell `c` (an empty object where nothing is drawn).
    pub fn chunk(&self, c: Cell, kind: Kind) -> Result<MeshObject, String> {
        let all = self.chunks(c.parent(TILE_LEVEL), kind == Kind::ChunkLow)?;
        Ok(all.get(&(c.i, c.j)).cloned().unwrap_or_else(|| {
            let bb = self.frame.bbox(c);
            MeshObject { cell: c, kind, reference: [(bb[0] / CHUNK).floor() * CHUNK, 0.0, (bb[2] / CHUNK).floor() * CHUNK], parts: Vec::new(), grids: Vec::new(), calls: Vec::new(), kids: Vec::new() }
        }))
    }

    /// Level-15 cell `c` cut in bricks (`place`): each place of its tree but the whole cell,
    /// with the pictures it is drawn from.
    pub fn cut(&self, c: Cell) -> Result<Vec<(crate::place::Place, Vec<MeshObject>)>, String> {
        let bricks = |low: bool| -> Result<BTreeMap<(u32, u32), Vec<MeshObject>>, String> {
            let all = self.cells(c.parent(TILE_LEVEL), low, CHUNK_LEVEL + crate::place::LEVELS)?;
            let o = c.child(0, 0, crate::place::LEVELS);
            let side = crate::place::SIDE as u32;
            Ok((0..side * side).map(|n| (n % side, n / side)).filter_map(|(i, j)| Some(((i, j), vec![all.get(&(o.i + i, o.j + j))?.clone()]))).collect())
        };
        Ok(crate::place::tree(|levels, i, j| self.frame.bbox(c.child(i, j, levels)), bricks(false)?, bricks(true)?))
    }

    /// The header of the level-9 cell holding `c`, or the folder's first.
    fn head_of_cell(&self, c: Cell) -> Result<Scene, String> {
        let nine = if c.level > FAR_LEVEL { c.parent(FAR_LEVEL) } else { c };
        match self.coarse(BKind::Coarse, nine)? {
            Some(o) => Scene::from_bytes(o.get(HEAD).ok_or(format!("level-9 cell {} without its header", nine.token()))?),
            None => Ok(self.head.clone()),
        }
    }

    /// A coarse scene of distant cell `c` round box `b` for the distant views: its header,
    /// the far field, its cover, the water and the panorama there.
    fn coarse_road(&self, c: Cell, b: [f64; 4]) -> Result<RoadScene, String> {
        let mut scene = self.head_of_cell(c)?;
        // (the routes' outline is for finding a place along them, not a road to draw)
        (scene.roads, scene.world.roads) = Default::default();
        // (beyond the far field: the panorama alone)
        let k = self.coarse_grids(b)?.unwrap_or_default();
        scene.grid.far = k.far;
        scene.cover.far = k.cover;
        scene.water = k.water;
        scene.waters = k.waters;
        scene.panorama = self.panorama(b)?;
        let terrain = Arc::new(SceneTerrain::new(&scene));
        Ok(RoadScene { scene, terrain, path: PathBuf::new(), file: Default::default() })
    }

    /// The middle (level 11) or far (level 9) view of `c`, built from the coarse cells
    /// (`world_bake::distant_object`): its ground
    /// from the 16 m far field and the panorama, its children listed by identity.
    pub fn distant(&self, c: Cell) -> Result<MeshObject, String> {
        let (kind, cell, patch, kid) = if c.level == MID_LEVEL { (Kind::Mid, MID_CELL, CHUNK_LEVEL, TILE_LEVEL) } else { (Kind::Far, FAR_CELL, MID_LEVEL, MID_LEVEL) };
        let road = self.coarse_road(c, world::grow(self.frame.bbox(c), 3.0 * cell))?;
        let land = world_bake::Land { road: &road, cell, gaps: true };
        let lakes = (kind == Kind::Far).then(|| world_bake::lakes_from(&road, world_bake::build_origin(&self.frame, c)));
        let kids = c.children(kid - c.level).map(|k| self.identity(k)).collect();
        Ok(world_bake::distant_object(&land, &self.frame, c, kind, patch, lakes.as_ref(), kids))
    }

    /// The level-11 cells of the folder's bricks (where its 2 m ground is).
    pub fn brick_cells(&self) -> std::collections::HashSet<u64> {
        self.rows.keys().filter(|k| k.1 == BKind::Brick).map(|k| k.0).collect()
    }

    /// The level-9 cells listed, with their identities (the directory's children).
    pub fn far_cells(&self) -> Vec<(Cell, u64)> {
        let mut v: Vec<(Cell, u64)> = self.rows.keys().filter(|(_, k)| *k == BKind::Coarse).filter_map(|(id, _)| Cell::from_id(*id)).filter(|c| c.level == FAR_LEVEL).map(|c| (c, self.identity(c))).collect();
        v.sort();
        v
    }

    /// A directory scene for `World`: the places of every level-9 header, each with a
    /// start also listed as a start (kind "start", named by the place: the globe's jump
    /// points), the routes' outlines, the credits of all, the frame, the first start (by name) as the folder's,
    /// its far cells listed by identity.
    pub fn directory(&self) -> Arc<Scene> {
        self.directory_seas(true).0
    }

    /// The directory, the seas of its headers, and whether every header could be read:
    /// those put together last, unless one could not be read and `again`, when they are
    /// put together anew (its headers read again).
    pub fn directory_seas(&self, again: bool) -> Made {
        let mut dir = self.dir.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = dir.as_ref().filter(|m| m.2 || !again) {
            return m.clone();
        }
        let (d, seas, whole) = self.make_directory();
        let m = (Arc::new(d), seas, whole);
        *dir = Some(m.clone());
        m
    }

    /// The region's directories for `World`, one per level-5 cell its far cells lie in:
    /// `directory` for the cell of its start first, then the same with its cell and its far
    /// cells for each of the others. (A region that reaches past its start's level-5 cell,
    /// such as the Busa's with the lot's platform in cell 477c, has its far objects
    /// listed there too, so its ground there is read.)
    pub fn directories(&self) -> Vec<Scene> {
        let d = self.directory();
        let ids: HashMap<Cell, u64> = self.far_cells().into_iter().collect();
        let home = d.world.tile.as_ref().map(|t| Cell { face: t.face, level: t.level, i: t.i, j: t.j });
        let mut cells: Vec<Cell> = ids.keys().map(|c| c.parent(world_bake::DIR_LEVEL)).collect();
        cells.sort();
        cells.dedup();
        let mut out = vec![(*d).clone()];
        for c in cells.into_iter().filter(|&c| Some(c) != home) {
            let mut o = (*d).clone();
            o.world.tile = Some(m7_scene::format::TileRec { face: c.face, level: c.level, i: c.i, j: c.j, area: String::new(), margin: 0.0, bake: 0 });
            o.world.kids = c.children(FAR_LEVEL - c.level).map(|k| ids.get(&k).copied().unwrap_or(0)).collect();
            out.push(o);
        }
        out
    }

    /// The start at the first place G stops at in the region's lists (x, z, yaw): where a
    /// region whose headers name no start begins (one without roads: the platform's).
    fn first_stop(&self) -> Option<[f64; 3]> {
        let p = self.places.iter().flat_map(|(_, l)| l.places(&[])).find(|p| p.stop)?;
        let to_local = |la: f64, lo: f64| self.frame.local_of(m7_scene::s2cell::xyz_of_latlon(la, lo));
        let q = to_local(p.at[0], p.at[1]);
        let yaw = p.heading_deg.map_or(0.0, |deg| crate::challenge_file::bearing_yaw(&to_local, p.at[0], p.at[1], deg));
        Some([q[0], q[1], yaw])
    }

    /// The directory, the seas, and whether every header could be read.
    fn make_directory(&self) -> (Scene, Seas, bool) {
        let mut whole = true;
        let mut seas = Vec::new();
        let mut d = self.head.clone();
        d.places = Vec::new();
        let mut starts: Vec<m7_scene::format::Place> = Vec::new();
        for (c, _) in self.far_cells() {
            let Ok(h) = self.head_of_cell(c) else {
                whole = false;
                continue;
            };
            seas.push((c, h.sea_level));
            for a in h.attribution {
                if !d.attribution.contains(&a) {
                    d.attribution.push(a);
                }
            }
            for (r, p) in h.roads.into_iter().zip(h.world.roads) {
                add_route(&mut d, r, p);
            }
            for p in h.places {
                if d.places.iter().any(|q| q.name == p.name && q.p == p.p) {
                    continue;
                }
                if p.start.is_some() {
                    starts.push(m7_scene::format::Place { kind: "start".into(), ..p.clone() });
                }
                d.places.push(p);
            }
        }
        starts.sort_by(|a, b| a.name.cmp(&b.name).then(a.p[0].total_cmp(&b.p[0])).then(a.p[1].total_cmp(&b.p[1])));
        d.start = starts.first().and_then(|p| p.start).or_else(|| self.first_stop()).unwrap_or([0.0; 3]);
        d.places.extend(starts);
        let start = d.start;
        // (its sea, the one of the far cell nearest the start: each level-9 header keeps its
        // own, read where it is, `Seas`)
        d.sea_level = seas.iter().map(|&(c, sea)| (crate::world_store::dist_to(&self.frame, c, [start[0], start[1]]), sea)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(m7_scene::format::NO_SEA, |x| x.1);
        // (where the sky's sun and stars are seen from: the start's latitude and longitude)
        d.origin_latlon = m7_scene::s2cell::latlon_of_xyz(self.frame.xyz(start[0], start[1]));
        let dc = self.frame.cell(start[0], start[1], world_bake::DIR_LEVEL);
        let ids: HashMap<Cell, u64> = self.far_cells().into_iter().collect();
        d.world.tile = Some(m7_scene::format::TileRec { face: dc.face, level: dc.level, i: dc.i, j: dc.j, area: String::new(), margin: 0.0, bake: 0 });
        d.world.kids = dc.children(FAR_LEVEL - dc.level).map(|k| ids.get(&k).copied().unwrap_or(0)).collect();
        (d, seas.into(), whole)
    }
}

/// The level-15 pictures of brick `c` drawn from `road` (a brick's scene, or the whole
/// area), as the bake draws them: every square chunk meeting the brick, the pieces of the
/// brick's own cells merged row by row, skirts added.
#[cfg(test)]
pub(crate) fn brick_pictures(road: &RoadScene, sh: &road_view::Shared, f: &S2Frame, face: u8, c: Cell, low: bool) -> BTreeMap<(u32, u32), MeshObject> {
    let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
    // (from the brick's corner, as the bricks build them: `world_bake::build_origin`)
    crate::meshes::with_origin(world_bake::build_origin(f, c), || road_view::with_low(low, || {
        let bb = f.bbox(c);
        let (i0, i1) = ((bb[0] / CHUNK).floor() as i32, (bb[1] / CHUNK).floor() as i32);
        let (k0, k1) = ((bb[2] / CHUNK).floor() as i32, (bb[3] / CHUNK).floor() as i32);
        let mut pending: world_bake::Pieces = BTreeMap::new();
        for k in k0..=k1 {
            for i in i0..=i1 {
                for (cell, co) in world_bake::chunk_pieces(road, sh, (i, k), f, face, CHUNK_LEVEL) {
                    if (Cell { face, level: CHUNK_LEVEL, i: cell.0, j: cell.1 }).parent(TILE_LEVEL) == c {
                        pending.entry(cell).or_default().merge(co);
                    }
                }
            }
        }
        let mut out = BTreeMap::new();
        for ((i, j), co) in pending {
            if let Some((o, _)) = world_bake::cell_object(f, Cell { face, level: CHUNK_LEVEL, i, j }, kind, co, &road.terrain, sh) {
                out.insert((i, j), o);
            }
        }
        out
    }))
}

/// The object of `kind` of `c` in folder `root`, if `rows` list it (checked against its row).
fn read_listed(root: &Path, rows: &HashMap<(u64, BKind), u64>, kind: BKind, c: Cell) -> Result<Option<Object>, String> {
    let Some(&sum) = rows.get(&(c.id(), kind)) else { return Ok(None) };
    let rel = bricks::path(kind, c, sum);
    let b = crate::world_store::read_object(root, &rel)?;
    let o = Object::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
    if Object::checksum(&b) != sum || o.cell != c || o.kind != kind {
        return Err(format!("{rel}: not the object listed"));
    }
    Ok(Some(o))
}

// ---- Checks ------------------------------------------------------------------------------

/// A felt tile's scene with what tells its bake apart left out (names, area, bake, the
/// children's checksums, the origin): what a brick reads back to.
#[cfg(test)]
fn normalised(mut s: Scene) -> Scene {
    // (the grids on the nodes that hold data alone: a brick's grids are in their own
    // windows, a tile's cut from the scene in its scene's grid's geometry)
    let trimmed = |d: &Dense| -> Dense {
        let has = |i: usize, k: usize| d.h[k * d.nx + i] != 0.0 && !d.h[k * d.nx + i].is_nan();
        let is: Vec<usize> = (0..d.nx).filter(|&i| (0..d.nz).any(|k| has(i, k))).collect();
        let ks: Vec<usize> = (0..d.nz).filter(|&k| (0..d.nx).any(|i| has(i, k))).collect();
        let (Some(&i0), Some(&i1), Some(&k0), Some(&k1)) = (is.first(), is.last(), ks.first(), ks.last()) else { return Dense::default() };
        let (nx, nz) = (i1 - i0 + 1, k1 - k0 + 1);
        let h = (0..nx * nz).map(|j| d.h[(k0 + j / nx) * d.nx + i0 + j % nx]).map(|v| if v.is_nan() { 0.0 } else { v }).collect();
        Dense { x0: d.x0 + i0 as f64 * d.cell, z0: d.z0 + k0 as f64 * d.cell, cell: d.cell, nx, nz, h }
    };
    s.grid.fine = world::rebased(&s.grid.fine);
    s.cover.cells = world::rebased(&s.cover.cells);
    s.grid.far = trimmed(&s.grid.far);
    s.cover.far = trimmed(&s.cover.far);
    // (the water cells by their lake's level: a brick's scene numbers its waters itself)
    let by_level = |d: &Dense, w: &[m7_scene::format::Water]| Dense { h: d.h.iter().map(|&v| lake_level(lake_q(v, w)).unwrap_or(if v.is_nan() { f32::NAN } else { 0.0 })).collect(), ..d.clone() };
    s.water = trimmed(&by_level(&s.water, &s.waters));
    s.waters = Vec::new();
    s.name = String::new();
    // (nothing of the scene as a whole in a brick: no title or start; its signs name the
    // places by the brick's own list, `scenery_view::Look::places`, and its no-exit signs
    // no street)
    s.title = String::new();
    s.start = [0.0; 3];
    for p in s.props.iter_mut().filter(|p| {
        use m7_scene::format::prop;
        matches!(p.kind, prop::TOWN_IN | prop::TOWN_OUT | prop::NAME_SIGN | prop::NO_EXIT)
    }) {
        p.value = p.value.min(0.0);
    }
    s.origin_utm = [0.0, 0.0];
    s.origin_latlon = [0.0, 0.0];
    s.world.kids.clear();
    if let Some(t) = s.world.tile.as_mut() {
        t.area.clear();
        t.bake = 0;
    }
    s
}

/// Which parts of two tile scenes differ.
#[cfg(test)]
fn what_differs(a: &Scene, b: &Scene) -> String {
    let parts = [
        ("2 m ground", a.grid.fine == b.grid.fine),
        ("far field", a.grid.far == b.grid.far),
        ("4 m cover", a.cover.cells == b.cover.cells),
        ("far cover", a.cover.far == b.cover.far),
        ("water", a.water == b.water),
        ("roads", a.roads == b.roads),
        ("trees", a.trees == b.trees),
        ("buildings", a.buildings == b.buildings),
        ("world record", a.world == b.world),
        ("walls", a.walls == b.walls),
        ("rails", a.rails == b.rails),
        ("barriers", a.barriers == b.barriers),
        ("props", a.props == b.props),
        ("minor roads", a.minor == b.minor),
        ("patches", a.patches == b.patches),
        ("paint", a.paint == b.paint),
        ("structures", a.structures == b.structures),
        ("scenery", a.scenery == b.scenery),
        ("railway", a.railway == b.railway),
        ("islands", a.islands == b.islands),
        ("bridge groups", a.bridge_groups == b.bridge_groups),
    ];
    // (the lists that differ: their lengths and the first entry that does)
    fn first<T: PartialEq + std::fmt::Debug>(a: &[T], b: &[T]) -> String {
        let k = a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        format!(" {}/{} from {k}{}", a.len(), b.len(), a.get(k).zip(b.get(k)).map_or(String::new(), |(x, y)| format!(": {:.200} / {:.200}", format!("{x:?}"), format!("{y:?}"))))
    }
    parts
        .iter()
        .filter(|p| !p.1)
        .map(|p| match p.0 {
            "roads" => format!("roads{}", first(&a.roads, &b.roads)),
            "trees" => format!("trees{}", first(&a.trees, &b.trees)),
            "buildings" => format!("buildings{}", first(&a.buildings, &b.buildings)),
            "walls" => format!("walls{}", first(&a.walls, &b.walls)),
            "rails" => format!("rails{}", first(&a.rails, &b.rails)),
            "barriers" => format!("barriers{}", first(&a.barriers, &b.barriers)),
            "props" => format!("props{}", first(&a.props, &b.props)),
            "world record" => format!("world record (pieces{}, parked{})", first(&a.world.roads, &b.world.roads), first(&a.world.parked, &b.world.parked)),
            n => n.to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The licence written beside each set of scene bricks.
const LICENCES: [(&str, &[u8]); 2] = [
    (bricks::OSM, include_bytes!("../../../packaging/world/v11/LICENCE-osm.txt")),
    (bricks::OPEN, include_bytes!("../../../packaging/world/v11/LICENCE-open.txt")),
];

/// The kinds of object a folder of format v11 holds, named here one by one: a kind that
/// `bricks::Kind` gains for another format is refused in it.
const KINDS: [bricks::Kind; 4] = [bricks::Kind::Brick, bricks::Kind::Heights, bricks::Kind::Coarse, bricks::Kind::CoarseHeights];

/// Whether format v11 has a file of the name `rel` (under the format's folder, with `/`).
fn is_of_v11(rel: &str) -> bool {
    let in_osm = rel.strip_prefix(bricks::OSM).and_then(|r| r.strip_prefix('/'));
    let of_a_cell = |r: &str| {
        let c = r.split_once('/').and_then(|(_, n)| n.split_once('.')).and_then(|(t, _)| Cell::from_token(t)).filter(|c| c.level == bricks::LIST_LEVEL);
        c.is_some_and(|c| rel == List::path(c) || rel == m7_scene::places::List::path(c) || r == TopList::path(c))
    };
    rel == bricks::INDEX
        || LICENCES.iter().any(|(set, _)| rel.strip_prefix(set) == Some("/LICENCE.txt"))
        || bricks::parse_path(rel).is_some_and(|(k, ..)| KINDS.contains(&k))
        || in_osm.is_some_and(|r| TopPicture::parse_path(r).is_some() || of_a_cell(r))
}

/// Every file under `root`, by its name under it (with `/`), sorted. The system's own files,
/// whose names begin with a dot, are passed over.
fn files_under(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, under: &str, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let rel = format!("{under}{name}");
            if e.path().is_dir() { walk(&e.path(), &format!("{rel}/"), out) } else { out.push(rel) }
        }
    }
    let mut v = Vec::new();
    walk(root, "", &mut v);
    v.sort();
    v
}

/// `--check-bricks DIR`: what `DIR`'s index names is whole. Every list reads, every object a
/// list names is there under its own checksum, kind and cell, each brick has its measured
/// ground, the places read, both licences are there as this version writes them, no list lies there that the index does
/// not name, and no file or object that format v11 does not have. Where the globe's pictures are baked (`5/<token>.top.m7l`), they are of these
/// bricks, and every picture listed is there, whole. Every fault is named.
pub fn check_whole(dir: &str) -> Result<String, String> {
    let root = crate::world_fetch::version_root(Path::new(dir));
    let read = |rel: &str| std::fs::read(root.join(rel)).map_err(|e| format!("{rel}: {e}"));
    let cells = read(bricks::INDEX).and_then(|b| bricks::index_of(&b)).map_err(|e| format!("{}: {e}", root.display()))?;
    let (mut faults, mut rows, mut named) = (Vec::new(), Vec::new(), BTreeSet::new());
    let (mut pictures, mut picture_bytes) = (0, 0);
    for (set, text) in LICENCES {
        let fault = || Err(format!("{set}/LICENCE.txt: not this version's text (packaging/world/v11/LICENCE-{set}.txt)"));
        faults.extend(read(&format!("{set}/LICENCE.txt")).and_then(|b| if b == text { Ok(()) } else { fault() }).err());
    }
    for c in &cells {
        let places = m7_scene::places::List::path(*c);
        if root.join(&places).is_file() {
            faults.extend(read(&places).and_then(|b| m7_scene::places::List::from_bytes(&b).map_err(|e| format!("{places}: {e}"))).err());
        }
        let tops = format!("{}/{}", bricks::OSM, TopList::path(*c));
        if root.join(&tops).is_file() {
            match read(&tops).and_then(|b| TopList::from_bytes(&b).map_err(|e| format!("{tops}: {e}"))) {
                Ok(l) if l.cell == *c => {
                    if read(&List::path(*c)).is_ok_and(|b| !l.is_of(&b)) {
                        faults.push(format!("{tops}: pictures of other bricks than the list's: draw them again (7m --bake-top)"));
                    }
                    for (cell, sum) in l.pictures {
                        let rel = format!("{}/{}", bricks::OSM, TopPicture::path(cell, sum));
                        let one = read(&rel).and_then(|b| {
                            picture_bytes += b.len();
                            let p = TopPicture::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
                            let same = TopPicture::checksum(&b) == sum && p.cell == cell && l.made.is_none_or(|(m, _)| m.size == p.size);
                            same.then_some(()).ok_or(format!("{rel}: another picture's bytes"))
                        });
                        faults.extend(one.err());
                        pictures += 1;
                    }
                }
                Ok(_) => faults.push(format!("{tops}: another cell's list")),
                Err(e) => faults.push(e),
            }
        }
        match read(&List::path(*c)).and_then(|b| List::from_bytes(&b)) {
            Ok(l) if l.rows.iter().any(|r| !KINDS.contains(&r.kind)) => {
                let r = l.rows.iter().find(|r| !KINDS.contains(&r.kind)).unwrap();
                faults.push(format!("{}: names {}, which format {} does not have: another format's list", List::path(*c), r.path(), bricks::FOLDER));
            }
            Ok(l) if l.rows.iter().all(|r| r.cell().parent(bricks::LIST_LEVEL) == *c) => rows.extend(l.rows),
            Ok(_) => faults.push(format!("{}: a row of another cell", List::path(*c))),
            Err(e) => faults.push(format!("{}: {e}", c.token())),
        }
    }
    // (a list the index does not name is never read, nor the places and pictures of its cell:
    // its bricks would be lost unsaid)
    let on_disk = std::fs::read_dir(root.join(bricks::OSM).join(bricks::LIST_LEVEL.to_string())).into_iter().flatten().flatten();
    let named_of = |n: &str| [".list", ".places", ".top.m7l"].iter().find_map(|k| Cell::from_token(n.strip_suffix(k)?));
    let lost = on_disk.map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| named_of(n).is_some_and(|c| !cells.contains(&c)));
    faults.extend(lost.map(|n| format!("{}/{}/{n}: not named by {}", bricks::OSM, bricks::LIST_LEVEL, bricks::INDEX)));
    faults.extend(files_under(&root).into_iter().filter(|f| !is_of_v11(f)).map(|f| format!("{f}: not a file of format {}; another format's files go in a folder of their own", bricks::FOLDER)));
    let mut bytes = 0;
    for r in &rows {
        let one = read(&r.path()).and_then(|b| {
            bytes += b.len();
            let o = bricks::Object::from_bytes(&b).map_err(|e| format!("{}: {e}", r.path()))?;
            match bricks::Object::checksum(&b) == r.sum && o.kind == r.kind && o.cell == r.cell() {
                true => Ok(()),
                false => Err(format!("{}: another object's bytes", r.path())),
            }
        });
        faults.extend(one.err());
        named.insert((r.id, r.kind));
    }
    for (map, ground) in [(bricks::Kind::Brick, bricks::Kind::Heights), (bricks::Kind::Coarse, bricks::Kind::CoarseHeights)] {
        faults.extend(rows.iter().filter(|r| r.kind == map && !named.contains(&(r.id, ground))).map(|r| format!("{}: no measured ground beside it", r.path())));
    }
    if rows.is_empty() {
        faults.push("no brick listed".into());
    }
    let count = |k| rows.iter().filter(|r| r.kind == k).count();
    match faults.is_empty() {
        true => Ok(format!("{}: {} bricks and {} coarse cells in {} lists, {} objects whole, {:.1} MB; {pictures} pictures from above, {:.1} MB", root.display(), count(bricks::Kind::Brick), count(bricks::Kind::Coarse), cells.len(), rows.len(), bytes as f64 / 1e6, picture_bytes as f64 / 1e6)),
        false => Err(format!("{}: {} faults:\n  {}", root.display(), faults.len(), faults.join("\n  "))),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The coast road baked in the world frame with its ground as measured, if at hand
    /// (`$M7_SCENES/tusa-cefalu.m7scene` and `.heights`).
    pub(super) fn area() -> Option<(RoadScene, Scene, S2Frame, u8)> {
        let dir = std::env::var("M7_SCENES").ok()?;
        let file = Path::new(&dir).join("tusa-cefalu.m7scene");
        let heights = Scene::load(&file.with_extension("heights")).ok()?;
        let (road, f, face) = world_bake::load_area(&file).ok()?;
        Some((road, heights, f, face))
    }

    /// Bricks baked alone (`m7-bake --bricks`, cut into `$M7_BRICKS_FEW/v11`) have the bytes of
    /// the same bricks of the whole scene's bake (`$M7_BRICKS_WHOLE/v11`), map and heights. A
    /// brick that differs is named with the sections and the things that do.
    #[test]
    #[ignore = "needs two bakes of one scene: M7_BRICKS_FEW, M7_BRICKS_WHOLE"]
    fn chosen_bricks_are_the_whole_scenes() {
        let at = |v: &str| Bricks::open_uncached(&Path::new(&std::env::var(v).expect(v)).join(bricks::FOLDER)).unwrap();
        let (few, whole) = (at("M7_BRICKS_FEW"), at("M7_BRICKS_WHOLE"));
        assert!(few.rows.keys().filter(|r| r.1 == BKind::Brick).count() < whole.rows.keys().filter(|r| r.1 == BKind::Brick).count(), "M7_BRICKS_FEW holds a whole scene");
        let mut off = Vec::new();
        let mut n = 0;
        for &(id, kind) in few.rows.keys().filter(|r| matches!(r.1, BKind::Brick | BKind::Heights)) {
            n += 1;
            let c = Cell::from_id(id).unwrap();
            let (a, b) = (few.object(kind, c).unwrap().unwrap(), whole.object(kind, c).unwrap());
            let Some(b) = b else {
                off.push(format!("{} {:?}: not in the whole bake", c.token(), kind));
                continue;
            };
            if a.to_bytes() != b.to_bytes() {
                let tags: Vec<_> = a.sections.iter().zip(&b.sections).filter(|(p, q)| p != q).map(|(p, _)| String::from_utf8_lossy(&p.0).into_owned()).collect();
                let why = match (a.get(SCEN).map(Scene::from_bytes), b.get(SCEN).map(Scene::from_bytes)) {
                    (Some(Ok(p)), Some(Ok(q))) => what_differs(&p, &q),
                    _ => String::new(),
                };
                off.push(format!("{} {:?}: sections {tags:?} ({why})", c.token(), kind));
            }
        }
        eprintln!("{n} objects compared");
        assert!(n > 0 && off.is_empty(), "{} of {n} differ:\n{}", off.len(), off.join("\n"));
    }

    /// The parked vehicles every brick of a scene places from its own cut are the ones the
    /// scene places in one pass, kind, colour and place (each choice looks less than the 32 m
    /// a brick sees past its cell, `BRICK_MARGIN`). Prints both counts and every
    /// vehicle only one of them has, with its distance from the nearest brick's edge.
    #[test]
    fn vehicles_brick_by_brick_are_the_scenes() {
        for id in [crate::scene::SceneId::TusaCefalu, crate::scene::SceneId::Busa] {
            let Ok(road) = crate::scene::road(id) else {
                eprintln!("{} not baked: skipped", id.key());
                continue;
            };
            let f = world::s2frame(&road.scene).expect("a scene in its bricks' frame");
            let keys = world::road_keys(&road.scene);
            let whole = crate::parking::for_road(&road);
            let cells = brick_cells(&road, &f);
            let apart: Vec<crate::parking::Parked> = cells.iter().flat_map(|&c| brick_cut(&road, &keys, &f, c).2).collect();
            let same = |a: &crate::parking::Parked, b: &crate::parking::Parked| {
                a.kind == b.kind && a.colour == b.colour && (a.c[0] - b.c[0]).hypot(a.c[1] - b.c[1]) < 0.01 && (a.yaw - b.yaw).abs() < 1e-3
            };
            // How far a place lies from the next brick (to 1 m, up to 100 m).
            let edge = |p: [f64; 2]| {
                let c = f.cell(p[0], p[1], BRICK_LEVEL);
                (1..100).find(|&r| (0..16).any(|k| {
                    let (s, q) = (k as f64 * std::f64::consts::TAU / 16.0).sin_cos();
                    f.cell(p[0] + r as f64 * q, p[1] + r as f64 * s, BRICK_LEVEL) != c
                }))
            };
            let near = whole.iter().filter(|p| edge(p.c).is_some_and(|r| r <= 32)).count();
            let mut odd = 0;
            for (what, a, b) in [("only in the scene", &whole[..], &apart[..]), ("only in its brick", &apart[..], &whole[..])] {
                for p in a.iter().filter(|p| !b.iter().any(|q| same(p, q))) {
                    odd += 1;
                    println!("{}: {what}: {} colour {} at {:.2},{:.2} heading {:.4}, {:?} m from an edge", id.key(), p.kind.name(), p.colour, p.c[0], p.c[1], p.yaw, edge(p.c));
                }
            }
            println!("{}: {} vehicles in one pass, {} by {} bricks; {near} within 32 m of an edge; {odd} differ", id.key(), whole.len(), apart.len(), cells.len());
            assert!(odd == 0, "{}: {odd} of {} vehicles differ", id.key(), whole.len());
        }
    }

    pub(crate) fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-bricks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn rows(root: &Path) -> BTreeMap<(u64, BKind), u64> {
        Bricks::open_uncached(root).unwrap().rows.into_iter().collect()
    }

    /// Ground of the made-up areas below, the same function of the frame's (x, z) in every
    /// area [m].
    pub(crate) fn made_up_height(x: f64, z: f64) -> f64 {
        120.0 + 0.004 * x + 0.003 * z + 3.0 * (x / 97.0).sin() * (z / 131.0).cos()
    }

    /// A made-up world area of `size` metres square round `at` in the frame of `t` (a
    /// level-5 cell's), laid out as `m7-bake --scene` lays one out (grids from whole
    /// multiples of `world::GRID_ANCHOR`): ground, far field, cover, panorama, with `trees`
    /// one every 500 m of the frame, and a road along the line through `road.0` in
    /// direction `road.1`, `road.2` metres either side of it at most (a sample every 2 m
    /// of the line, where the area holds it). With
    /// its ground as measured (the same: nothing carved).
    pub(crate) fn made_up_area(t: m7_scene::geo::Tangent, at: [f64; 2], size: f64, trees: bool, road: ([f64; 2], [f64; 2], f64)) -> (RoadScene, Scene, S2Frame) {
        made_up_area_moved(t, at, size, trees, road, [0.0, 0.0])
    }

    /// `made_up_area` with its ground's shape moved by `by` [m] (the same ground at another
    /// place of the frame).
    pub(crate) fn made_up_area_moved(t: m7_scene::geo::Tangent, at: [f64; 2], size: f64, trees: bool, road: ([f64; 2], [f64; 2], f64), by: [f64; 2]) -> (RoadScene, Scene, S2Frame) {
        let made_up_height = |x: f64, z: f64| made_up_height(x - by[0], z - by[1]);
        use m7_scene::format::{CoverGrid, FrameRec, Grid, Road, RoadKind, RoadSample, RoughSpec, Tree, WorldExt};
        let f = S2Frame::of(&t);
        let a = world::GRID_ANCHOR;
        let (x0, z0) = (((at[0] - size / 2.0) / a).floor() * a, ((at[1] - size / 2.0) / a).floor() * a);
        // (whole anchors, at least `size / 2` beyond `at` on every side)
        let size = size + a;
        let hf = |x: f64, z: f64| made_up_height(x, z) as f32;
        let dense = |cell: f64, off: f64, v: &dyn Fn(f64, f64) -> f32| {
            let n = (size / cell) as usize + 1;
            Dense { x0: x0 + off, z0: z0 + off, cell, nx: n, nz: n, h: (0..n * n).map(|k| v(x0 + off + (k % n) as f64 * cell, z0 + off + (k / n) as f64 * cell)).collect() }
        };
        let n = (size / 2.0) as usize + 1;
        let mut grid = Grid::dense(x0, z0, 2.0, n, n, dense(2.0, 0.0, &hf).h);
        grid.far = dense(16.0, 0.0, &hf);
        let n4 = (size / 4.0) as usize;
        let mut cover = CoverGrid::dense(x0, z0, 4.0, n4, n4, vec![3; n4 * n4]);
        cover.far = dense(32.0, 16.0, &|_, _| 3.0);
        let pa = 60.0;
        let (px, pz) = (((x0 - 2000.0) / pa).floor() * pa, ((z0 - 2000.0) / pa).floor() * pa);
        let pn = ((size + 4000.0) / pa) as usize + 2;
        let panorama = Dense { x0: px, z0: pz, cell: pa, nx: pn, nz: pn, h: (0..pn * pn).map(|k| hf(px + (k % pn) as f64 * pa, pz + (k / pn) as f64 * pa)).collect() };
        let mut tr = Vec::new();
        if trees {
            let (i0, i1) = (((x0 + 8.0) / 500.0).ceil() as i64, ((x0 + size - 8.0) / 500.0).floor() as i64);
            let (k0, k1) = (((z0 + 8.0) / 500.0).ceil() as i64, ((z0 + size - 8.0) / 500.0).floor() as i64);
            for k in k0..=k1 {
                for i in i0..=i1 {
                    let (x, z) = (i as f64 * 500.0, k as f64 * 500.0);
                    tr.push(Tree { p: [x as f32, hf(x, z), z as f32], height: 8.0, kind: 0 });
                }
            }
        }
        let (o, d, reach) = road;
        let inside = |p: [f64; 2]| p[0] > x0 + 20.0 && p[0] < x0 + size - 20.0 && p[1] > z0 + 20.0 && p[1] < z0 + size - 20.0;
        let samples: Vec<RoadSample> = (-20_000..20_000)
            .map(|k| (k, [o[0] + 2.0 * k as f64 * d[0], o[1] + 2.0 * k as f64 * d[1]]))
            .filter(|(k, p)| inside(*p) && 2.0 * (*k as f64).abs() <= reach)
            .map(|(k, p)| RoadSample { s: 40_000.0 + 2.0 * k as f64, p, n: [-d[1], d[0]], y: made_up_height(p[0], p[1]), dy: 0.0, hw: [3.5, 3.5], verge: 0.5, crown: 0.0, slope: 0.0, median: 0.0, flags: 0, kerb: [1.5, 1.5], surf: 0 })
            .collect();
        let scene = Scene {
            // (an area is known by its name in the coarse cells it shares; the titles alike)
            name: format!("made-up at {:.0}, {:.0}", at[0], at[1]),
            title: "made-up".into(),
            attribution: Vec::new(),
            notes: Vec::new(),
            drawing: m7_scene::format::DRAWING_TOWN,
            zone: 33,
            origin_utm: [0.0, 0.0],
            origin_latlon: [t.lat0, t.lon0],
            start: [at[0], at[1], 0.0],
            sea_level: m7_scene::format::NO_SEA,
            waters: Vec::new(),
            water: Dense::default(),
            grid,
            cover,
            roads: vec![Road { name: "made-up road".into(), kind: RoadKind::Main, osm: Vec::new(), lanes: 2, oneway: false, samples }],
            rails: Vec::new(),
            barriers: Vec::new(),
            railway: Vec::new(),
            minor: Vec::new(),
            trees: tr,
            structures: Vec::new(),
            patches: Vec::new(),
            islands: Vec::new(),
            paint: Vec::new(),
            buildings: Vec::new(),
            walls: Vec::new(),
            props: Vec::new(),
            scenery: Vec::new(),
            bridge_groups: Vec::new(),
            // (a place of the map at its point: a start where the road passes near it)
            places: vec![m7_scene::format::Place { name: format!("place at {:.0}, {:.0}", at[0], at[1]), kind: "village".into(), s: 0.0, p: at, start: None }],
            panorama,
            rough: RoughSpec::default(),
            world: WorldExt { frame: Some(FrameRec { lat0: t.lat0, lon0: t.lon0, ne: t.ne, nn: t.nn, p0: f.p0, ex: f.ex, ez: f.ez }), ..Default::default() },
        };
        let scene = Scene::from_bytes(&scene.to_bytes()).unwrap();
        let mut heights = world::bare_scene(&scene, "made-up.heights");
        heights.grid = scene.grid.clone();
        heights.panorama = scene.panorama.clone();
        let heights = Scene::from_bytes(&heights.to_bytes()).unwrap();
        let terrain = Arc::new(SceneTerrain::new(&scene));
        (RoadScene { scene, terrain, path: PathBuf::new(), file: Default::default() }, heights, f)
    }

    /// A road with its kerbed pavements drawn about 136 km from the frame's centre (the
    /// pictures measured from their corner, `meshes::with_origin`) lands where the same road
    /// does at the centre, vertex for vertex within half a millimetre, and on its felt
    /// ground as closely: drawn in the world's f32 numbers it would be off by up to 4 mm.
    #[test]
    fn drawn_far_from_the_frame_centre_as_at_it() {
        let t = m7_scene::geo::Tangent::cells(37.98, 14.23);
        // (moved by whole 250 m squares, 256 m blocks and 60 m panorama cells)
        let by = [96_000.0, 96_000.0];
        let near = [1000.0, 700.0];
        let far = [near[0] + by[0], near[1] + by[1]];
        let built = |q: [f64; 2], moved: [f64; 2]| {
            let (road, _, _) = made_up_area_moved(t, q, 1024.0, false, (q, [1.0, 0.0], 1e6), moved);
            let key = ((q[0] / CHUNK).floor() as i32, (q[1] / CHUNK).floor() as i32);
            let o = [key.0 as f64 * CHUNK, key.1 as f64 * CHUNK];
            crate::meshes::with_origin(o, || {
                let sh = road_view::shared(&road.terrain, &road.scene);
                let (x0, z0) = (o[0], o[1]);
                let tiles = road_view::chunk_tiles(&road, &sh, key, road_view::Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]));
                let mut by_layer: BTreeMap<u8, Vec<[f64; 3]>> = BTreeMap::new();
                for ((_, _, layer), b) in tiles.into_layers() {
                    by_layer.entry(layer).or_default().extend(b.pos.iter().map(|p| [p[0] as f64 + o[0] - moved[0], p[1] as f64, p[2] as f64 + o[1] - moved[1]]));
                }
                // (how far the drawn road surface is off the felt one, near the road's line)
                let mut off = 0.0f64;
                for ps in by_layer.values() {
                    for p in ps.iter().filter(|p| (p[2] - (q[1] - moved[1])).abs() < 3.0) {
                        let (x, z) = (p[0] + moved[0], p[2] + moved[1]);
                        off = off.max((p[1] - road.terrain.height_at(x, z)).abs());
                    }
                }
                (by_layer, off)
            })
        };
        let (a, off_a) = built(near, [0.0, 0.0]);
        let (b, off_b) = built(far, by);
        assert!(off_b <= off_a + 5e-4, "drawn road surface off the felt one by {off_b} m far from the centre, {off_a} m at it");
        let mut compared = 0;
        for (layer, pa) in &a {
            let Some(pb) = b.get(layer) else { panic!("layer {layer} drawn at the centre only") };
            assert_eq!(pa.len(), pb.len(), "layer {layer}: {} vertices at the centre, {} far from it", pa.len(), pb.len());
            let worst = pa.iter().zip(pb).map(|(p, q)| (p[0] - q[0]).abs().max((p[2] - q[2]).abs())).fold(0.0, f64::max);
            assert!(worst < 5e-4, "layer {layer}: a vertex {:.2} mm from the centre's", worst * 1000.0);
            compared += pa.len();
        }
        assert!(compared > 1000, "{compared} vertices");
    }

    /// `area` with lakes and a sea: `waters`, and the squares [x0, x1, z0, z1] each (its
    /// number, 1 + its index) covers in the water cells (on the panorama's nodes).
    fn with_lakes(area: &RoadScene, waters: Vec<m7_scene::format::Water>, squares: &[(usize, [f64; 4])], sea: f64) -> RoadScene {
        let mut scene = area.scene.clone();
        let p = &scene.panorama;
        let mut water = Dense { h: vec![0.0; p.nx * p.nz], ..p.clone() };
        for k in 0..p.nz {
            for i in 0..p.nx {
                let (x, z) = (p.x0 + i as f64 * p.cell, p.z0 + k as f64 * p.cell);
                if let Some((id, _)) = squares.iter().find(|(_, b)| world::inside(b, x, z)) {
                    water.h[k * p.nx + i] = *id as f32;
                }
            }
        }
        scene.water = water;
        scene.waters = waters;
        scene.sea_level = sea;
        let scene = Scene::from_bytes(&scene.to_bytes()).unwrap();
        let terrain = Arc::new(SceneTerrain::new(&scene));
        RoadScene { scene, terrain, path: PathBuf::new(), file: Default::default() }
    }

    /// The border report on the coast road: baked as two overlapping halves (west, then
    /// east, from the same scene), and baked whole then patched over the start's brick from
    /// an edited copy (ground and roads up to 25 cm higher round the brick's centre, fading
    /// out 3 km away, the roads there up to 30 cm aside), as an edit from refined data
    /// would be. Prints each bake's report.
    #[test]
    #[ignore = "needs tusa-cefalu.m7scene and .heights in $M7_SCENES; takes minutes"]
    fn borders_on_the_coast_road_measured() {
        let (road, heights, f, _) = area().expect("tusa-cefalu.m7scene and .heights in $M7_SCENES");
        let show = |name: &str, said: &str| {
            for l in said.lines().filter(|l| l.starts_with("borders") || l.starts_with("  ")) {
                println!("{name}: {l}");
            }
            println!("{name}: {} border-json lines", said.lines().filter(|l| l.starts_with("border-json")).count());
        };
        // Two halves, west then east, overlapping by two bricks.
        let mut cells = brick_cells(&road, &f);
        let centre = |c: &Cell| {
            let b = f.bbox(*c);
            b[0] + b[1]
        };
        cells.sort_by(|a, b| centre(a).total_cmp(&centre(b)));
        let half = cells.len() / 2;
        let (west, east) = (cells[..half + 1].to_vec(), cells[half - 1..].to_vec());
        let h = scratch("halves");
        show("west", &bake_road(&road, &heights, &f, &h, Some(&west)).unwrap());
        show("east", &bake_road(&road, &heights, &f, &h, Some(&east)).unwrap());
        let _ = std::fs::remove_dir_all(&h);
        // Whole, then an edited patch over the start's brick.
        let start = road.scene.start;
        let p = f.cell(start[0], start[1], BRICK_LEVEL);
        let bb = f.bbox(p);
        let mid = [0.5 * (bb[0] + bb[1]), 0.5 * (bb[2] + bb[3])];
        let fade = |x: f64, z: f64| {
            let t = ((3000.0 - (x - mid[0]).hypot(z - mid[1])) / 1500.0).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let a = scratch("patch");
        bake_road(&road, &heights, &f, &a, None).unwrap();
        let mut scene = road.scene.clone();
        let mut hs = heights.clone();
        for l in [&mut scene.grid.fine, &mut hs.grid.fine] {
            let up: Vec<(usize, usize, f32)> = border::nodes(l).map(|(i, k, q)| (i, k, l.get(i, k) + (0.25 * fade(q[0], q[1])) as f32)).collect();
            for (i, k, v) in up {
                l.set(i, k, v);
            }
        }
        for q in scene.roads.iter_mut().flat_map(|r| r.samples.iter_mut()) {
            let w = fade(q.p[0], q.p[1]);
            q.y += 0.25 * w;
            q.p = [q.p[0] + 0.3 * w * q.n[0], q.p[1] + 0.3 * w * q.n[1]];
        }
        let scene = Scene::from_bytes(&scene.to_bytes()).unwrap();
        let terrain = Arc::new(SceneTerrain::new(&scene));
        let edited = RoadScene { scene, terrain, path: road.path.clone(), file: Default::default() };
        show(&format!("patch over {}", p.token()), &bake_road(&edited, &hs, &f, &a, Some(&[p])).unwrap());
        let _ = std::fs::remove_dir_all(&a);
    }

    /// Two scenes baked from two windows of one place's data (`M7_WINDOW_A`, `M7_WINDOW_B`:
    /// scene files with their `.heights` beside them) into one folder (`M7_WINDOW_OUT`,
    /// emptied first): the first whole, then the bricks of the second that meet one of the
    /// first's on a border whose band (the two bricks' ground margins' overlap) lies inside
    /// both windows' ground, or beyond an edge both windows share. Prints the second bake's
    /// border report, each border marked by whether its band lies so ("inside") or not
    /// ("at a window's edge"), and on each inside border the trees and the viaducts and
    /// portals held on one side only. Fails unless every brick of the second 1 km or more
    /// inside both windows (or up to an edge they share, cut alike in both), baked on its own
    /// into a second folder (`M7_WINDOW_OUT` with `-alone` after its name, emptied first), is the first's to the byte: its map and its heights. (The coarse
    /// cells are not compared: they reach past a window's edge.)
    #[test]
    #[ignore = "needs two windows of one scene baked with m7-bake --scene NAME ($M7_WINDOW_A, $M7_WINDOW_B, $M7_WINDOW_OUT)"]
    fn two_windows_measured() {
        let var = |k: &str| PathBuf::from(std::env::var(k).unwrap_or_else(|_| panic!("${k}")));
        let load = |file: PathBuf| {
            let heights = Scene::load(&file.with_extension("heights")).unwrap();
            let (road, f, _) = world_bake::load_area(&file).unwrap();
            (road, heights, f)
        };
        let ((a, ha, fa), (b, hb, fb)) = (load(var("M7_WINDOW_A")), load(var("M7_WINDOW_B")));
        assert_eq!(fa, fb, "the two windows in one frame");
        let (ga, gb) = (a.terrain.grid(), b.terrain.grid());
        let (ea, eb) = ([ga.x0, ga.x_max(), ga.z0, ga.z_max()], [gb.x0, gb.x_max(), gb.z0, gb.z_max()]);
        assert!(ea != eb, "the two windows' ground the same: {ea:?}");
        println!("WINDOW A ground {ea:?}, B ground {eb:?}");
        // (a band inside both grounds on each side, or beyond an edge both share: within a
        // few nodes, the two windows' grids anchored apart; the band's box from its points
        // every 16 m)
        let inside = |c: Cell, n: Cell| {
            let (bc, bn) = (world::grow(fb.bbox(c), BRICK_GROUND_MARGIN), world::grow(fb.bbox(n), BRICK_GROUND_MARGIN));
            let outer = [bc[0].max(bn[0]), bc[1].min(bn[1]), bc[2].max(bn[2]), bc[3].min(bn[3])];
            let mut band = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
            let (mut x, step) = (outer[0], 16.0);
            while x <= outer[1] {
                let mut z = outer[2];
                while z <= outer[3] {
                    if world::near_cell(&fb, c, x, z, BRICK_GROUND_MARGIN) && world::near_cell(&fb, n, x, z, BRICK_GROUND_MARGIN) {
                        band = [band[0].min(x - step), band[1].max(x + step), band[2].min(z - step), band[3].max(z + step)];
                    }
                    z += step;
                }
                x += step;
            }
            (0..4).all(|k| {
                let shared = (ea[k] - eb[k]).abs() <= 4.0 * ga.cell;
                let within = |e: [f64; 4]| if k % 2 == 0 { band[k] >= e[k] } else { band[k] <= e[k] };
                shared || (within(ea) && within(eb))
            })
        };
        let out = var("M7_WINDOW_OUT");
        let _ = std::fs::remove_dir_all(&out);
        bake_road(&a, &ha, &fa, &out, None).unwrap();
        let published = Bricks::open_uncached(&out).unwrap();
        let of_a = |n: &Cell| published.rows.contains_key(&(n.id(), BKind::Brick));
        // (of the second, the bricks whose middle lies beyond the middle of the overlap, on
        // its own side: they replace the first's there, and meet the first's that are left
        // on borders inside the overlap)
        let split = 0.5 * (ea[0].max(eb[0]) + ea[1].min(eb[1]));
        let b_east = eb[0] > ea[0];
        let cells: Vec<Cell> = brick_cells(&b, &fb)
            .into_iter()
            .filter(|&c| {
                let bb = fb.bbox(c);
                (0.5 * (bb[0] + bb[1]) > split) == b_east
            })
            .collect();
        let of_a = |n: &Cell| of_a(n) && !cells.contains(n);
        assert!(cells.iter().any(|&c| c.neighbours().into_iter().flatten().any(|n| of_a(&n) && inside(c, n))), "no brick of B beside one of A with its band inside both windows");
        println!("WINDOW B bricks: {}", cells.iter().map(|c| c.token()).collect::<Vec<_>>().join(" "));
        let said = bake_road(&b, &hb, &fb, &out, Some(&cells)).unwrap();
        // The second's bricks 1 km or more inside both windows (or up to an edge they share)
        // are the first's to the byte. (Baked into a folder of their own: beside the first's
        // they would take their neighbours' parked vehicles from it.)
        let alone = out.with_file_name(format!("{}-alone", out.file_name().unwrap().to_string_lossy()));
        let _ = std::fs::remove_dir_all(&alone);
        bake_road(&b, &hb, &fb, &alone, None).unwrap();
        let after = Bricks::open_uncached(&alone).unwrap();
        let (mut deep, mut apart) = (0, Vec::new());
        for c in brick_cells(&b, &fb) {
            let bb = world::grow(fb.bbox(c), 1000.0);
            let within = |e: [f64; 4], k: usize| if k % 2 == 0 { bb[k] >= e[k] } else { bb[k] <= e[k] };
            if !(0..4).all(|k| (ea[k] - eb[k]).abs() <= 4.0 * ga.cell || (within(ea, k) && within(eb, k))) {
                continue;
            }
            deep += 1;
            for kind in [BKind::Brick, BKind::Heights] {
                let (x, y) = (published.rows.get(&(c.id(), kind)), after.rows.get(&(c.id(), kind)));
                if x != y {
                    apart.push(format!("{} {}", c.token(), kind.name()));
                }
            }
        }
        println!("WINDOW {deep} bricks 1 km or more inside both windows, not the same bytes: {apart:?}");
        let pairs: Vec<(Cell, Cell)> = cells.iter().flat_map(|&c| c.neighbours().into_iter().flatten().filter(|n| of_a(n)).map(move |n| (c, n))).collect();
        for l in said.lines().filter(|l| l.starts_with("borders") || l.starts_with("  ") && l.contains("beside") || l.starts_with("border-json")) {
            let mark = pairs.iter().find(|(c, n)| l.contains(&c.token()) && l.contains(&n.token())).map_or("", |&(c, n)| if inside(c, n) { "[inside] " } else { "[at a window's edge] " });
            println!("WINDOW {mark}{l}");
        }
        // (on each inside border, what differs of the trees and the viaducts and portals: a
        // few of each side's own, by kind and first point)
        let br = Bricks::open_uncached(&out).unwrap();
        let read = |c: Cell| border::held(&br.object(BKind::Brick, c).unwrap().unwrap(), &br.object(BKind::Heights, c).unwrap().unwrap()).unwrap();
        for &(c, n) in pairs.iter().filter(|(c, n)| inside(*c, *n)) {
            let (x, y) = (read(c), read(n));
            let both = |p: [f64; 2]| world::near_cell(&fb, c, p[0], p[1], BRICK_MARGIN) && world::near_cell(&fb, n, p[0], p[1], BRICK_MARGIN);
            let only = |a: &[String], b: &[String]| a.iter().filter(|t| !b.contains(t)).take(6).cloned().collect::<Vec<_>>().join("; ");
            let trees = |s: &border::Held| s.scene.trees.iter().filter(|t| both([t.p[0] as f64, t.p[2] as f64])).map(|t| format!("kind {} at ({:.1}, {:.1}) h {:.1}", t.kind, t.p[0], t.p[2], t.height)).collect::<Vec<_>>();
            let (tx, ty) = (trees(&x), trees(&y));
            println!("WINDOW TREES {} beside {}: {} and {} in the overlap; B only: {}; A only: {}", c.token(), n.token(), tx.len(), ty.len(), only(&tx, &ty), only(&ty, &tx));
            let scenery = |s: &border::Held| {
                s.scene
                    .scenery
                    .iter()
                    .filter(|o| {
                        let pts = || o.pts.iter().map(|p| [p[0], p[2]]);
                        world::meets_cell(&fb, c, pts(), BRICK_MARGIN) && world::meets_cell(&fb, n, pts(), BRICK_MARGIN)
                    })
                    .map(|o| format!("kind {} first ({:.3}, {:.3}, {:.3}) last ({:.3}, {:.3}) {} points, half {:.3} m, height {:.3} m, ends {:?}", o.kind, o.pts[0][0], o.pts[0][1], o.pts[0][2], o.pts[o.pts.len() - 1][0], o.pts[o.pts.len() - 1][2], o.pts.len(), o.half, o.height, o.ends))
                    .collect::<Vec<_>>()
            };
            let (sx, sy) = (scenery(&x), scenery(&y));
            println!("WINDOW SCENERY {} beside {}: {} and {} in the overlap; B only: {}; A only: {}", c.token(), n.token(), sx.len(), sy.len(), only(&sx, &sy), only(&sy, &sx));
        }
        assert!(deep > 0 && apart.is_empty(), "{deep} bricks deep inside both windows, {apart:?} not the same");
    }

    /// `area` with its ground (as built and as measured, `heights`) and its roads `dy` higher.
    fn raised(area: &RoadScene, heights: &Scene, dy: f64) -> (RoadScene, Scene) {
        let mut scene = area.scene.clone();
        scene.grid.fine.map_values(|h| h + dy as f32);
        scene.roads.iter_mut().flat_map(|r| r.samples.iter_mut()).for_each(|q| q.y += dy);
        let mut h = heights.clone();
        h.grid.fine.map_values(|v| v + dy as f32);
        let scene = Scene::from_bytes(&scene.to_bytes()).unwrap();
        let terrain = Arc::new(SceneTerrain::new(&scene));
        (RoadScene { scene, terrain, path: area.path.clone(), file: Default::default() }, h)
    }

    /// Two places under one level-9 cell, far from their level-5 cell's centre, whose ground
    /// lies in bricks of its own (as `two_areas_share_the_frame_and_draw_in_place`).
    pub(crate) fn two_places() -> (m7_scene::geo::Tangent, [f64; 2], [f64; 2]) {
        let ta = m7_scene::geo::Tangent::cells(37.98, 14.23);
        let qa = ta.latlon_to_local(37.98, 14.23);
        let f0 = S2Frame::of(&ta);
        let bricks_round = |q: [f64; 2]| -> std::collections::HashSet<Cell> { (-5..=5).flat_map(|i| (-5..=5).map(move |k| (i, k))).map(|(i, k)| f0.cell(q[0] + 200.0 * i as f64, q[1] + 200.0 * k as f64, BRICK_LEVEL)).collect() };
        let qb = [6144.0, 9216.0]
            .into_iter()
            .flat_map(|r| [[r, 0.0], [-r, 0.0], [0.0, r], [0.0, -r]])
            .map(|d| [qa[0] + d[0], qa[1] + d[1]])
            .find(|q| f0.cell(q[0], q[1], FAR_LEVEL) == f0.cell(qa[0], qa[1], FAR_LEVEL) && bricks_round(*q).is_disjoint(&bricks_round(qa)))
            .expect("a place beside the first under its level-9 cell, in other bricks");
        (ta, qa, qb)
    }

    /// Two scenes with lakes, numbered each in its own list, whose coarse cells meet: baked
    /// in either order the folder holds the same bytes (their data agree where both reach);
    /// each lake has its own level in the felt tiles and the far views on both sides (and
    /// its surface in the far view, in place far from the frame's centre); the header's sea
    /// is the coastal scene's. The first baked again with its lake raised, its ground beyond
    /// moved up and its place moved: its lake, panorama and place are the new ones round
    /// its own ground, the second's as they were.
    #[test]
    fn two_scenes_lakes_meet_in_either_order_and_rebake_in_place() {
        use m7_scene::format::{Water, NO_SEA};
        let (ta, qa, qb) = two_places();
        let f = S2Frame::of(&ta);
        let l = (qb[0] - qa[0]).hypot(qb[1] - qa[1]);
        let d = [(qb[0] - qa[0]) / l, (qb[1] - qa[1]) / l];
        let (a0, ha, _) = made_up_area(ta, qa, 1536.0, false, (qa, d, 1e6));
        let (b0, hb, _) = made_up_area(ta, qb, 1536.0, false, (qa, d, 1e6));
        // (each lake beside its area's fine ground, inside a felt tile's water margin; the
        // same number 1 is another level in the other area)
        let beyond = |r: &RoadScene| {
            let g = r.terrain.grid();
            let x = g.x_max() + 120.0;
            [x, x + 300.0, 0.5 * (g.z0 + g.z_max()) - 150.0, 0.5 * (g.z0 + g.z_max()) + 150.0]
        };
        let (sa, sb) = (beyond(&a0), beyond(&b0));
        let w = |name: &str, level: f64| Water { name: name.into(), level };
        let a = with_lakes(&a0, vec![w("a lake", 150.0)], &[(1, sa)], 0.0);
        let b = with_lakes(&b0, vec![w("a pond", 90.0), w("b lake", 200.0)], &[(2, sb)], NO_SEA);
        let (r1, r2) = (scratch("lakes-ab"), scratch("lakes-ba"));
        bake_road(&a, &ha, &f, &r1, None).unwrap();
        bake_road(&b, &hb, &f, &r1, None).unwrap();
        bake_road(&b, &hb, &f, &r2, None).unwrap();
        bake_road(&a, &ha, &f, &r2, None).unwrap();
        assert_eq!(rows(&r1), rows(&r2), "baked in the other order: other objects");
        let shared = f.cell(qa[0], qa[1], FAR_LEVEL);
        let bricks = Bricks::open_uncached(&r1).unwrap();
        // (one road through both: its outline in the folder is that of both scenes)
        let route = |br: &Bricks| -> Vec<(f64, [f64; 2])> {
            let d = br.directory();
            assert_eq!(d.roads.len(), 1, "one route");
            d.roads[0].samples.iter().map(|q| (q.s, q.p)).collect()
        };
        let mut both: Vec<(f64, [f64; 2])> = [&a, &b].into_iter().flat_map(|r| world::route_outline(&r.scene, |_| true).0).flat_map(|r| r.samples).map(|q| (q.s, q.p)).collect();
        both.sort_by(|a, b| a.0.total_cmp(&b.0));
        both.dedup();
        assert_eq!(route(&bricks), both, "the route's outline out of the folder");
        let centre = |s: [f64; 4]| [0.5 * (s[0] + s[1]), 0.5 * (s[2] + s[3])];
        let (xa, xb) = ([a0.terrain.grid().x_max(), qa[1]], [b0.terrain.grid().x_max(), qb[1]]);
        let level_at = |br: &Bricks, q: [f64; 2]| {
            // (the far view's scene there, and the felt tile at the fine ground's edge beside it)
            let far = br.coarse_road(shared, world::grow([q[0], q[0], q[1], q[1]], 2000.0)).unwrap();
            let x = if (q[0] - xa[0]).hypot(q[1] - xa[1]) < (q[0] - xb[0]).hypot(q[1] - xb[1]) { xa[0] } else { xb[0] };
            let edge = f.cell(x - 50.0, q[1], TILE_LEVEL);
            let tile = SceneTerrain::new(&br.tile_scene(edge).unwrap());
            (far.terrain.water_at(q[0], q[1]), tile.water_at(q[0], q[1]))
        };
        let (ca, cb) = (centre(sa), centre(sb));
        assert_eq!(level_at(&bricks, ca), (Some(150.0), Some(150.0)), "the first area's lake");
        assert_eq!(level_at(&bricks, cb), (Some(200.0), Some(200.0)), "the second area's lake");
        assert_eq!(bricks.head_of_cell(shared).unwrap().sea_level, 0.0, "the coastal scene's sea");
        // (the far view draws each lake where it is, at its level)
        let lakes = |br: &Bricks, s: [f64; 4]| -> Vec<[f64; 3]> {
            let mut out = Vec::new();
            for c in [f.cell(centre(s)[0], centre(s)[1], FAR_LEVEL)] {
                let o = br.distant(c).unwrap();
                for p in o.parts.iter().filter(|p| p.group == world_bake::LAKE_GROUP) {
                    out.extend(p.pos.iter().map(|v| [v[0] as f64 + o.reference[0], v[1] as f64, v[2] as f64 + o.reference[2]]));
                }
            }
            out
        };
        for (s, level) in [(sa, 150.0), (sb, 200.0)] {
            let near: Vec<[f64; 3]> = lakes(&bricks, s).into_iter().filter(|v| (v[1] - level).abs() < 0.01).collect();
            assert!(!near.is_empty(), "no lake at {level} m in the far view");
            let out = near.iter().filter(|v| !world::inside(&world::grow(s, 61.0), v[0], v[2])).count();
            assert_eq!(out, 0, "the lake at {level} m drawn beyond its square: {out} of {} corners", near.len());
        }
        // Rebaked: the first scene's lake raised, its panorama up 5 m, its place moved.
        let mut moved = a.scene.clone();
        moved.waters[0].level = 155.0;
        for v in moved.panorama.h.iter_mut() {
            *v += 5.0;
        }
        moved.places[0].p = [qa[0] + 100.0, qa[1]];
        let moved = Scene::from_bytes(&moved.to_bytes()).unwrap();
        let mut hm = ha.clone();
        hm.panorama = moved.panorama.clone();
        let terrain = Arc::new(SceneTerrain::new(&moved));
        let a2 = RoadScene { scene: moved, terrain, path: PathBuf::new(), file: Default::default() };
        let pano_at = |br: &Bricks, q: [f64; 2]| br.panorama(world::grow([q[0], q[0], q[1], q[1]], 500.0)).unwrap().sample(q[0] + 31.0, q[1] - 17.0);
        let (pa, pb) = (pano_at(&bricks, qa), pano_at(&bricks, qb));
        bake_road(&a2, &hm, &f, &r1, None).unwrap();
        let after = Bricks::open_uncached(&r1).unwrap();
        assert_eq!(route(&after), both, "the route's outline after one scene is baked again");
        assert_eq!(level_at(&after, ca), (Some(155.0), Some(155.0)), "the first area's lake baked again");
        assert_eq!(level_at(&after, cb), (Some(200.0), Some(200.0)), "the second area's lake");
        assert!((pano_at(&after, qa) - pa - 5.0).abs() < 0.11, "the first area's panorama {} m, before {pa} m", pano_at(&after, qa));
        assert_eq!(pano_at(&after, qb), pb, "the second area's panorama");
        let starts: Vec<[f64; 2]> = after.head_of_cell(shared).unwrap().places.iter().filter(|p| p.start.is_some()).map(|p| p.p).collect();
        assert_eq!(starts.len(), 2, "{starts:?}");
        assert!(starts.contains(&[qa[0] + 100.0, qa[1]]) && !starts.contains(&qa) && starts.contains(&qb), "{starts:?}");
        let dir: Vec<String> = after.directory().places.iter().filter(|p| p.kind == "start").map(|p| p.name.clone()).collect();
        assert_eq!(dir.len(), 2, "the directory's starts: {dir:?}");
        let _ = (std::fs::remove_dir_all(&r1), std::fs::remove_dir_all(&r2));
    }

    /// The bytes of the folders' objects: (coarse objects, all).
    fn folder_bytes(root: &Path) -> (u64, u64) {
        rows(root).into_iter().fold((0, 0), |(c, a), ((id, kind), sum)| {
            let n = std::fs::metadata(root.join(bricks::path(kind, Cell::from_id(id).unwrap(), sum))).unwrap().len();
            (c + if matches!(kind, BKind::Coarse | BKind::CoarseHeights) { n } else { 0 }, a + n)
        })
    }

    /// What the coarse cells two scenes share cost: each baked alone, and both into one
    /// folder.
    #[test]
    #[ignore = "a measurement: prints the cost of two areas' shared coarse cells"]
    fn shared_coarse_cells_cost() {
        let (ta, qa, qb) = two_places();
        let f = S2Frame::of(&ta);
        let l = (qb[0] - qa[0]).hypot(qb[1] - qa[1]);
        let d = [(qb[0] - qa[0]) / l, (qb[1] - qa[1]) / l];
        let (a, ha, _) = made_up_area(ta, qa, 1536.0, true, (qa, d, 1e6));
        let (b, hb, _) = made_up_area(ta, qb, 1536.0, true, (qa, d, 1e6));
        let (ra, rb, rab) = (scratch("cost-a"), scratch("cost-b"), scratch("cost-ab"));
        bake_road(&a, &ha, &f, &ra, None).unwrap();
        bake_road(&b, &hb, &f, &rb, None).unwrap();
        bake_road(&a, &ha, &f, &rab, None).unwrap();
        bake_road(&b, &hb, &f, &rab, None).unwrap();
        let ((ca, xa), (cb, xb), (cab, xab)) = (folder_bytes(&ra), folder_bytes(&rb), folder_bytes(&rab));
        let (rowa, rowb) = (rows(&ra), rows(&rb));
        let shared = rowa.keys().filter(|k| matches!(k.1, BKind::Coarse | BKind::CoarseHeights) && rowb.contains_key(k)).count();
        eprintln!(
            "coarse objects: A alone {ca} B, B alone {cb} B, both in one folder {cab} B ({:+} B, {:+.1} % of the coarse bytes); all objects: {xa} + {xb} = {} B alone, {xab} B together ({:+.2} %); {shared} coarse objects of both areas",
            cab as i64 - (ca + cb) as i64,
            100.0 * (cab as f64 / (ca + cb) as f64 - 1.0),
            xa + xb,
            100.0 * (xab as f64 / (xa + xb) as f64 - 1.0)
        );
        let _ = (std::fs::remove_dir_all(&ra), std::fs::remove_dir_all(&rb), std::fs::remove_dir_all(&rab));
    }

    /// An estimate of the coarse cells the coast road's bricks would share with Etna's (the
    /// level-9 cells of the panorama's reach round Etna's fine ground, the level-11 ones of the
    /// middle view's) and what the coast road's objects in them weigh.
    #[test]
    #[ignore = "a measurement: needs the coast road's bricks in $M7_SCENES/a (7m --bake-world ...)"]
    fn coast_road_and_etna_share() {
        use m7_scene::geo::{Tangent, FRAME_LEVEL};
        let root = Path::new(&std::env::var("M7_SCENES").unwrap()).join("a").join(bricks::FOLDER);
        let t = Tangent::cells(38.02, 14.137);
        let f = S2Frame::of(&t);
        let same = Cell::of_latlon(38.02, 14.137, FRAME_LEVEL) == Cell::of_latlon(37.70, 15.06, FRAME_LEVEL);
        let e = t.latlon_to_local(37.70, 15.06);
        // (Etna's fine ground: at most 9.1 km from its point, the spec's figure)
        let reach = |m: f64| [e[0] - 9_100.0 - m, e[0] + 9_100.0 + m, e[1] - 9_100.0 - m, e[1] + 9_100.0 + m];
        let mut etna: std::collections::HashSet<u64> = f.cells_in(reach(m7_scene::bake::panorama::PANO_REACH), FAR_LEVEL, 4000.0).iter().map(|c| c.id()).collect();
        etna.extend(f.cells_in(reach(MID_REACH), MID_LEVEL, 1000.0).iter().map(|c| c.id()));
        let (coast, all) = folder_bytes(&root);
        let mut n = 0;
        let mut bytes = 0;
        for ((id, kind), sum) in rows(&root) {
            if matches!(kind, BKind::Coarse | BKind::CoarseHeights) && etna.contains(&id) {
                n += 1;
                bytes += std::fs::metadata(root.join(bricks::path(kind, Cell::from_id(id).unwrap(), sum))).unwrap().len();
            }
        }
        let c = t.latlon_to_local(38.02, 14.137);
        eprintln!("Etna under the coast road's level-5 cell: {same}; Etna {:.1} km from the coast road's point; coarse objects shared: {n}, the coast road's {bytes} B of them ({:.2} % of its {all} B; its coarse objects {coast} B)", (e[0] - c[0]).hypot(e[1] - c[1]) / 1000.0, 100.0 * bytes as f64 / all as f64);
    }

    /// A level-9 header baked again over the one published holds the new bake's places and
    /// those of the old beyond the new bake's fine ground, the credits of both, the higher
    /// sea and the box of both bakes' fine ground; a place inside the new bake's fine ground that it no longer has is gone.
    #[test]
    fn a_header_baked_again_keeps_the_places_beyond_its_ground() {
        use m7_scene::format::{Place, NO_SEA};
        let (base, _, _) = made_up_area(m7_scene::geo::Tangent::cells(37.98, 14.23), [0.0, 0.0], 256.0, false, ([0.0, 0.0], [1.0, 0.0], 100.0));
        let head = |credit: &str, sea: f64, places: &[(&str, [f64; 2])]| {
            let mut s = world::bare_scene(&base.scene, "");
            s.attribution = vec![credit.into()];
            s.sea_level = sea;
            s.places = places.iter().map(|(name, p)| Place { name: (*name).into(), kind: "village".into(), s: 0.0, p: *p, start: Some([p[0], p[1], 0.0]) }).collect();
            s
        };
        let mut old = head("old data", 0.0, &[("Old Town", [50.0, 50.0]), ("Other", [9050.0, 50.0])]);
        let mut new = head("new data", NO_SEA, &[("New Town", [60.0, 60.0])]);
        old.grid.fine = Lattice::new(-512.0, 0.0, 2.0, 257, 129, 128);
        new.grid.fine = Lattice::new(0.0, -256.0, 2.0, 513, 129, 128);
        let h = head_over(&old, new, [0.0, 1000.0, 0.0, 1000.0]).unwrap();
        let g = &h.grid.fine;
        assert_eq!((g.x0, g.z0, g.nx, g.nz, g.tile_count()), (-512.0, -256.0, 769, 257, 0), "the box of both bakes' fine ground, no nodes");
        let names: Vec<&str> = h.places.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["New Town", "Other"], "the new bake's places and the old ones beyond its ground, by name");
        assert_eq!(h.attribution, ["old data", "new data"]);
        assert_eq!(h.sea_level, 0.0, "the higher sea");
    }

    /// A station is looked for on the routes that have it: beside the end of a shorter
    /// route, it is the longer one's.
    #[test]
    fn a_station_is_on_the_route_that_has_it() {
        use m7_scene::roads::Roads;
        let (ta, qa, _) = two_places();
        let (mut road, _, _) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 40_000.0));
        let first = road.scene.roads[0].samples[0];
        let line = |z: f64, n: usize| (0..n).map(|k| 2.0 * k as f64).map(|s| m7_scene::format::RoadSample { s, p: [qa[0] + s, qa[1] + z], ..first }).collect();
        let short = m7_scene::Road { name: "short".into(), samples: line(300.0, 101), ..road.scene.roads[0].clone() };
        road.scene.roads[0].samples = line(0.0, 201);
        road.scene.roads.push(short);
        road.terrain = Arc::new(SceneTerrain::new(&road.scene));
        let road = Arc::new(road);
        let ids: Vec<u32> = road.routes().iter().map(|r| r.0).collect();
        let by = [qa[0] + 200.0, qa[1] + 300.0];
        assert_eq!(road.route_point(None, 390.0, by), Some((ids[0], [qa[0] + 390.0, qa[1]])));
        assert_eq!(road.route_point(None, 150.0, by).unwrap().0, ids[1], "on both: the nearer");
        assert_eq!(road.route_point(None, 5000.0, by).unwrap().0, ids[1], "on none: the nearest end");
    }

    /// The routes' outline in the headers: written, read back and put together over the
    /// cells it is the whole's; a header baked again over itself is the same to the byte.
    #[test]
    fn the_routes_outline_survives_its_headers() {
        let (ta, qa, _) = two_places();
        let (mut road, _, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 40_000.0));
        // (30 km, longer than a header's cell is wide, over an area of 1 km)
        let first = road.scene.roads[0].samples[0];
        road.scene.roads[0].samples = (0..15_000).map(|k| 2.0 * k as f64).map(|s| m7_scene::format::RoadSample { s, p: [qa[0] + s, qa[1]], ..first }).collect();
        let whole = world::route_outline(&road.scene, |_| true);
        let cells: std::collections::HashSet<u64> = whole.0[0].samples.iter().map(|q| f.cell(q.p[0], q.p[1], FAR_LEVEL).id()).collect();
        assert!(cells.len() > 1, "a route over several cells");
        let got = headers_put_together(&road, &f);
        assert_eq!(got.roads.len(), 1);
        assert_eq!(got.world.roads[0].id, whole.1[0].id);
        let of = |r: &m7_scene::Road| r.samples.iter().map(|q| (q.s, q.p)).collect::<Vec<_>>();
        assert_eq!(of(&got.roads[0]), of(&whole.0[0]));
        let c = f.cell(qa[0], qa[1], FAR_LEVEL);
        let h = head_of(&road, &f, c);
        let again = |fine: [f64; 4]| head_over(&h, h.clone(), fine).unwrap();
        for fine in [[0.0; 4], [qa[0] - 500.0, qa[0] + 500.0, qa[1] - 500.0, qa[1] + 500.0]] {
            assert!(again(fine).to_bytes() == h.to_bytes(), "baked again over itself");
        }
        // Baked again where the route has a single point, the outline keeps them all; a
        // header with one point of a route leaves the route out and reads back.
        let mut one = h.clone();
        let q = one.roads[0].samples[1];
        one.roads[0].samples = vec![q];
        let near = [q.p[0] - 1.0, q.p[0] + 1.0, q.p[1] - 1.0, q.p[1] + 1.0];
        assert!(head_over(&h, one.clone(), near).unwrap().to_bytes() == h.to_bytes(), "one point baked again");
        without_single_points(&mut one);
        assert!(Scene::from_bytes(&one.to_bytes()).unwrap().roads.is_empty());
    }

    /// Threads that ask for one felt tile at the same time share the building of it out
    /// (`Drawn::help`): while one is at a square another builds the rest, and the pictures
    /// are those of one thread, in either detail and at the finer cells a chunk near a car is
    /// cut in; asked for again after they were let go, the same again.
    #[test]
    fn a_tile_built_by_several_threads_is_the_one_built_by_one() {
        let (ta, qa, _) = two_places();
        let (road, heights, f) = made_up_area(ta, qa, 1024.0, true, (qa, [1.0, 0.0], 1e6));
        let root = scratch("shared-out");
        bake_road(&road, &heights, &f, &root, None).unwrap();
        let c = f.cell(qa[0], qa[1], TILE_LEVEL);
        for (low, level) in [(false, CHUNK_LEVEL), (true, CHUNK_LEVEL), (true, CHUNK_LEVEL + crate::place::LEVELS)] {
            let one = Bricks::open_uncached(&root).unwrap().build_cells(c, low, level).unwrap();
            assert!(!one.is_empty());
            let several = Bricks::open_uncached(&root).unwrap();
            let d = several.drawn(c.parent(BRICK_LEVEL)).unwrap();
            let all: Vec<_> = Drawn::squares_in(f.bbox(c)).collect();
            assert!(all.len() > 1);
            let slot = |(i, k): (i32, i32)| d.squares.lock().unwrap().entry((i, k, level, low)).or_default().clone();
            {
                let first = slot(all[0]);
                let at_work = first.lock().unwrap();
                several.drawing(&d, c, || d.help(&several.frame, several.face, c, low, level, || false));
                assert!(at_work.is_none() && all[1..].iter().all(|&q| slot(q).lock().unwrap().is_some()), "low {low}, level {level}: the others built");
            }
            for again in [false, true] {
                let got: Vec<_> = std::thread::scope(|s| (0..4).map(|_| s.spawn(|| several.cells(c, low, level).unwrap())).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
                for g in got {
                    assert!(*g == one, "low {low}, level {level}, again {again}");
                }
                several.chunks.lock().unwrap().clear();
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Whether the segment `a`-`b` crosses the triangle `t`.
    fn crosses(a: [f64; 3], b: [f64; 3], t: [[f64; 3]; 3]) -> bool {
        let sub = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        let cross = |p: [f64; 3], q: [f64; 3]| [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
        let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
        let (e, f, d) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(b, a));
        let h = cross(d, f);
        let det = dot(e, h);
        if det.abs() < 1e-12 {
            return false;
        }
        let o = sub(a, t[0]);
        let q = cross(o, e);
        let (u, v, w) = (dot(o, h) / det, dot(d, q) / det, dot(f, q) / det);
        u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&w)
    }

    /// The roadster driven in the right-hand lane of road `ri` from station `s0` to `s1`, at
    /// up to `kmh`, less where the road bends (0.5 g); the obstacles are `layout`'s.
    /// Returns the largest contact force [N] with where it was (0: nothing touched), and the
    /// top speed [km/h]; an error: the car did not get to `s1`.
    fn drive_through(t: &Arc<SceneTerrain>, layout: &crate::layout::Layout, ri: usize, s0: f64, s1: f64, kmh: f64) -> Result<(f64, f64, f64), (f64, String)> {
        use crate::controls::shaping::RawInput;
        let mut sim = crate::sim::Sim::new();
        sim.cars[0].car = m7_physics::Car::new(crate::road_eval::road_setup());
        (sim.layout, sim.terrain) = (layout.clone(), t.clone());
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        let lane = |s: f64| {
            let v = t.samples(ri);
            crate::scene::lane_offset(&v[v.partition_point(|q| q.s < s).min(v.len() - 1)]).max(0.0)
        };
        let (a, yaw, _) = t.road_point(ri, s0, lane(s0));
        sim.teleport_level(0, a, yaw, t.design_y(ri, s0, lane(s0)));
        let (mut worst, mut top, mut last_shift, mut moved) = ((0.0f64, 0.0), 0.0f64, 0u64, (s0, 0u64));
        for tick in 0u64..240_000 {
            let tl = *sim.cars[0].car.telemetry();
            let cg = sim.cars[0].car.cg_position();
            let f = sim.cars[0].car.chassis_pose().rotation * m7_physics::nalgebra::Vector3::x();
            let (s, d, _) = t.nearest_on(ri, cg.x, cg.z).ok_or((moved.0, "off its road".to_string()))?;
            if s >= s1 {
                return Ok((worst.0, worst.1, top));
            }
            if (s - moved.0).abs() > 1.0 {
                moved = (s, tick);
            } else if tick > moved.1 + 8_000 {
                return Err((s, format!("stuck at s {s:.0}, {:.1} kN", worst.0 / 1e3)));
            }
            let v = tl.speed;
            if (d - lane(s)).abs() > 3.0 {
                return Err((s, format!("left its lane at s {s:.0}, {:.0} km/h", 3.6 * v)));
            }
            top = top.max(3.6 * v);
            let look = (0.9 * v).max(7.0);
            let aim = (s + look).min(t.samples(ri).last().unwrap().s);
            let (tp, _, _) = t.road_point(ri, aim, lane(aim));
            let fl = f.x.hypot(f.z).max(1e-9);
            let (fh, rel) = ([f.x / fl, f.z / fl], [tp[0] - cg.x, tp[1] - cg.z]);
            let alpha = (rel[0] * -fh[1] + rel[1] * fh[0]).atan2(rel[0] * fh[0] + rel[1] * fh[1]);
            let delta = (2.0 * sim.cars[0].car.params().wheelbase * alpha.sin() / look).atan();
            let full = sim.cars[0].kind.def().autodrive_full_lock.map_or_else(|| sim.cars[0].car.info().full_lock_deg.abs().to_radians(), |f| f(sim.cars[0].car.params()));
            let bend = (1..12).map(|k| {
                let q = s + 6.0 * k as f64;
                let d = t.road_point(ri, q + 3.0, 0.0).1 - t.road_point(ri, q, 0.0).1;
                ((d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI).abs() / 3.0
            });
            let e = (kmh / 3.6).min((0.5 * 9.81 / bend.fold(1e-4, f64::max)).sqrt()) - v;
            let raw = RawInput { steer: (delta / full).clamp(-1.0, 1.0), throttle: (0.2 + 0.25 * e).clamp(0.0, 1.0), brake: (-0.25 * e - 0.2).clamp(0.0, 1.0), direct_pedals: true, direct_steer: true, ..Default::default() };
            if tick >= last_shift + 1000 || tick == 0 {
                let top_gear = sim.cars[0].car.params().driveline.ratios.len() as i32;
                let up = tl.gear <= 0 || (tl.rpm > 5500.0 && tl.gear < top_gear);
                if up || (tl.rpm < 1800.0 && tl.gear > 1) {
                    sim.cars[0].queue_shift(up);
                    last_shift = tick;
                }
            }
            sim.tick(&raw);
            let force: f64 = sim.cars[0].contacts_debug().iter().map(|c| c.force.norm()).sum();
            if force > worst.0 {
                worst = (force, s);
            }
        }
        Err((moved.0, format!("not at s {s1:.0} after four minutes")))
    }

    /// What is wrong in the tunnels of one road: lines of sight cut (all pictures and bricks
    /// together), solids in a car's way and how near one comes to a car's middle [m] (`CAR`,
    /// 0.85: just clear), whether a car does not come through untouched, and the stations
    /// between which all of it lies.
    #[derive(Clone, Copy, Debug)]
    struct Fault {
        cut: usize,
        solids: usize,
        nearest: f64,
        undriven: bool,
        s: [f64; 2],
    }

    impl Default for Fault {
        fn default() -> Fault {
            Fault { cut: 0, solids: 0, nearest: 0.85, undriven: false, s: [f64::MAX, f64::MIN] }
        }
    }

    impl Fault {
        fn reach(&mut self, s: f64) -> &mut Fault {
            self.s = [self.s[0].min(s), self.s[1].max(s)];
            self
        }

        /// Whether this is worse than `held`, in any one figure (the nearest solid to a
        /// centimetre, for the frame a wall is stored in; the stations to a metre).
        fn worse_than(&self, held: &Fault) -> bool {
            self.cut > held.cut
                || self.solids > held.solids
                || self.nearest < held.nearest - 0.01
                || (self.undriven && !held.undriven)
                || self.s[0] < held.s[0] - 1.0
                || self.s[1] > held.s[1] + 1.0
        }
    }

    /// A known fault is worse as soon as one of its figures is.
    #[test]
    fn a_known_tunnel_fault_is_held_in_every_figure() {
        let held = Fault { cut: 10, solids: 2, nearest: 0.3, undriven: false, s: [20.0, 30.0] };
        assert!(!held.worse_than(&held));
        assert!(!Fault::default().worse_than(&held), "closed");
        for worse in [
            Fault { cut: 11, ..held },
            Fault { solids: 3, ..held },
            Fault { nearest: 0.28, ..held },
            Fault { undriven: true, ..held },
            Fault { s: [18.0, 30.0], ..held },
            Fault { s: [20.0, 32.0], ..held },
        ] {
            assert!(worse.worse_than(&held), "{worse:?}");
        }
    }

    /// The tunnels known not to be clear: the road's number, its name, its faults on the
    /// bricks of 24 December 2026 and what closes them.
    const KNOWN: [(u32, &str, Fault, &str); 7] = {
        const HOUSE: &str = "the baker opening a house where a road passes under it";
        const fn arch(cut: usize, solids: usize, nearest: f64, s: [f64; 2]) -> Fault {
            Fault { cut, solids, nearest, undriven: true, s }
        }
        [
            (1877583449, "Vicolo Tortuoso", arch(300, 10, -0.06, [29.0, 58.0]), HOUSE),
            (2206721891, "Vicolo Doppio", arch(180, 12, -0.07, [23.0, 35.0]), HOUSE),
            (3495194353, "Vicolo del Portico", arch(378, 13, -0.13, [0.0, 10.0]), HOUSE),
            (4155238312, "Via Ferrera", arch(600, 21, -0.08, [11.0, 35.0]), HOUSE),
            (4173827250, "Vicolo Scuro", arch(174, 14, -0.01, [19.0, 31.0]), HOUSE),
            (532575039, "Via G. Bettinazzi", arch(196, 11, -0.05, [4.0, 12.0]), HOUSE),
            // (a garden wall crossing over the tunnel: beside the bore the ground is dug down to
            // the tunnel's floor, and there the wall's foot goes down with it)
            (3120583064, "the unnamed road, s 8719", Fault { cut: 0, solids: 1, nearest: 0.71, undriven: false, s: [8719.0, 8719.0] }, "the finished ground, which stays above a tunnel's roof"),
        ]
    };

    /// Every road tunnel of the bricks at $M7_BRICKS (folders or zips, a comma between them)
    /// is clear from `BEYOND` before one mouth to as far past the other: nothing drawn, in
    /// either detail and at the pieces near a car, stands across the lines a driver looks
    /// along, nothing solid is in the way of a car in any lane, and the roadster drives
    /// through at up to 90 km/h and touches nothing. A road that ends in its
    /// tunnel is closed there on purpose (`structures_view::tunnel`): looked at up to its end.
    /// The ground seen from afar (levels 13 and 9) is not looked at. The places of `KNOWN` are
    /// held to the figures there: worse than that fails.
    #[test]
    #[ignore = "needs folders or zips of scene bricks in $M7_BRICKS; minutes"]
    fn every_tunnel_is_clear_to_drive_and_see_through() {
        use crate::layout::{Layout, Shape};
        use m7_scene::format::{flags, StructKind};
        /// Looked at this far outside the mouths [m].
        const BEYOND: f64 = 8.0;
        /// The lines of sight's pieces [m].
        const STEP: f64 = 2.0;
        /// How high over the road they run [m] (the last under the vault, whose crown is 5 m up).
        const EYES: [f64; 4] = [0.7, 1.5, 2.6, 3.9];
        /// Half a car's width and the heights of its body over the road [m] (the widest
        /// driven car is 1.7 m; the bus is let through by the sight lines).
        const CAR: f64 = 0.85;
        const BODY: [f64; 2] = [0.25, 1.3];
        /// The buckets the triangles are kept in [m].
        const CELL: f64 = 4.0;
        let roots = std::env::var("M7_BRICKS").expect("M7_BRICKS");
        let (mut tunnels, mut metres) = (BTreeSet::new(), 0.0);
        // (what is wrong with each road of each folder: `Fault`)
        let mut faults: BTreeMap<(String, u32), Fault> = BTreeMap::new();
        let mut roads = BTreeSet::new();
        let (mut seen, mut solid, mut undriven) = (BTreeMap::new(), BTreeMap::new(), BTreeSet::new());
        let regions: Vec<Arc<Bricks>> = roots.split(',').flat_map(|r| regions(Path::new(r)).unwrap().to_vec()).collect();
        for b in regions {
            // (the folder or zip, and the region in it)
            let root = format!("{} {}", b.root.display(), b.area);
            let mut bricks: Vec<Cell> = b.brick_cells().into_iter().filter_map(Cell::from_id).collect();
            bricks.sort();
            for c in bricks {
                let d = b.drawn(c).unwrap();
                let t = &d.road.terrain;
                let mut lines = Vec::new();
                for ri in 0..t.road_count() {
                    for g in t.gaps(ri).iter().filter(|g| g.kind == StructKind::Tunnel) {
                        // (stations are the whole road's, of which the brick has a part)
                        let (q, whole) = (t.samples(ri), t.piece(ri));
                        let (first, last) = (&q[0], q.last().unwrap());
                        let dead = |end: &m7_scene::RoadSample, cut: u8| whole.cut & cut == 0 && end.flags & flags::ATTACHED == 0;
                        let s0 = if dead(first, 1) && g.s[0] <= whole.s0 + 1.0 { g.s[0] + 1.0 } else { g.s[0] - BEYOND };
                        let s1 = if dead(last, 2) && g.s[1] >= whole.s1 - 1.0 { g.s[1] - 1.0 } else { g.s[1] + BEYOND };
                        let (s0, s1) = (s0.max(first.s), s1.min(last.s));
                        let name = format!("{} {}", t.piece(ri).id, d.road.scene.structures[g.index].name);
                        let mut any = false;
                        for k in 0..((s1 - s0) / STEP) as usize {
                            let s = s0 + STEP * k as f64;
                            let p = t.road_point(ri, s, 0.0).0;
                            if b.frame.cell(p[0], p[1], BRICK_LEVEL) != c {
                                continue;
                            }
                            any = true;
                            metres += STEP;
                            lines.push((ri, s, g.half, name.clone(), g.index));
                        }
                        if any {
                            tunnels.insert((root.to_string(), name, g.index));
                            roads.insert((root.clone(), t.piece(ri).id));
                        }
                    }
                }
                if lines.is_empty() {
                    continue;
                }
                let hw_at = |ri: usize, s: f64| {
                    let v = t.samples(ri);
                    v[v.partition_point(|q| q.s < s).min(v.len() - 1)].hw
                };
                let at = |ri: usize, s: f64, off: f64, up: f64| {
                    let p = t.road_point(ri, s, off).0;
                    [p[0], t.design_y(ri, s, off) + up, p[1]]
                };
                // What is solid: nothing within half a car of a car's middle, wherever on the
                // road it drives.
                let layout = Layout::road_scene(&d.road);
                for (ri, s, half, name, _) in &lines {
                    let hw = hw_at(*ri, *s);
                    let (l, r) = (-hw[0].min(half[0]) + CAR + 0.1, hw[1].min(half[1]) - CAR - 0.1);
                    let n = ((r - l).max(0.0) / CAR).ceil() as usize;
                    for off in (0..=n).map(|k| if n == 0 { 0.5 * (l + r) } else { l + (r - l) * k as f64 / n as f64 }) {
                        // (every quarter of a metre up to the next line)
                        for p in (0..8).map(|k| at(*ri, *s + 0.25 * k as f64, off, 0.0)) {
                            for o in &layout.obstacles {
                                let (away, y) = match o.shape {
                                    Shape::Segment { a, b, r, y } => {
                                        let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[2] - a[1]]);
                                        let f = ((ab[0] * ap[0] + ab[1] * ap[1]) / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-12)).clamp(0.0, 1.0);
                                        ((ap[0] - f * ab[0]).hypot(ap[1] - f * ab[1]) - r, y)
                                    }
                                    Shape::Circle { c, r } => ((p[0] - c[0]).hypot(p[2] - c[1]) - r, [f64::MIN, f64::MAX]),
                                    Shape::Aabb { c, half } => (((p[0] - c[0]).abs() - half[0]).max(0.0).hypot(((p[2] - c[1]).abs() - half[1]).max(0.0)), [f64::MIN, f64::MAX]),
                                };
                                if away < CAR && y[0] < p[1] + BODY[1] && y[1] > p[1] + BODY[0] {
                                    let key = format!("{} {name}: {:?} {:.1?}, brick {}", root.rsplit('/').next().unwrap(), o.kind, o.shape, c.token());
                                    let f = faults.entry((root.clone(), t.piece(*ri).id)).or_default().reach(*s);
                                    f.nearest = f.nearest.min(away);
                                    f.solids += !solid.contains_key(&key) as usize;
                                    let e = solid.entry(key).or_insert((away, *s, off));
                                    if away < e.0 {
                                        *e = (away, *s, off);
                                    }
                                }
                            }
                        }
                    }
                }
                // Driven through, from as far before as the brick has the road (100 m at most).
                let mut runs: BTreeMap<(usize, usize, &str), [f64; 2]> = BTreeMap::new();
                for (ri, s, _, name, st) in &lines {
                    let r = runs.entry((*ri, *st, name)).or_insert([*s, *s]);
                    *r = [r[0].min(*s), r[1].max(*s)];
                }
                for ((ri, _, name), r) in runs {
                    let from = (r[0] - 100.0).max(t.samples(ri)[0].s + 3.0).min(r[0]);
                    // (a road closed off at its end is driven up to 5 m before that)
                    let mut stuck = |s: f64, why: String| {
                        faults.entry((root.clone(), t.piece(ri).id)).or_default().reach(s).undriven = true;
                        undriven.insert(why);
                    };
                    let to = r[1].min(t.samples(ri).iter().rev().find(|q| q.flags & flags::CLOSED == 0).map_or(from, |q| q.s) - 5.0);
                    if to <= from + 1.0 {
                        stuck(r[0], format!("{name} s {:.0} to {:.0}: too little of its road in brick {}", r[0], r[1], c.token()));
                        continue;
                    }
                    match drive_through(t, &layout, ri, from, to, 90.0) {
                        Ok((f, s, top)) => {
                            eprintln!("DRIVEN {name}: s {from:.0} to {to:.0}, up to {top:.0} km/h, contact {:.1} kN", f / 1e3);
                            if f > 0.0 {
                                stuck(s, format!("{name}: the car touched something at s {s:.0}, {:.1} kN", f / 1e3));
                            }
                        }
                        Err((s, e)) => {
                            stuck(s, format!("{name}: not driven through from s {from:.0}: {e}"));
                        }
                    }
                }
                // What is drawn: every tile the lines run through or that has a piece of its
                // ground reaching over its edge to them (a piece's strips go whole to the cell
                // of its middle).
                let round = |p: [f64; 2]| [-40.0, 0.0, 40.0].into_iter().flat_map(move |x| [-40.0, 0.0, 40.0].map(|z| [p[0] + x, p[1] + z]));
                let held = b.brick_cells();
                let tiles: BTreeSet<Cell> = lines.iter().flat_map(|l| round(t.road_point(l.0, l.1, 0.0).0)).map(|p| b.frame.cell(p[0], p[1], TILE_LEVEL)).filter(|k| held.contains(&k.parent(BRICK_LEVEL).id())).collect();
                for (low, level) in [(false, CHUNK_LEVEL), (true, CHUNK_LEVEL), (false, CHUNK_LEVEL + crate::place::LEVELS), (true, CHUNK_LEVEL + crate::place::LEVELS)] {
                    let mut near: HashMap<(i32, i32), Vec<([[f64; 3]; 3], u8, bool)>> = HashMap::new();
                    let bucket = |v: f64| (v / CELL).floor() as i32;
                    for &tile in &tiles {
                        for (&(i, j), o) in b.cells(tile, low, level).unwrap().iter() {
                            let mut o = o.clone();
                            world_bake::expand(&mut o, world_bake::build_origin(&b.frame, Cell { face: b.face, level, i, j }));
                            for part in &o.parts {
                                for (n, q) in part.pos.chunks_exact(3).enumerate() {
                                    let q: [[f64; 3]; 3] = std::array::from_fn(|k| std::array::from_fn(|a| o.reference[a] + q[k][a] as f64));
                                    let strip = part.col[3 * n] == m7_scene::meshfile::quantise_colour(road_view::SKIRT);
                                    let span = |a: usize| (q.iter().map(|v| v[a]).fold(f64::MAX, f64::min), q.iter().map(|v| v[a]).fold(f64::MIN, f64::max));
                                    let (x, z) = (span(0), span(2));
                                    for bi in bucket(x.0)..=bucket(x.1) {
                                        for bk in bucket(z.0)..=bucket(z.1) {
                                            near.entry((bi, bk)).or_default().push((q, part.group, strip));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    for (ri, s, half, name, _) in &lines {
                        let hw = hw_at(*ri, *s);
                        let off = |f: f64| f * if f < 0.0 { half[0].min(hw[0]) } else { half[1].min(hw[1]) };
                        // (along the road, and once across it: a sheet that runs along it)
                        let along = [-0.6, -0.3, 0.0, 0.3, 0.6].map(|f| (off(f), off(f), STEP));
                        for (l, r, on) in along.into_iter().chain([(off(-0.6), off(0.6), 0.0)]) {
                            for up in EYES {
                                let (p, q) = (at(*ri, *s, l, up), at(*ri, *s + on, r, up));
                                let keys: BTreeSet<_> = (0..=8).map(|k| k as f64 / 8.0).map(|u| (bucket(p[0] + u * (q[0] - p[0])), bucket(p[2] + u * (q[2] - p[2])))).collect();
                                for (_, group, strip) in keys.iter().filter_map(|k| near.get(k)).flatten().filter(|h| crosses(p, q, h.0)) {
                                    let e = seen.entry(format!("{} {name}, {} at level {level}, {}", root.rsplit('/').next().unwrap(), if low { "low" } else { "full" }, if *strip { "earth strip".into() } else { format!("group {group}") })).or_insert((0, *s, *s, p));
                                    *e = (e.0 + 1, e.1.min(*s), e.2.max(*s), e.3);
                                    faults.entry((root.clone(), t.piece(*ri).id)).or_default().reach(*s).cut += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        eprintln!("{} tunnels, {metres:.0} m", tunnels.len());
        for (k, (n, s0, s1, p)) in &seen {
            eprintln!("SEEN {k}: {n} lines cut, s {s0:.0} to {s1:.0}, first at ({:.1}, {:.1}, {:.1})", p[0], p[1], p[2]);
        }
        for (k, (away, s, off)) in &solid {
            eprintln!("SOLID {k}: {away:.2} m from a car's middle at s {s:.0}, {off:.1} m off the road's");
        }
        for u in &undriven {
            eprintln!("UNDRIVEN {u}");
        }
        assert!(!tunnels.is_empty(), "no tunnel in {roots}");
        let mut worse = Vec::new();
        for (key, f) in &faults {
            match KNOWN.iter().find(|k| k.0 == key.1) {
                Some(&(_, name, held, closes)) => {
                    eprintln!("KNOWN {name}: {f:.2?} (held to {held:.2?}); closed by {closes}");
                    if f.worse_than(&held) {
                        worse.push(format!("{} {name}, worse: {f:.2?}, held to {held:.2?}", key.0));
                    }
                }
                None => worse.push(format!("{} road {}: {f:.2?}", key.0, key.1)),
            }
        }
        for (_, name, ..) in KNOWN.iter().filter(|k| roads.iter().any(|r| r.1 == k.0) && !faults.keys().any(|f| f.1 == k.0)) {
            eprintln!("CLOSED {name}: nothing wrong there any more, take it off the list");
        }
        assert!(worse.is_empty(), "{}", worse.join("\n"));
    }

    /// A street through a junction's paved patch, in a brick far from the frame's centre,
    /// is drawn once there: the patch's paving, with the street's ribbon left to it (the
    /// patch's rectangle measured from the picture's origin, as its vertices are).
    #[test]
    fn a_street_through_a_junction_patch_is_drawn_once_in_a_brick() {
        let (ta, qa, _) = two_places();
        let (road0, _, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 1e6));
        let mut scene = road0.scene.clone();
        scene.roads[0].kind = m7_scene::format::RoadKind::Street;
        // (a patch 20 m square round the place, paved all over, at the street's height)
        let (cell, n) = (0.5, 41);
        let (x0, z0) = ((qa[0] / cell).round() * cell - 10.0, (qa[1] / cell).round() * cell - 10.0);
        let h = (0..n * n).map(|k| made_up_height(x0 + (k % n) as f64 * cell, z0 + (k / n) as f64 * cell) as f32).collect();
        scene.patches.push(m7_scene::format::Patch { x0, z0, cell, nx: n, nz: n, h, sdf: vec![-3.0; n * n], blend: 1.0, kerb: vec![0.0; n * n] });
        let terrain = Arc::new(SceneTerrain::new(&scene));
        let road = RoadScene { scene, terrain, path: PathBuf::new(), file: Default::default() };
        let tile = f.cell(qa[0], qa[1], TILE_LEVEL);
        assert_ne!(world_bake::build_origin(&f, tile), [0.0, 0.0], "drawn from the brick's corner");
        let sh = road_view::shared(&road.terrain, &road.scene);
        let pics = brick_pictures(&road, &sh, &f, tile.face, tile, false);
        // (a point on the street inside the patch, off the patch's lattice lines)
        let p = [qa[0] + 0.3, qa[1] + 0.2];
        let y = made_up_height(p[0], p[1]);
        let mut over: Vec<(u8, f64)> = Vec::new();
        for o in pics.values() {
            for part in &o.parts {
                for tri in part.pos.chunks_exact(3) {
                    let q: Vec<[f64; 3]> = tri.iter().map(|v| [v[0] as f64 + o.reference[0], v[1] as f64 + o.reference[1], v[2] as f64 + o.reference[2]]).collect();
                    let side = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]) * (p[1] - a[2]) - (b[2] - a[2]) * (p[0] - a[0]);
                    let d = [side(q[0], q[1]), side(q[1], q[2]), side(q[2], q[0])];
                    let ym = (q[0][1] + q[1][1] + q[2][1]) / 3.0;
                    if (d.iter().all(|&v| v > 0.0) || d.iter().all(|&v| v < 0.0)) && (ym - y).abs() < 0.3 {
                        over.push((part.group, ym - y));
                    }
                }
            }
        }
        assert_eq!(over.len(), 1, "surfaces over a point of the street in the patch (group, height over the ground): {over:?}");
    }

    /// A chunk's rails in a brick's picture are a draw group of their own, the triangles
    /// `rails_view` makes from the rail lines of the world tile in memory (what it does when one
    /// is bent), each piece in one chunk; and a bend is drawn there.
    #[test]
    fn a_bricks_rails_are_the_ones_its_tile_holds() {
        use crate::rails_view::Ground;
        let (ta, qa, _) = two_places();
        let (mut road, heights, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 1e6));
        // (600 m of rail beside the road and across it, in pieces of 1.03 m)
        let line: Vec<[f64; 3]> = (0..580).map(|k| (qa[0] - 300.0 + k as f64, qa[1] - 40.0 + 0.25 * k as f64)).map(|(x, z)| [x, made_up_height(x, z), z]).collect();
        road.scene.rails.push(m7_scene::format::Line3 { pts: line });
        let root = scratch("rails");
        bake_road(&road, &heights, &f, &root, None).unwrap();
        let bricks = Bricks::open_uncached(&root).unwrap();
        let (mut pieces, mut chunks) = (0, 0);
        for c in world::tile_cells(&road.scene) {
            let tile = bricks.tile(c).unwrap();
            let layout = crate::layout::Layout::road(&tile.scene);
            for low in [false, true] {
                for o in bricks.build_chunks(c, low).unwrap().into_values() {
                    let Some(p) = o.parts.iter().find(|p| p.group == road_view::LAYER_RAILS) else { continue };
                    let ground = Ground::cell(&f, o.cell, o.reference);
                    let ps = ground.linked_from(&tile.scene.rails, &layout);
                    let mut changes = crate::changes::Changes::default();
                    let made = |changes: &crate::changes::Changes| {
                        let (m, n, bent) = ground.mesh(&ps, (changes, At::Now));
                        let Some(bevy::mesh::VertexAttributeValues::Float32x3(v)) = m.attribute(bevy::prelude::Mesh::ATTRIBUTE_POSITION) else { panic!("a mesh of rails") };
                        (v.clone(), n, bent)
                    };
                    let (v, n, bent) = made(&changes);
                    assert_eq!((&v, bent), (&p.pos, 0), "chunk {}", o.cell.token());
                    crate::contact::spread_dent(&layout, &mut changes, crate::rails_view::tests::obstacle(&ps[ps.len() / 2], &layout), 0, 1.0, 1.0, 0);
                    let (_, more, bent) = made(&changes);
                    assert!(more > n && bent > 0, "chunk {}: a bend is drawn", o.cell.token());
                    (pieces, chunks) = (pieces + ps.len(), chunks + 1);
                }
            }
        }
        assert!(pieces == 2 * 579 && chunks >= 6, "{pieces} pieces in {chunks} chunks, near and mid");

        // The same in the game, its tiles read as it drives: a chunk's rails are drawn anew
        // from the tile in memory once one is bent.
        use crate::changes::At;
        use crate::rails_view::{bend_rails, ChunkRails};
        use bevy::prelude::{Assets, Mesh, Mesh3d};
        let world = Arc::new(crate::world_store::World::open(&root, None).unwrap());
        let mut sim = crate::sim::Sim::new();
        sim.layout = world.layout();
        sim.terrain = world.terrain.clone();
        sim.scene = crate::scene::SceneId::World;
        sim.world = Some(world.clone());
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        sim.reset_to_start(0);
        let mid = [qa[0], qa[1] - 40.0 + 75.0];
        let cell = f.cell(mid[0], mid[1], 15);
        let ground = || Ground::cell(&f, cell, [mid[0], 0.0, mid[1]]);
        let rail = |sim: &crate::sim::Sim| {
            let near = |a: &[f64; 2]| (a[0] - mid[0]).hypot(a[1] - mid[1]);
            let rails = (0u32..).zip(&sim.layout.obstacles).filter(|(_, o)| o.kind == crate::layout::ObstacleKind::Rail);
            rails.filter_map(|(i, o)| if let crate::layout::Shape::Segment { a, .. } = o.shape { Some((i, near(&a))) } else { None }).min_by(|p, q| p.1.total_cmp(&q.1)).filter(|r| r.1 < 2.0)
        };
        let t0 = std::time::Instant::now();
        while rail(&sim).is_none() && t0.elapsed().as_secs() < 10 {
            sim.advance(1.0 / 60.0, &Default::default());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (o, _) = rail(&sim).expect("the rail's tile is read");
        let mut g = crate::telemetry::drive::world(sim);
        g.init_resource::<Assets<Mesh>>();
        let bend = g.register_system(bend_rails);
        let none = g.resource_mut::<Assets<Mesh>>().add(Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, Default::default()));
        let e = g.spawn((ChunkRails::new(ground()), Mesh3d(none))).id();
        {
            let sim = &mut g.resource_mut::<crate::SimRes>().0;
            crate::contact::spread_dent(&sim.layout, &mut sim.changes, o, 0, 1.0, 1.0, 0);
        }
        let points = |m: &Mesh| m.attribute(Mesh::ATTRIBUTE_POSITION).map(|a| a.as_float3().unwrap().to_vec());
        for _ in 0..5 {
            g.resource_mut::<bevy::prelude::Time>().advance_by(std::time::Duration::from_millis(200));
            g.run_system(bend).unwrap();
        }
        let sim = &g.resource::<crate::SimRes>().0;
        let (want, _, bent) = ground().mesh(&ground().linked_from(&world.tile_of(cell).unwrap().scene.rails, &sim.layout), (&sim.changes, At::Now));
        assert!(bent > 0, "the rail in the chunk is bent");
        let drawn = g.resource::<Assets<Mesh>>().get(&g.get::<Mesh3d>(e).unwrap().0).unwrap();
        assert!(points(drawn).is_some() && points(drawn) == points(&want), "drawn as it is bent");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A house, a wall and a tree on the line between two bricks keep the seeds of their looks
    /// (`scenery_view::look_key`, `wall_key`, `road_view::tree_calls`) in either brick, cut,
    /// written and read back: the brick keeps the frame its metres are in, though not its
    /// scene's origin.
    #[test]
    fn a_brick_keeps_the_looks_of_the_scene_it_is_cut_from() {
        use m7_scene::format::{Building, Tree, Wall};
        let (ta, qa, _) = two_places();
        let f = S2Frame::of(&ta);
        // (the first brick's edge east of the place)
        let x = f.cell(qa[0], qa[1], BRICK_LEVEL);
        let d = (0..20_000).map(|k| 0.5 * k as f64).find(|d| f.cell(qa[0] + d, qa[1], BRICK_LEVEL) != x).expect("the brick's edge");
        let q = [qa[0] + d, qa[1]];
        let (mut road, _, f) = made_up_area(ta, q, 1024.0, false, (q, [1.0, 0.0], 1e6));
        let y = f.cell(q[0], q[1], BRICK_LEVEL);
        let s = &mut road.scene;
        for k in 0..12 {
            let (a, b) = (q[0] + 1.7 * k as f64 - 9.0, q[1] + 11.3 * k as f64 - 60.0);
            s.buildings.push(Building { pts: vec![[a - 4.0, b - 3.0], [a + 4.0, b - 3.0], [a + 4.0, b + 3.0], [a - 4.0, b + 3.0]], foot: 0.0, floor: 0.0, height: 6.0, roof: 0, roof_h: 0.0, ridge: 0.0, wall_rgb: [0; 3], roof_rgb: [0; 3] });
            s.walls.push(Wall { pts: vec![[a, b + 5.0], [a + 6.0, b + 5.0]], foot: vec![0.0; 2], top: vec![1.0; 2], thick: 0.3, kind: 0 });
            s.trees.push(Tree { p: [a as f32, 0.0, (b + 4.0) as f32], height: 6.0, kind: 0 });
        }
        let looks = |s: &Scene| {
            let geo = world::georef(s);
            let trees = road_view::tree_calls(&s.trees, &geo, |t| Some(*t)).into_iter().map(|(_, c)| match c {
                road_view::Call::Tree { k, .. } => k as i64,
                _ => unreachable!(),
            });
            let mut v: Vec<(u8, i64)> = trees.map(|k| (0, k)).collect();
            v.extend(s.buildings.iter().map(|b| (1, crate::scenery_view::look_key(&b.pts, &geo) as i64)));
            v.extend(s.walls.iter().map(|w| (2, crate::scenery_view::wall_key(w, &geo))));
            v
        };
        let whole = looks(&road.scene);
        assert_eq!(whole.iter().collect::<BTreeSet<_>>().len(), 36, "each thing a look of its own");
        let keys = world::road_keys(&road.scene);
        for c in [x, y] {
            let cut = brick_cut(&road, &keys, &f, c).0;
            let o = brick_of(c, cut, &IntLattice::of(&empty_lattice(), |_| 0), &Default::default());
            let read = Scene::from_bytes(o.get(SCEN).unwrap()).unwrap();
            assert_eq!(read.origin_utm, [0.0, 0.0], "a brick names no origin");
            assert_eq!(looks(&read), whole, "brick {}", c.token());
        }
    }

    /// A stone street across a junction's paved patch is drawn in stone there, where the
    /// tyres feel stone, right up to the paving's edge, as the ribbon is beyond the patch
    /// (the setts' own draw group, in a brick's picture the paving's mean colour); an
    /// asphalt street's patch is asphalt all over.
    /// Along the lattice and at an angle to it, in full and on `low`, in a brick whose piece
    /// of the street starts at any sample of the whole road.
    #[test]
    fn a_stone_street_keeps_its_stone_through_a_junction_patch() {
        use m7_scene::format::surf;
        let (ta, qa, _) = two_places();
        let (cell, n) = (0.5, 49);
        let (x0, z0) = ((qa[0] / cell).round() * cell - 12.0, (qa[1] / cell).round() * cell - 12.0);
        let mut failed = Vec::new();
        for (dir, first, low, kind) in [
            ([1.0, 0.0], 0, false, surf::STONE),
            ([0.8, 0.6], 1, false, surf::STONE),
            ([0.8, 0.6], 2, true, surf::STONE),
            ([0.8, 0.6], 0, false, surf::ASPHALT),
        ] {
            let (road0, _, f) = made_up_area(ta, qa, 1024.0, false, (qa, dir, 1e6));
            let mut scene = road0.scene;
            scene.roads[0].kind = m7_scene::format::RoadKind::Street;
            for s in &mut scene.roads[0].samples {
                s.surf = kind;
            }
            // (a piece of a longer street, its first sample the whole street's `first`)
            scene.world.roads = world::whole_pieces(&scene);
            scene.world.roads[0] = m7_scene::format::RoadPiece { id: 7, first, ..scene.world.roads[0] };
            let across = |x: f64, z: f64| (z - qa[1]) * dir[0] - (x - qa[0]) * dir[1];
            let nodes = || (0..n * n).map(|k| (x0 + (k % n) as f64 * cell, z0 + (k / n) as f64 * cell));
            let h = nodes().map(|(x, z)| made_up_height(x, z) as f32).collect();
            // (paved over the street's own 7 m)
            let sdf = nodes().map(|(x, z)| (across(x, z).abs() - 3.5) as f32).collect();
            scene.patches.push(m7_scene::format::Patch { x0, z0, cell, nx: n, nz: n, h, sdf, blend: 1.0, kerb: vec![0.0; n * n] });
            let terrain = Arc::new(SceneTerrain::new(&scene));
            let road = RoadScene { scene, terrain, path: PathBuf::new(), file: Default::default() };
            let tile = f.cell(qa[0], qa[1], TILE_LEVEL);
            let sh = road_view::with_low(low, || road_view::shared(&road.terrain, &road.scene));
            let pics = brick_pictures(&road, &sh, &f, tile.face, tile, low);
            let tris: Vec<([[f64; 3]; 3], [u8; 4])> = pics
                .values()
                .flat_map(|o| o.parts.iter().map(move |p| (o.reference, p)))
                // (the roads' surfaces and the junctions', on `low` drawn with the ground's,
                // and the setts)
                .filter(|(_, p)| p.group == 1 || p.group == road_view::LAYER_SETTS || p.group == if low { 0 } else { crate::junction_view::LAYER_JUNCTION })
                .flat_map(|(at, p)| p.pos.chunks_exact(3).zip(p.col.chunks_exact(3)).map(move |(t, c)| (std::array::from_fn(|k| std::array::from_fn(|a| t[k][a] as f64 + at[a])), c[0])))
                .filter(|(q, _): &([[f64; 3]; 3], _)| (q[0][0] - qa[0]).abs() < 40.0 && (q[0][2] - qa[1]).abs() < 40.0)
                .collect();
            // The top surface's colour at a point, and how many more lie on it.
            let drawn = |p: [f64; 2]| {
                let mut over: Vec<(f64, [u8; 4])> = tris.iter().filter_map(|(q, c)| {
                    let side = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]) * (p[1] - a[2]) - (b[2] - a[2]) * (p[0] - a[0]);
                    let d = [side(q[1], q[2]), side(q[2], q[0]), side(q[0], q[1])];
                    let y = (0..3).map(|k| d[k] * q[k][1]).sum::<f64>() / d.iter().sum::<f64>();
                    (d.iter().all(|&v| v > 0.0) || d.iter().all(|&v| v < 0.0)).then_some((y, *c))
                }).collect();
                over.sort_by(|a, b| b.0.total_cmp(&a.0));
                (over.first().map(|o| o.1), over.iter().skip(1).filter(|o| over[0].0 - o.0 < 0.002).count())
            };
            let near = |c: [u8; 4]| {
                let of = |k: [f32; 4]| (0..3).map(|j| (k[j] * 255.0 - c[j] as f32).powi(2)).sum::<f32>();
                [("asphalt", road_view::ASPHALT), ("stone", crate::setts_view::PLAIN), ("verge", road_view::VERGE)].into_iter().min_by(|a, b| of(a.1).total_cmp(&of(b.1))).unwrap().0
            };
            let (mut wrong, mut seen, mut looked) = (Vec::new(), BTreeMap::new(), 0);
            // (along the street through the patch and beyond it both ways, on lines across its
            // whole width, 10 cm inside its edges, off the painted ones)
            for k in 0..500 {
                for d in [-3.4, -2.3, -1.1, 0.6, 1.7, 3.4] {
                    let u = -25.0 + 0.1 * k as f64 + 0.03;
                    let p = [qa[0] + u * dir[0] - d * dir[1], qa[1] + u * dir[1] + d * dir[0]];
                    let (Some(c), more) = drawn(p) else { continue };
                    let (felt, hit) = road.terrain.surface(p[0], p[1]);
                    let hit = hit.expect("on the street");
                    // (nor where the surface changes, at a segment's middle)
                    if felt == m7_scene::terrain::Surface::Paint || (0.45..0.55).contains(&hit.t) {
                        continue;
                    }
                    let patch = p[0] > x0 && p[0] < x0 + 24.0 && p[1] > z0 && p[1] < z0 + 24.0;
                    let want = match felt {
                        m7_scene::terrain::Surface::Stone => "stone",
                        _ => "asphalt",
                    };
                    *seen.entry((patch, want)).or_insert(0) += 1;
                    looked += 1;
                    if more > 0 {
                        wrong.push((u, d, patch, "one surface", "several"));
                    }
                    if near(c) != want {
                        wrong.push((u, d, patch, want, near(c)));
                    }
                }
            }
            let name = format!("street along {dir:?} from sample {first}, low {low}, surface {kind}");
            if !wrong.is_empty() {
                failed.push(format!("{name}: {} of {looked} places drawn as another surface than is felt (along, across, in the patch, felt, drawn): {:?}", wrong.len(), &wrong[..wrong.len().min(12)]));
            }
            let want = match (kind, low) {
                (surf::STONE, _) => vec![(false, "stone"), (true, "stone")],
                _ => vec![(false, "asphalt"), (true, "asphalt")],
            };
            if seen.keys().copied().collect::<Vec<_>>() != want {
                failed.push(format!("{name}: looked at {seen:?}"));
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// A square paved in setts is stone up to where a street ends, felt and drawn: the
    /// street's lane carried on past its last point takes nothing from it, and on the street
    /// itself its own asphalt stays.
    #[test]
    fn a_stone_square_keeps_its_stone_past_a_streets_end() {
        use m7_scene::terrain::Surface;
        let (ta, qa, _) = two_places();
        // (a street along x that ends at `qa`, coming from the west)
        let (road0, _, f) = made_up_area(ta, qa, 1024.0, false, ([qa[0] - 40.0, qa[1]], [1.0, 0.0], 40.0));
        let mut scene = road0.scene;
        scene.roads[0].kind = m7_scene::format::RoadKind::Street;
        let end = scene.roads[0].samples.last().unwrap().p;
        assert!((end[0] - qa[0]).abs() < 0.01, "the street ends at {end:?}, not at {qa:?}");
        // (paved all over 24 m square round its end, a square in setts over all of it)
        let (cell, n) = (0.5, 49);
        let (x0, z0) = ((qa[0] / cell).round() * cell - 12.0, (qa[1] / cell).round() * cell - 12.0);
        let h = (0..n * n).map(|k| made_up_height(x0 + (k % n) as f64 * cell, z0 + (k / n) as f64 * cell) as f32).collect();
        scene.patches.push(m7_scene::format::Patch { x0, z0, cell, nx: n, nz: n, h, sdf: vec![-3.0; n * n], blend: 1.0, kerb: vec![0.0; n * n] });
        let (x1, z1) = (x0 + 24.0, z0 + 24.0);
        scene.paint.push(m7_scene::format::Paint { pts: vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]], width: 0.0, dash: [0.0, 0.0], kind: m7_scene::format::paint::SETTS });
        let terrain = Arc::new(SceneTerrain::new(&scene));
        let road = RoadScene { scene, terrain, path: PathBuf::new(), file: Default::default() };
        let tile = f.cell(qa[0], qa[1], TILE_LEVEL);
        let sh = road_view::shared(&road.terrain, &road.scene);
        let pics = brick_pictures(&road, &sh, &f, tile.face, tile, false);
        let drawn = |p: [f64; 2]| {
            pics.values()
                .flat_map(|o| o.parts.iter().filter(|q| q.group == crate::junction_view::LAYER_JUNCTION || q.group == road_view::LAYER_SETTS).map(move |q| (o.reference, q)))
                .flat_map(|(at, q)| q.pos.chunks_exact(3).zip(q.col.chunks_exact(3)).map(move |(t, c)| (t, c[0], at)))
                .find_map(|(t, c, at)| {
                    let q: [[f64; 2]; 3] = std::array::from_fn(|k| [t[k][0] as f64 + at[0], t[k][2] as f64 + at[2]]);
                    let d = [0, 1, 2].map(|k| {
                        let (a, b) = (q[k], q[(k + 1) % 3]);
                        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
                    });
                    (d.iter().all(|&v| v > 0.0) || d.iter().all(|&v| v < 0.0)).then_some(c)
                })
        };
        let nearer_stone = |c: [u8; 4]| {
            let of = |k: [f32; 4]| (0..3).map(|j| (k[j] * 255.0 - c[j] as f32).powi(2)).sum::<f32>();
            of(crate::setts_view::PLAIN) < of(road_view::ASPHALT)
        };
        let mut wrong = Vec::new();
        for i in 0..42 {
            for k in 0..22 {
                let (u, d) = (-10.37 + 0.5 * i as f64, -5.13 + 0.5 * k as f64);
                // (not within a drawn cell of the street's edges)
                if (d.abs() - 3.5).abs() < 0.9 && u < 0.9 || u.abs() < 0.9 {
                    continue;
                }
                let p = [qa[0] + u, qa[1] + d];
                let stone = u > 0.0 || d.abs() > 3.5;
                let felt = road.terrain.surface(p[0], p[1]).0;
                let seen = drawn(p).map(nearer_stone);
                if felt != (if stone { Surface::Stone } else { Surface::Asphalt }) || seen != Some(stone) {
                    wrong.push((u, d, stone, felt, seen));
                }
            }
        }
        assert!(wrong.is_empty(), "{} places wrong (past the street's end, across, stone wanted, felt, drawn as stone): {:?}", wrong.len(), &wrong[..wrong.len().min(12)]);
    }

    /// Kerbs and the earth behind terrace walls beside the line between two bricks, further
    /// from it than a brick's margin and in a 256 m square that lies in both bricks: each
    /// brick, cut from the scene, draws in its own cells all that the whole scene draws there.
    #[test]
    fn kerbs_and_the_earth_behind_walls_are_drawn_whole_at_a_bricks_border() {
        use m7_scene::format::{wall, Wall};
        use m7_scene::ground::Part;
        let (ta, qa, _) = two_places();
        let f = S2Frame::of(&ta);
        // (the first border east of the place, on one of the lines north of it, that a square
        // lies across with its corner in the west and most of it in the east: the borders
        // stand at a slant to the squares)
        let (q, west, east) = (0..40)
            .find_map(|j| {
                let z = qa[1] - 200.0 * j as f64;
                let cell = |x: f64| f.cell(x, z, BRICK_LEVEL);
                let x = (1..12_000).map(|k| qa[0] + 0.5 * k as f64).find(|&x| cell(x) != cell(x - 0.5))?;
                (20.0..120.0).contains(&x.rem_euclid(CHUNK)).then(|| ([x, z], cell(x - 0.5), cell(x)))
            })
            .expect("a brick's edge");
        let (mut road, _, _) = made_up_area(ta, q, 1024.0, false, ([q[0], q[1] + 200.0], [1.0, 0.0], 1e6));
        // (a terrace: the ground 1.5 m higher north of a line along x, short walls along the
        // line on both sides of the border, a kerb beside each)
        let s = &mut road.scene;
        let g = &mut s.grid.fine;
        let step = g.z0 + ((q[1] - g.z0) / g.cell).round() * g.cell;
        for k in 0..g.nz {
            for i in 0..g.nx {
                if g.pos(i, k)[1] >= step {
                    let h = g.get(i, k);
                    g.set(i, k, h + 1.5);
                }
            }
        }
        for j in -30..30 {
            let (x, z) = (q[0] + 8.0 * j as f64 + 1.0, step - 1.0);
            let y = made_up_height(x, z);
            s.walls.push(Wall { pts: vec![[x, z], [x + 3.0, z], [x + 6.0, z]], foot: vec![y - 0.3; 3], top: vec![y + 1.5; 3], thick: 0.5, kind: wall::TERRACE });
            s.walls.push(Wall { pts: vec![[x, z - 20.0], [x + 6.0, z - 20.0]], foot: vec![y - 0.3; 2], top: vec![y + 0.12; 2], thick: 1.5, kind: wall::KERB });
        }
        road.terrain = Arc::new(SceneTerrain::new(&road.scene));
        let keys = world::road_keys(&road.scene);
        let group = crate::stream::layer_group(crate::scenery_view::LAYER_WALLS);
        let (mut faults, mut far) = (Vec::new(), BTreeMap::new());
        for b in [west, east] {
            let cut = brick_cut(&road, &keys, &f, b).0;
            let terrain = Arc::new(SceneTerrain::new(&cut));
            let part = RoadScene { scene: cut, terrain, path: PathBuf::new(), file: Default::default() };
            let tiles: BTreeSet<Cell> = (-32..=32).map(|j| f.cell(q[0] + 8.0 * j as f64, step, TILE_LEVEL)).filter(|c| c.parent(BRICK_LEVEL) == b).collect();
            let tris = |r: &RoadScene, c: Cell| {
                let sh = road_view::shared(&r.terrain, &r.scene);
                let mut v: Vec<((u32, u32), [i64; 9])> = brick_pictures(r, &sh, &f, c.face, c, false)
                    .iter()
                    .flat_map(|(k, o)| o.parts.iter().filter(|p| p.group == group).flat_map(move |p| p.pos.chunks_exact(3).map(move |t| (*k, std::array::from_fn(|n| ((t[n / 3][n % 3] as f64 + o.reference[n % 3]) * 100.0).round() as i64)))))
                    .collect();
                v.sort();
                v
            };
            for c in tiles {
                let (whole, own) = (tris(&road, c), tris(&part, c));
                if whole != own {
                    faults.push(format!("tile {} of brick {}: {} triangles in the scene, {} in the brick", c.token(), b.token(), whole.len(), own.len()));
                }
            }
            // (and the case is the one meant: things of this brick, deeper in it than the
            // margin, in a square whose corner lies in the other brick)
            for w in &road.scene.walls {
                let key = [w.pts[0][0], w.pts[0][1]].map(|v| (v / CHUNK).floor() as i32);
                let corner = f.cell(key[0] as f64 * CHUNK, key[1] as f64 * CHUNK, BRICK_LEVEL);
                if f.cell(w.pts[0][0], w.pts[0][1], BRICK_LEVEL) == b && corner != b && world::depth_in(&f, b, w.pts[0][0], w.pts[0][1]) > BRICK_MARGIN + 6.0 {
                    let held = road.terrain.ground_chunk((key[0], key[1])).unwrap().tris();
                    let n = held.iter().filter(|t| t.own && matches!(t.part, Part::Fill | Part::Kerb(_)) && (t.p[0][0] - w.pts[0][0]).abs() < 7.0 && matches!(t.part, Part::Fill) == (w.kind == wall::TERRACE)).count();
                    *far.entry(w.kind).or_insert(0) += n;
                }
            }
        }
        assert!(far.get(&wall::KERB).is_some_and(|n| *n > 20) && far.get(&wall::TERRACE).is_some_and(|n| *n > 20), "triangles of the case meant, by kind of wall: {far:?}");
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    /// Over every scene in the world's frame in `$M7_SCENES`, each cut into its bricks: every
    /// triangle of the ground set (the earth behind walls, kerbs, the railway's bed, platforms,
    /// decks) a brick files in its own cells is in the brick's own ground, the same.
    #[test]
    #[ignore = "needs the baked scenes in $M7_SCENES; about a minute a scene"]
    fn every_brick_holds_the_ground_set_it_draws() {
        use m7_scene::ground::Part;
        let dir = std::env::var("M7_SCENES").expect("$M7_SCENES");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "m7scene")).collect();
        files.sort();
        let (mut faults, mut looked) = (Vec::new(), 0);
        for file in &files {
            let Ok((road, f, _)) = world_bake::load_area(file) else { continue };
            let keys = world::road_keys(&road.scene);
            let mut counts: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
            for b in brick_cells(&road, &f) {
                let mut cut = world::cut_in(&road.scene, b, "", 0, BRICK_MARGIN, BRICK_GROUND_MARGIN);
                world::keyed_pieces(&mut cut, &keys);
                let part = SceneTerrain::new(&cut);
                let bb = f.bbox(b);
                for k in (bb[2] / CHUNK).floor() as i32..=(bb[3] / CHUNK).floor() as i32 {
                    for i in (bb[0] / CHUNK).floor() as i32..=(bb[1] / CHUNK).floor() as i32 {
                        // (this brick's own triangles of the square, and whether the square's
                        // corner lies in another brick)
                        let own = |t: &SceneTerrain| -> Vec<(Part, [[u64; 3]; 3])> {
                            let Some(g) = t.ground_chunk((i, k)) else { return Vec::new() };
                            let mine = |j: usize| g.anchor(j).map(|a| f.cell(a[0], a[1], BRICK_LEVEL)).expect("its source's place") == b;
                            g.tris().iter().enumerate().filter(|(j, t)| t.own && t.part != Part::WallTop && mine(*j)).map(|(_, t)| (t.part, t.p.map(|p| p.map(f64::to_bits)))).collect()
                        };
                        let (want, have) = (own(&road.terrain), own(&part));
                        if want.is_empty() && have.is_empty() {
                            continue;
                        }
                        let crossed = f.cell(i as f64 * CHUNK, k as f64 * CHUNK, BRICK_LEVEL) != b;
                        for (p, _) in &want {
                            let name = match p {
                                Part::Fill => "earth behind walls",
                                Part::Kerb(_) => "kerbs",
                                Part::Platform(_) => "platforms",
                                Part::Deck { .. } | Part::DeckEnd { .. } => "decks",
                                _ => "railway bed",
                            };
                            let c = counts.entry(name).or_default();
                            c[0] += 1;
                            c[1] += crossed as usize;
                        }
                        looked += want.len();
                        if want != have {
                            faults.push(format!("{} brick {} square ({i}, {k}): {} triangles in the scene, {} in the brick, {} alike", file.display(), b.token(), want.len(), have.len(), want.iter().zip(&have).filter(|(a, b)| a == b).count()));
                        }
                    }
                }
            }
            println!("{}: triangles, and of them in a square whose corner is another brick's: {:?}", file.display(), counts.iter().map(|(n, c)| (*n, c[0], c[1])).collect::<Vec<_>>());
        }
        assert!(looked > 1000, "no scene in the world's frame in {dir}");
        assert!(faults.is_empty(), "{} squares differ:\n{}", faults.len(), faults.join("\n"));
    }

    /// A region whose far cells lie in one level-5 cell has one directory, its own.
    #[test]
    fn a_one_cell_region_has_its_directory_alone() {
        let (ta, qa, _) = two_places();
        let (road, h, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 1e6));
        let base = scratch("one-cell");
        let root = base.join(m7_scene::bricks::FOLDER);
        bake_road(&road, &h, &f, &root, None).unwrap();
        let b = Bricks::open_uncached(&root).unwrap();
        let cells: std::collections::BTreeSet<Cell> = b.far_cells().iter().map(|(c, _)| c.parent(world_bake::DIR_LEVEL)).collect();
        assert_eq!(cells.len(), 1, "the made-up area's far cells in one level-5 cell");
        let dirs = b.directories();
        assert_eq!(dirs.len(), 1);
        assert!(dirs[0].to_bytes() == b.directory().to_bytes(), "the region's directory");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The globe lists a folder of scene bricks: its bricks' tiles, on this disk, and its
    /// starts; a jump onto a brick's tile is allowed and one beside the bricks is not; the
    /// folder, or one holding it as `v11/`, is what `--baked-url` takes and reads.
    #[test]
    fn the_globe_lists_and_opens_a_folder_of_bricks() {
        let (ta, qa, _) = two_places();
        let (road0, h, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 1e6));
        let mut scene = road0.scene.clone();
        scene.places[0].start = Some([qa[0], qa[1], 0.0]);
        scene.places[0].name = "Start Town".into();
        let road = RoadScene { terrain: Arc::new(SceneTerrain::new(&scene)), scene, path: PathBuf::new(), file: Default::default() };
        let base = scratch("globe");
        let root = base.join(m7_scene::bricks::FOLDER);
        bake_road(&road, &h, &f, &root, None).unwrap();
        let l = crate::globe_world::list(&crate::globe_world::Folder(root.clone()));
        let held: Vec<Cell> = Bricks::open_uncached(&root).unwrap().brick_cells().into_iter().filter_map(Cell::from_id).collect();
        assert!(l.unread.is_empty() && !held.is_empty(), "{:?}", l.unread);
        let tiles: Vec<Cell> = held.iter().flat_map(|c| c.children(world::TILE_LEVEL - c.level)).collect();
        assert_eq!(l.tiles.len(), tiles.len());
        assert!(tiles.iter().all(|t| l.tiles.contains(t) && l.on_disk.contains(t)), "every brick's tiles listed and on this disk");
        assert_eq!(l.areas.iter().filter(|a| a.name == "Start Town").count(), 1, "the start listed once: {:?}", l.areas);
        assert!(l.areas.iter().all(|a| a.name != AREA), "no area of the folder's own name: {:?}", l.areas);
        let g = crate::globe::GlobeTiles { cloud: l.tiles.clone(), disk: l.on_disk.clone(), fetches: false };
        let at = |x: f64, z: f64| f.xyz(x, z);
        assert_eq!(crate::globe::can_drive_to(&g, at(qa[0], qa[1])), Ok(()), "a jump onto a brick");
        let far = [qa[0] + 50_000.0, qa[1]];
        assert!(crate::globe::can_drive_to(&g, at(far[0], far[1])).is_err(), "a jump beside the bricks");
        // (`--baked-url`: the folder itself, or the folder holding it)
        for given in [root.clone(), base.clone()] {
            let v = given.to_string_lossy().to_string();
            assert_eq!(crate::world_fetch::version_root(&given), root, "{v}");
            assert!(crate::world_fetch::wrong_version(&v).is_none(), "{v}");
            let opt = crate::cli::OPTIONS.iter().find(|o| o.name == "--baked-url").unwrap();
            assert_eq!((opt.check)(&v), Ok(()), "{v}");
        }
        // (`--check-bricks`: whole; a byte changed in an object, or its file gone, is named)
        let folder = base.to_string_lossy().to_string();
        check_whole(&folder).unwrap();
        let brick = held[0].id();
        let five = Cell::from_id(brick).unwrap().parent(bricks::LIST_LEVEL);
        let row = List::from_bytes(&std::fs::read(root.join(List::path(five))).unwrap()).unwrap().rows.into_iter().find(|r| r.id == brick).unwrap();
        let whole = std::fs::read(root.join(row.path())).unwrap();
        let mut bad = whole.clone();
        *bad.last_mut().unwrap() ^= 1;
        std::fs::write(root.join(row.path()), bad).unwrap();
        assert!(check_whole(&folder).unwrap_err().contains(&row.path()));
        std::fs::remove_file(root.join(row.path())).unwrap();
        assert!(check_whole(&folder).unwrap_err().contains(&row.path()));
        std::fs::write(root.join(row.path()), whole).unwrap();
        let licence = root.join(bricks::OPEN).join("LICENCE.txt");
        let text = std::fs::read(&licence).unwrap();
        std::fs::remove_file(&licence).unwrap();
        assert!(check_whole(&folder).unwrap_err().contains("open/LICENCE.txt"));
        std::fs::write(&licence, "an older text").unwrap();
        assert!(check_whole(&folder).unwrap_err().contains("open/LICENCE.txt: not this version's text"));
        std::fs::write(&licence, text).unwrap();
        // (files of the map's own folder, format v12, put among them: an object of the map, an
        // index of its set, and its list in the place of the bricks' own; a file of the
        // system's is passed over)
        let map = format!("{}/{}/{}.{:016x}.map.m7z", bricks::OSM, BRICK_LEVEL, held[0].token(), 7);
        for name in [map.as_str(), "osm/index.m7i"] {
            std::fs::write(root.join(name), "of the map").unwrap();
            let e = check_whole(&folder).unwrap_err();
            assert!(e.contains(&format!("{name}: not a file of format v11")) && e.contains("1 faults"), "{e}");
            std::fs::remove_file(root.join(name)).unwrap();
        }
        let bricks_list = std::fs::read(root.join(List::path(five))).unwrap();
        // (one row: the brick, of kind 5, the map's)
        let mut maps_list = bricks_list[..16].to_vec();
        maps_list[12..16].copy_from_slice(&1u32.to_le_bytes());
        maps_list.extend(brick.to_le_bytes().into_iter().chain([5]).chain(7u64.to_le_bytes()));
        std::fs::write(root.join(List::path(five)), maps_list).unwrap();
        let e = check_whole(&folder).unwrap_err();
        assert!(e.contains("unknown kind 5") || e.contains("another format's list"), "{e}");
        std::fs::write(root.join(List::path(five)), bricks_list).unwrap();
        std::fs::write(root.join("osm/.DS_Store"), "").unwrap();
        check_whole(&folder).unwrap();
        // (a cell the made-up scene does not lie in)
        let other = ["1314", "4784", "477c"].iter().map(|t| root.join(List::path(Cell::from_token(t).unwrap()))).find(|p| !p.exists()).unwrap();
        std::fs::copy(root.join(List::path(five)), &other).unwrap();
        assert!(check_whole(&folder).unwrap_err().contains("not named by"));
        std::fs::remove_file(&other).unwrap();
        let places = other.with_extension("places");
        std::fs::write(&places, "[]").unwrap();
        assert!(check_whole(&folder).unwrap_err().contains(".places: not named by"));
        std::fs::remove_file(&places).unwrap();
        check_whole(&folder).unwrap();
        // (a folder of any name that holds the index is read as it is)
        let named = base.join("any name");
        std::fs::rename(&root, &named).unwrap();
        check_whole(&named.to_string_lossy()).unwrap();
        std::fs::rename(&named, &root).unwrap();
        // (`--bake-top`: a picture of every tile, listed with how it was made, and read back
        // by the globe; the same again; a picture changed or gone is named by the check)
        use m7_scene::topview::{Form, Made};
        let made = Made { form: Form::Jpeg(60), size: 64 };
        let baked = crate::globe_top::bake(&root, Some(made)).unwrap();
        assert_eq!((baked.pictures[0] + baked.empty, baked.removed), (tiles.len(), 0), "{baked:?}");
        let l = crate::globe_world::list(&crate::globe_world::Folder(root.clone()));
        assert_eq!(l.pictures.len(), baked.pictures.iter().sum::<usize>());
        let tops = root.join(bricks::OSM).join(TopList::path(five));
        let list = std::fs::read(&tops).unwrap();
        assert_eq!(TopList::from_bytes(&list).unwrap().made, Some((made, m7_scene::format::fnv1a(&std::fs::read(root.join(List::path(five))).unwrap()))));
        check_whole(&folder).unwrap();
        assert_eq!(crate::globe_top::bake(&root, Some(made)).unwrap(), baked);
        assert_eq!(std::fs::read(&tops).unwrap(), list, "the same pictures from the same bricks");
        let (cell, sum) = TopList::from_bytes(&list).unwrap().pictures[0];
        let one = root.join(bricks::OSM).join(TopPicture::path(cell, sum));
        let whole = std::fs::read(&one).unwrap();
        assert_eq!(TopPicture::from_bytes(&whole).unwrap().size, 64);
        std::fs::write(&one, &whole[..whole.len() - 1]).unwrap();
        assert!(check_whole(&folder).unwrap_err().contains(&TopPicture::path(cell, sum)));
        std::fs::remove_file(&one).unwrap();
        assert!(check_whole(&folder).unwrap_err().contains(&TopPicture::path(cell, sum)));
        // (other settings, and the folder above given: all of them again, the older ones gone)
        let other = crate::globe_top::bake(&base, None).unwrap();
        assert_eq!(other.removed, baked.pictures.iter().sum::<usize>() - 1, "{other:?}");
        check_whole(&folder).unwrap();
        // (the bricks baked anew: the pictures are of others)
        let lists = root.join(List::path(five));
        let whole = std::fs::read(&lists).unwrap();
        let mut rows = List::from_bytes(&whole).unwrap().rows;
        // (its picture made from it and its margin: the same with no other brick there)
        let picture = |t: Cell| {
            let b = Bricks::open_uncached(&root).unwrap();
            let mut canvas = m7_scene::topview::Canvas::new(t, b.frame, 64);
            b.draw_from_above(t, &mut canvas, |_| true).unwrap();
            canvas.finish()
        };
        let tile = Cell::from_id(brick).unwrap().children(world::TILE_LEVEL - BRICK_LEVEL).next().unwrap();
        let among = picture(tile);
        let all = rows.len();
        rows.retain(|r| r.id == brick || Cell::from_id(r.id).unwrap().level < BRICK_LEVEL);
        assert!(rows.len() < all && !among.is_empty(), "no other brick to take away");
        std::fs::write(&lists, List::of(rows).to_bytes()).unwrap();
        assert!(picture(tile) == among, "another picture without the bricks round it");
        assert!(check_whole(&folder).unwrap_err().contains("pictures of other bricks"));
        // (a list that cannot be read: nothing drawn, no picture removed)
        std::fs::write(&lists, &whole[..whole.len() - 1]).unwrap();
        assert!(crate::globe_top::bake(&root, None).is_err() && tops.is_file());
        std::fs::write(&lists, &whole).unwrap();
        check_whole(&folder).unwrap();
        // (a folder holding an older version beside them is read in its bricks)
        std::fs::create_dir_all(base.join("v9").join("5")).unwrap();
        assert_eq!(crate::world_fetch::version_root(&base), root);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A deck with skewed ends far from the frame's centre is cut into the bricks it lies
    /// near and no other (its ends' directions are not places).
    #[test]
    fn a_skewed_deck_lands_only_where_it_lies() {
        let (ta, qa, _) = two_places();
        let (road0, _, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 1e6));
        let mut whole = road0.scene.clone();
        let s = 0.3f64.hypot(0.95);
        whole.scenery.push(m7_scene::format::Scenery { kind: m7_scene::format::scenery::RAIL_GIRDER, pts: vec![[qa[0], 10.0, qa[1]], [qa[0] + 20.0, 10.0, qa[1] + 6.0]], half: 3.0, height: 0.6, ends: Some([[-0.3 / s, -0.95 / s]; 2]) });
        let far = [0.5 * qa[0], 0.5 * qa[1]];
        assert!(qa[0].hypot(qa[1]) > 20_000.0, "the deck {qa:?} near the frame's centre: no test");
        let holds = |c: Cell| world::cut_in(&whole, c, "", 0, BRICK_MARGIN, BRICK_GROUND_MARGIN).scenery.iter().any(|o| o.kind == m7_scene::format::scenery::RAIL_GIRDER);
        assert!(holds(f.cell(qa[0], qa[1], BRICK_LEVEL)), "the deck's own brick");
        let between = f.cell(far[0], far[1], BRICK_LEVEL);
        assert!(!holds(between), "brick {} halfway to the frame's centre holds the deck", between.token());
    }

    /// A brick places parked vehicles at the kerbs of its streets, the same ones each time,
    /// and they are in its pictures, in place, at both geometries, far from the frame's
    /// centre (the cars' meshes drawn from the build origin as the rest).
    #[test]
    fn parked_vehicles_placed_by_the_brick_and_drawn_in_place_far_from_the_frame_centre() {
        let (ta, qa, _) = two_places();
        let (road0, h, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 1e6));
        let mut scene = road0.scene.clone();
        scene.roads[0].kind = m7_scene::format::RoadKind::Street;
        let terrain = Arc::new(SceneTerrain::new(&scene));
        let road = RoadScene { scene, terrain, path: PathBuf::new(), file: Default::default() };
        let root = scratch("parked");
        bake_road(&road, &h, &f, &root, None).unwrap();
        let bricks = Bricks::open_uncached(&root).unwrap();
        let b = f.cell(qa[0], qa[1], BRICK_LEVEL);
        let parked = bricks.full(b).unwrap().parked.clone();
        assert!(!parked.is_empty(), "no vehicle at the street's kerbs");
        assert!(parked.iter().all(|p| f.cell(p.c[0], p.c[1], BRICK_LEVEL) == b), "a vehicle of another brick");
        assert_eq!(crate::parking::for_road(&road).iter().filter(|p| f.cell(p.c[0], p.c[1], BRICK_LEVEL) == b).map(|p| (p.c, p.kind)).collect::<Vec<_>>(), parked.iter().map(|p| (p.c, p.kind)).collect::<Vec<_>>(), "placed again: other vehicles");
        let car = parked.iter().find(|p| (p.c[0] - qa[0]).abs() < 300.0).unwrap_or(&parked[0]).clone();
        let (kind, c, rot) = (car.kind, car.c, car.rot);
        let tile = f.cell(c[0], c[1], TILE_LEVEL);
        let vm = crate::parking::mesh(kind, car.colour);
        for (low, group, parts) in [(false, crate::stream::layer_group(crate::parking::LAYER_VEHICLES), vec![&vm.body]), (true, crate::stream::layer_group(crate::scenery_view::LAYER_BUILDINGS), vec![&vm.body, &vm.glass])] {
            let drawn: Vec<[f64; 3]> = bricks
                .build_chunks(tile, low)
                .unwrap()
                .values()
                .flat_map(|o| o.parts.iter().filter(|p| p.group == group).flat_map(|p| p.pos.iter().map(|v| [v[0] as f64 + o.reference[0], v[1] as f64, v[2] as f64 + o.reference[2]])).collect::<Vec<_>>())
                .collect();
            let want: Vec<[f64; 3]> = parts.iter().flat_map(|m| m.pos.iter()).map(|p| rot.as_dquat() * bevy::math::Vec3::from(*p).as_dvec3() + bevy::math::DVec3::from(car.pos)).map(|v| v.to_array()).collect();
            assert!(drawn.len() >= want.len(), "{} geometry: {} vertices drawn, the car has {}", if low { "low" } else { "full" }, drawn.len(), want.len());
            let worst = want.iter().step_by(7).map(|w| drawn.iter().map(|d| (d[0] - w[0]).abs().max((d[1] - w[1]).abs()).max((d[2] - w[2]).abs())).fold(f64::INFINITY, f64::min)).fold(0.0, f64::max);
            assert!(worst < 2e-3, "{} geometry: a vertex of the car {:.1} mm from where it stands", if low { "low" } else { "full" }, worst * 1000.0);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Two areas under one level-5 cell are baked in the same frame, whatever their place:
    /// baked into one folder, the bricks of each read back where the area has them (its
    /// ground and its trees in place), with their pictures and distant views; an area
    /// beside one already there meets it node for node on the seam; an area in another
    /// frame on a level-5 cell the folder holds is refused.
    #[test]
    fn two_areas_share_the_frame_and_draw_in_place() {
        use m7_scene::geo::{Tangent, FRAME_LEVEL};
        // (two places under one level-9 cell, far from the level-5 cell's centre, whose
        // ground lies in bricks of its own: a brick is made whole by one bake)
        let pa = (37.98, 14.23);
        let ta = Tangent::cells(pa.0, pa.1);
        let qa = ta.latlon_to_local(pa.0, pa.1);
        assert!(qa[0].hypot(qa[1]) > 50_000.0, "{qa:?}");
        let f0 = S2Frame::of(&ta);
        let bricks_round = |q: [f64; 2]| -> std::collections::HashSet<Cell> { (-5..=5).flat_map(|i| (-5..=5).map(move |k| (i, k))).map(|(i, k)| f0.cell(q[0] + 200.0 * i as f64, q[1] + 200.0 * k as f64, BRICK_LEVEL)).collect() };
        let qb = [6144.0, 9216.0]
            .into_iter()
            .flat_map(|r| [[r, 0.0], [-r, 0.0], [0.0, r], [0.0, -r]])
            .map(|d| [qa[0] + d[0], qa[1] + d[1]])
            .find(|q| f0.cell(q[0], q[1], FAR_LEVEL) == f0.cell(qa[0], qa[1], FAR_LEVEL) && bricks_round(*q).is_disjoint(&bricks_round(qa)))
            .expect("a place beside the first under its level-9 cell, in other bricks");
        let pb = ta.local_to_latlon(qb[0], qb[1]);
        let pb = (pb[0], pb[1]);
        assert_eq!(Cell::of_latlon(pa.0, pa.1, FRAME_LEVEL), Cell::of_latlon(pb.0, pb.1, FRAME_LEVEL), "the two places under one level-5 cell");
        let tb = Tangent::cells(pb.0, pb.1);
        assert_eq!(ta, tb, "two frames under one level-5 cell");
        // (one road through both, from the first towards the second: the same source data
        // where their bricks meet)
        let l = (qb[0] - qa[0]).hypot(qb[1] - qa[1]);
        let d = [(qb[0] - qa[0]) / l, (qb[1] - qa[1]) / l];
        let (a, ha, fa) = made_up_area(ta, qa, 1536.0, true, (qa, d, 1e6));
        let (b, hb, fb) = made_up_area(tb, qb, 1536.0, true, (qa, d, 1e6));
        let root = scratch("two-areas");
        bake_road(&a, &ha, &fa, &root, None).unwrap();
        // (the first area's far field and distant views, before the second is baked)
        let mid_a = fa.cell(qa[0], qa[1], MID_LEVEL);
        let far_at = |br: &Bricks, q: [f64; 2]| br.coarse_grids(world::grow([q[0], q[0], q[1], q[1]], 100.0)).unwrap().map(|g| g.far.sample(q[0] + 5.3, q[1] - 7.1));
        let before = {
            let br = Bricks::open_uncached(&root).unwrap();
            assert!(!br.distant(mid_a).unwrap().parts.is_empty(), "the first area's middle view");
            far_at(&br, qa).expect("the first area's far field")
        };
        bake_road(&b, &hb, &fb, &root, None).unwrap();
        let bricks = Bricks::open_uncached(&root).unwrap();
        assert_eq!(bricks.frame, fa);
        // (after the second: the first area's far field as it was, the second's beside it,
        // the views of both drawn, the shared level-9 cell's header with both starts)
        let after = far_at(&bricks, qa).expect("the first area's far field after the second");
        assert!((after - before).abs() < 1e-6, "the first area's far field {before} m, after the second's bake {after} m");
        let want_b = b.terrain.grid().far.sample(qb[0] + 5.3, qb[1] - 7.1);
        let got_b = far_at(&bricks, qb).expect("the second area's far field");
        assert!((got_b - want_b).abs() < 0.01, "the second area's far field {got_b} m, its own {want_b} m");
        for q in [qa, qb] {
            let mid = fa.cell(q[0], q[1], MID_LEVEL);
            assert!(!bricks.distant(mid).unwrap().parts.is_empty(), "the middle view of {}", mid.token());
            assert!(!bricks.distant(mid.parent(FAR_LEVEL)).unwrap().parts.is_empty(), "the far view of {}", mid.parent(FAR_LEVEL).token());
        }
        let head = bricks.head_of_cell(mid_a).unwrap();
        assert_eq!(head.places.iter().filter(|p| p.start.is_some()).count(), 2, "{:?}", head.places);
        // (a jump: each area's place found in the folder, wherever it is in the level-5
        // cell; 20 km from both, no ground)
        let af = crate::world_store::AreaFrame { name: AREA.into(), frame: bricks.frame, bricks: Arc::new(bricks.brick_cells()) };
        for (p, q) in [(pa, qa), (pb, qb)] {
            let (n, at) = crate::globe_jump::area_for(std::slice::from_ref(&af), [p.0, p.1]).expect("a place of an area");
            assert_eq!(n, AREA);
            assert!((at[0] - q[0]).hypot(at[1] - q[1]) < 1e-3, "{at:?} against {q:?}");
        }
        let gap = ta.local_to_latlon(qa[0] + 20_000.0, qa[1] + 20_000.0);
        assert!(crate::globe_jump::area_for(std::slice::from_ref(&af), gap).is_none(), "a place with no brick");
        for area in [&a, &b] {
            let cells = world::tile_cells(&area.scene);
            let g = area.terrain.grid();
            for &c in [cells[0], cells[cells.len() / 2], cells[cells.len() - 1]].iter() {
                let t = bricks.tile_scene(c).unwrap();
                let terrain = SceneTerrain::new(&t);
                let bb = fa.bbox(c);
                for (x, z) in [(0.5 * (bb[0] + bb[1]), 0.5 * (bb[2] + bb[3])), (bb[0] + 7.3, bb[2] + 11.1), (bb[1] - 5.9, bb[3] - 3.7)] {
                    if x > g.x0 + 4.0 && x < g.x_max() - 4.0 && z > g.z0 + 4.0 && z < g.z_max() - 4.0 {
                        let (want, got) = (g.sample(x, z), terrain.grid().sample(x, z));
                        assert!((want - got).abs() < 0.01, "felt tile {} at ({x:.0}, {z:.0}): ground {got} m, the area's {want} m", c.token());
                    }
                }
                for tr in area.scene.trees.iter().filter(|tr| fa.cell(tr.p[0] as f64, tr.p[2] as f64, TILE_LEVEL) == c) {
                    assert!(t.trees.contains(tr), "felt tile {}: the tree at {:?} not in place", c.token(), tr.p);
                }
                bricks.build_chunks(c, true).unwrap();
                bricks.distant(c.parent(MID_LEVEL)).unwrap();
            }
        }
        // (an area across the edge between brick X and its neighbour Y, and another across it
        // from Y's side, each a grid of its own: Y baked from the second beside X from the
        // first meets it node for node)
        let x = fa.cell(ta.latlon_to_local(pa.0, pa.1)[0], ta.latlon_to_local(pa.0, pa.1)[1], BRICK_LEVEL);
        let y = Cell { i: x.i + 1, ..x };
        let (cx, cy) = (fa.corners(x), fa.corners(y));
        let shared: Vec<[f64; 2]> = cx.iter().filter(|p| cy.iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-3)).copied().collect();
        assert_eq!(shared.len(), 2, "bricks {} and {} share an edge", x.token(), y.token());
        let q = [0.5 * (shared[0][0] + shared[1][0]), 0.5 * (shared[0][1] + shared[1][1])];
        let mid = |c: [[f64; 2]; 4]| [c.iter().map(|p| p[0]).sum::<f64>() / 4.0, c.iter().map(|p| p[1]).sum::<f64>() / 4.0];
        let toward = |m: [f64; 2]| {
            let (dx, dz) = (m[0] - q[0], m[1] - q[1]);
            let l = dx.hypot(dz);
            [q[0] + 300.0 * dx / l, q[1] + 300.0 * dz / l]
        };
        // (one road across the edge at its middle, the same 300 m in both)
        let across = {
            let (m, n) = (mid(cx), mid(cy));
            let l = (n[0] - m[0]).hypot(n[1] - m[1]);
            (q, [(n[0] - m[0]) / l, (n[1] - m[1]) / l], 150.0)
        };
        let (e, he, fe) = made_up_area(ta, toward(mid(cx)), 1024.0, false, across);
        // (the second's ground overlapping the first's and holding Y whole with its margins)
        let by = fa.bbox(y);
        let (w, hw, fw) = made_up_area(ta, mid(cy), (by[1] - by[0]).max(by[3] - by[2]) + 800.0, false, across);
        let (ge, gw) = (&e.scene.grid.fine, &w.scene.grid.fine);
        assert!(ge.x0 != gw.x0 || ge.z0 != gw.z0, "the two grids start at one place");
        let edge = scratch("two-areas-edge");
        bake_road(&e, &he, &fe, &edge, None).unwrap();
        let said = bake_road(&w, &hw, &fw, &edge, Some(&[y])).unwrap();
        // (the same data on both sides; the first area's ground ends inside X, so the
        // second holds nodes there the first does not)
        assert!(said.contains("borders: 1 with published bricks") && said.contains("ground max 0.000 m") && said.contains("road samples moved 0, renumbered 0; on one side only: nothing else") && said.contains("road line max 0.000 m"), "{said}");
        assert!(said.lines().filter(|l| l.starts_with("border-json {")).count() >= 1, "{said}");
        // (each difference on the border measured: the ground as built and as measured, its
        // holes, the land cover, the roads' heights, line and widths, a road on one side
        // only, samples moved or renumbered, and whole things)
        {
            let bricks = Bricks::open_uncached(&edge).unwrap();
            let read = |c: Cell| border::held(&bricks.object(BKind::Brick, c).unwrap().unwrap(), &bricks.object(BKind::Heights, c).unwrap().unwrap()).unwrap();
            let (sx, sy) = (read(x), read(y));
            let measure = |o: &border::Held| border::border(&fa, x, &sx, y, o);
            let base = measure(&sy);
            let held_alike = |b: &border::Border| border::Border { ground_one_side: 0, cover_one_side: 0, ..b.clone() }.same();
            assert!(held_alike(&base) && base.ground_one_side > 0, "{}", base.say());
            assert!(base.ground.count > 1000 && base.road_line.count > 10, "{base:?}");
            // (the ground compared over the 128 m each brick holds of the other's, the roads
            // over 48 m)
            let deep = |p: [f64; 2]| world::near_cell(&fa, x, p[0], p[1], BRICK_GROUND_MARGIN) && world::depth_in(&fa, x, p[0], p[1]) > 100.0;
            assert!(border::nodes(&sx.ground).any(|(_, _, p)| deep(p) && world::near_cell(&fa, y, p[0], p[1], BRICK_GROUND_MARGIN)), "no node 100 m inside X within Y's ground margin");
            let mut o = sy.clone();
            o.ground.map_values(|h| h + 0.04);
            o.measured.map_values(|h| h + 0.03);
            let b = measure(&o);
            assert!((b.ground.most - 0.04).abs() < 0.002 && (b.ground.typical - 0.04).abs() < 0.002 && (b.measured.most - 0.03).abs() < 0.002 && !held_alike(&b), "ground higher: {}", b.say());
            // (a hole in one side's ground: its nodes counted, not the same)
            let mut o = sy.clone();
            let g = &sy.ground;
            let mut holed = Lattice::new(g.x0, g.z0, g.cell, g.nx, g.nz, g.tile);
            let gone = g.tiles().find(|&(ti, tk)| {
                let (is, ks) = g.tile_nodes(ti, tk);
                let p = g.pos(is.start, ks.start);
                world::near_cell(&fa, x, p[0], p[1], 8.0) && world::near_cell(&fa, y, p[0], p[1], 8.0) && border::node(&sx.ground, p[0], p[1]).is_some()
            });
            let gone = gone.expect("a tile of Y's ground on the border");
            for (ti, tk) in g.tiles().filter(|t| *t != gone) {
                holed.add_tile(ti, tk);
                holed.tile_values_mut(ti, tk).unwrap().copy_from_slice(g.tile_values(ti, tk).unwrap());
            }
            o.ground = holed;
            let b = measure(&o);
            assert!(b.ground_one_side > base.ground_one_side && b.ground.most == 0.0, "a hole: {}", b.say());
            // (lattices on other nodes: said, no node compared)
            let mut o = sy.clone();
            o.ground.x0 += 1.0;
            let b = measure(&o);
            assert!(!b.nodes_meet && b.say().contains("lie elsewhere") && b.json(x, y).contains("\"nodes_meet\": false"), "{}", b.say());
            let mut o = sy.clone();
            o.scene.cover.cells.map_values(|v| v + 1.0);
            let b = measure(&o);
            assert!(b.cover > 0 && !held_alike(&b), "land cover: {}", b.say());
            let mut o = sy.clone();
            o.scene.roads.iter_mut().flat_map(|r| r.samples.iter_mut()).for_each(|q| {
                q.y += 0.07;
                q.p = [q.p[0] + 0.06 * q.n[0], q.p[1] + 0.06 * q.n[1]];
                q.hw[0] += 0.05;
            });
            let b = measure(&o);
            assert!((b.road_height.most - 0.07).abs() < 1e-6 && (b.road_line.most - 0.06).abs() < 1e-3 && (b.road_line.typical - 0.06).abs() < 1e-3 && (b.widths - 0.05).abs() < 1e-3, "road moved: {}", b.say());
            assert!(b.samples_moved > 0 && b.samples_renumbered == 0, "the samples moved: {}", b.say());
            use m7_scene::format::RoadPiece;
            let changes: [(&str, fn(&mut RoadPiece)); 3] = [("first sample", |p| p.first += 1), ("first station", |p| p.s0 += 1.0), ("last station", |p| p.s1 += 1.0)];
            for (what, change) in changes {
                let mut o = sy.clone();
                o.scene.world.roads.iter_mut().for_each(change);
                let b = measure(&o);
                assert!(b.samples_renumbered > 0 && b.samples_moved == 0 && b.roads_one_side.is_empty() && b.road_line.most == 0.0, "{what}: {}", b.say());
            }
            let mut o = sy.clone();
            o.scene.world.roads.iter_mut().for_each(|p| p.id ^= 1);
            let b = measure(&o);
            assert!(b.roads_one_side.len() == 2 && b.say().contains("roads on one side only 2"), "renumbered: {}", b.say());
            // Things: one more of each on one side; a tree of another kind and a building
            // with another roof on one side (each counted on both).
            let thing = |w: &str| border::THINGS.iter().position(|t| *t == w).unwrap();
            let tree = m7_scene::format::Tree { p: [q[0] as f32, 0.0, q[1] as f32], height: 8.0, kind: 0 };
            let house = m7_scene::format::Building { pts: vec![[q[0] - 3.0, q[1] - 3.0], [q[0] + 3.0, q[1] - 3.0], [q[0] + 3.0, q[1] + 3.0], [q[0] - 3.0, q[1] + 3.0]], foot: 0.0, floor: 0.0, height: 6.0, roof: 0, roof_h: 0.0, ridge: 0.0, wall_rgb: [0; 3], roof_rgb: [0; 3] };
            let mut o = sy.clone();
            o.scene.world.parked.push(m7_scene::format::ParkedRec { kind: 0, c: q, yaw: 0.0 });
            o.scene.trees.push(tree);
            o.scene.buildings.push(house.clone());
            o.scene.walls.push(m7_scene::format::Wall { pts: vec![q, [q[0] + 5.0, q[1]]], foot: vec![0.0; 2], top: vec![1.0; 2], thick: 0.3, kind: 0 });
            let b = measure(&o);
            for w in ["parked vehicles", "trees", "buildings", "walls"] {
                assert_eq!(b.things[thing(w)], 1, "{w}: {}", b.say());
            }
            assert!(b.json(x, y).contains("\"trees\": 1") && b.json(x, y).contains(&format!("\"neighbour\": \"{}\"", y.token())), "{}", b.json(x, y));
            let (mut a2, mut o) = (sx.clone(), sy.clone());
            a2.scene.trees.push(tree);
            a2.scene.buildings.push(house.clone());
            o.scene.trees.push(m7_scene::format::Tree { kind: 2, ..tree });
            o.scene.buildings.push(m7_scene::format::Building { roof: 1, wall_rgb: [9; 3], ..house.clone() });
            let b = border::border(&fa, x, &a2, y, &o);
            assert_eq!((b.things[thing("trees")], b.things[thing("buildings")]), (2, 2), "{}", b.say());
            // (a vehicle a brick places itself, missing from the other side's record of it)
            let into_y = {
                let m = mid(cy);
                let l = (m[0] - q[0]).hypot(m[1] - q[1]);
                [q[0] + 4.0 * (m[0] - q[0]) / l, q[1] + 4.0 * (m[1] - q[1]) / l]
            };
            let mut o = sy.clone();
            let mut v = o.park.first().copied().unwrap_or(crate::parking::Parked { kind: crate::vehicles::VehicleKind::ALL[0], colour: 0, c: into_y, yaw: 0.0, pos: [0.0; 3], rot: bevy::prelude::Quat::IDENTITY, area: crate::parking::Area::Street, road: 0 });
            v.c = into_y;
            o.park.push(v);
            let b = measure(&o);
            assert_eq!(b.things[thing("parked vehicles against their brick's own")], 1, "{}", b.say());
            // (two like trees on one side, one on the other: one apart)
            let (mut a2, mut o) = (sx.clone(), sy.clone());
            a2.scene.trees.extend([tree, tree]);
            o.scene.trees.push(tree);
            assert_eq!(border::border(&fa, x, &a2, y, &o).things[thing("trees")], 1);
            // (a town sign naming one place under another number in each brick: the same;
            // naming another place: apart; a milestone by its figure; a no-exit sign by its
            // place, whatever its street's index in the whole scene)
            use m7_scene::format::{prop, Prop};
            let sign = Prop { kind: prop::TOWN_IN, p: [q[0], 0.0, q[1]], yaw: 0.0, value: 0.0 };
            let (kx, ky) = (sx.look.places.len() as u32 + 10, sy.look.places.len() as u32 + 20);
            let signs = |nx: &str, ny: &str, kind: u8, vx: f32, vy: f32| {
                let (mut a2, mut o) = (sx.clone(), sy.clone());
                a2.look.places.push((kx, nx.into()));
                o.look.places.push((ky, ny.into()));
                a2.scene.props.push(Prop { kind, value: vx, ..sign });
                o.scene.props.push(Prop { kind, value: vy, ..sign });
                border::border(&fa, x, &a2, y, &o).things[thing("props")]
            };
            assert_eq!(signs("Somewhere", "Somewhere", prop::TOWN_IN, kx as f32, ky as f32), 0, "a sign under two numbers");
            assert_eq!(signs("Somewhere", "Elsewhere", prop::TOWN_IN, kx as f32, ky as f32), 2, "signs naming two places");
            assert_eq!(signs("Somewhere", "Somewhere", prop::MILESTONE, kx as f32, ky as f32), 2, "milestones carry figures, not places");
            assert_eq!(signs("Somewhere", "Somewhere", prop::NO_EXIT, 17.0, 230.0), 0, "a no-exit sign");
            // (a structure on one road under another index in each brick: the same; another
            // structure: apart)
            let band = |p: [f64; 2]| world::near_cell(&fa, x, p[0], p[1], BRICK_MARGIN) && world::near_cell(&fa, y, p[0], p[1], BRICK_MARGIN);
            let ix = sx.scene.roads.iter().position(|r| r.samples.iter().any(|q| band(q.p))).expect("a road on the border");
            let id = sx.scene.world.roads[ix].id;
            let iy = sy.scene.world.roads.iter().position(|p| p.id == id).expect("the road in Y");
            let st: Vec<f64> = sx.scene.roads[ix].samples.iter().filter(|q| band(q.p)).map(|q| q.s).collect();
            let bridge = m7_scene::format::Structure { kind: m7_scene::format::StructKind::Bridge, road: ix as u32, s: [st[0], st[st.len() - 1]], half: [4.0, 4.0], height: 1.0, piers: Vec::new(), name: "b".into() };
            let structures = |half: f64| {
                let (mut a2, mut o) = (sx.clone(), sy.clone());
                let mut far = o.scene.roads[iy].clone();
                far.samples.iter_mut().for_each(|q| q.p = [q.p[0] + 1e5, q.p[1]]);
                o.scene.roads.insert(0, far);
                o.scene.world.roads.insert(0, m7_scene::format::RoadPiece { id: u32::MAX, ..o.scene.world.roads[iy] });
                o.scene.structures.iter_mut().for_each(|s| s.road += 1);
                assert_ne!(ix, iy + 1);
                a2.scene.structures.push(bridge.clone());
                o.scene.structures.push(m7_scene::format::Structure { road: iy as u32 + 1, half: [half, 4.0], ..bridge.clone() });
                border::border(&fa, x, &a2, y, &o).things[thing("structures")]
            };
            assert_eq!(structures(4.0), 0, "a structure under two indices");
            assert_eq!(structures(5.0), 2, "another structure");
            // (a porch on one side only; the core kept by one side only, where the other holds
            // a building within its reach, and where it holds none)
            let (mut a2, mut o) = (sx.clone(), sy.clone());
            a2.scene.buildings.push(house.clone());
            a2.look.porches.push(world::building_key(&house));
            a2.look.core = Some(crate::scenery_view::Core::at(q));
            o.scene.buildings.push(house.clone());
            o.look.core = None;
            let b = border::border(&fa, x, &a2, y, &o);
            assert_eq!((b.things[thing("church porches")], b.things[thing("village core")], b.things[thing("buildings")]), (1, 1, 0), "{}", b.say());
            o.scene.buildings.clear();
            assert_eq!(border::border(&fa, x, &a2, y, &o).things[thing("village core")], 0, "a core beyond the other side's buildings");
            // (a railway line 80 m into X, beyond 32 m of Y and within 128 m; a paved patch
            // 40 m in, within 48 m: each on one side only)
            let into_x = |d: f64| {
                let m = mid(cx);
                let l = (m[0] - q[0]).hypot(m[1] - q[1]);
                [q[0] + d * (m[0] - q[0]) / l, q[1] + d * (m[1] - q[1]) / l]
            };
            let (r, pp) = (into_x(80.0), into_x(40.0));
            assert!(!world::near_cell(&fa, y, r[0], r[1], BRICK_MARGIN) && world::near_cell(&fa, y, r[0], r[1], world::RAIL_MARGIN), "the railway's place");
            assert!(!world::near_cell(&fa, y, pp[0] + 1.0, pp[1] + 1.0, BRICK_MARGIN) && world::near_cell(&fa, y, pp[0], pp[1], world::PAVING_MARGIN), "the patch's place");
            let mut o = sy.clone();
            o.scene.railway.push(m7_scene::format::Line3 { pts: vec![[r[0], 0.0, r[1]], [r[0] + 1.0, 0.0, r[1] + 1.0]] });
            o.scene.patches.push(m7_scene::format::Patch { x0: pp[0], z0: pp[1], cell: 1.0, nx: 2, nz: 2, h: vec![0.0; 4], sdf: vec![0.0; 4], blend: 1.0, kerb: vec![0.0; 4] });
            let b = measure(&o);
            assert_eq!((b.things[thing("railway")], b.things[thing("paved patches")]), (1, 1), "{}", b.say());
            // (a hole in one side's land cover: its nodes counted)
            let mut o = sy.clone();
            let g = &sy.scene.cover.cells;
            let mut holed = Lattice::new(g.x0, g.z0, g.cell, g.nx, g.nz, g.tile);
            let gone = g.tiles().find(|&(ti, tk)| {
                let (is, ks) = g.tile_nodes(ti, tk);
                let p = g.pos(is.start, ks.start);
                world::near_cell(&fa, x, p[0], p[1], 8.0) && world::near_cell(&fa, y, p[0], p[1], 8.0) && border::node(&sx.scene.cover.cells, p[0], p[1]).is_some()
            });
            let gone = gone.expect("a tile of Y's land cover on the border");
            for (ti, tk) in g.tiles().filter(|t| *t != gone) {
                holed.add_tile(ti, tk);
                holed.tile_values_mut(ti, tk).unwrap().copy_from_slice(g.tile_values(ti, tk).unwrap());
            }
            o.scene.cover.cells = holed;
            let b = measure(&o);
            assert!(b.cover_one_side > base.cover_one_side && b.cover == 0, "a hole in the land cover: {}", b.say());
            // (the land cover on other nodes: said)
            let mut o = sy.clone();
            o.scene.cover.cells.x0 += 1.0;
            let b = measure(&o);
            assert!(!b.nodes_meet && b.say().contains("the land cover's nodes lie elsewhere") && b.ground.count > 0, "{}", b.say());
        }
        // (the second baked again 25 cm higher over Y alone: the bake goes ahead, the border
        // with X measured, X's bytes as they were)
        {
            let (w2, hw2) = raised(&w, &hw, 0.25);
            let before = rows(&edge);
            let said = bake_road(&w2, &hw2, &fw, &edge, Some(&[y])).unwrap();
            assert!(said.contains(&format!("{} beside published {}: ground max 0.25", y.token(), x.token())), "{said}");
            let after = rows(&edge);
            for k in before.keys().filter(|k| k.0 != y.id() && matches!(k.1, BKind::Brick | BKind::Heights)) {
                assert_eq!(before.get(k), after.get(k), "a brick not baked changed: {}", Cell::from_id(k.0).unwrap().token());
            }
        }
        // (an area in the frame of the level-5 cell beside, its bricks in the one the folder
        // holds: refused, the folder as it was)
        let tc = Tangent::cells(ta.lat0 + 2.5, ta.lon0);
        let fc = S2Frame::of(&tc);
        assert!(!same_frame(&fc, &fa));
        let qc = fc.local_of(fa.xyz(qa[0], qa[1]));
        let (d, hd, fd) = made_up_area(tc, qc, 512.0, false, (qc, [1.0, 0.0], 1e6));
        let before = rows(&root);
        let err = bake_road(&d, &hd, &fd, &root, None).unwrap_err();
        assert!(err.contains(&format!("in level-5 cell {}", fa.cell(qa[0], qa[1], bricks::LIST_LEVEL).token())), "{err}");
        assert_eq!(rows(&root), before);
        let _ = (std::fs::remove_dir_all(&root), std::fs::remove_dir_all(&edge));
    }

    /// Bricks read back to the felt tiles of the area (the ground node for node), and their
    /// pictures are the area's, for bricks spread over the road; the same bake twice gives
    /// the same objects.
    #[test]
    #[ignore = "needs tusa-cefalu.m7scene and .heights in $M7_SCENES (the coast road baked with m7-bake --scene tusa-cefalu); takes minutes"]
    fn bricks_read_back_and_draw_as_the_area() {
        let (road, heights, f, face) = area().expect("tusa-cefalu.m7scene and .heights in $M7_SCENES");
        let (a, b) = (scratch("a"), scratch("b"));
        bake_road(&road, &heights, &f, &a, None).unwrap();
        bake_road(&road, &heights, &f, &b, None).unwrap();
        let (ra, rb) = (rows(&a), rows(&b));
        let other: Vec<String> = ra.keys().chain(rb.keys()).filter(|k| ra.get(k) != rb.get(k)).map(|k| format!("{} {:?}", Cell::from_id(k.0).unwrap().token(), k.1)).collect();
        assert!(other.is_empty(), "the same bake twice gives other objects: {other:?}");
        let bricks = Bricks::open_uncached(&a).unwrap();
        let cells = world::tile_cells(&road.scene);
        let keys = world::road_keys(&road.scene);
        let parked = crate::parking::for_road(&road);
        let sh_low = road_view::with_low(true, || road_view::shared(&road.terrain, &road.scene));
        let sh_full = road_view::with_low(false, || road_view::shared(&road.terrain, &road.scene));
        let sample = [cells[0], cells[cells.len() / 3], cells[cells.len() / 2], cells[cells.len() - 1]];
        for &c in sample.iter() {
            // (inside its brick a felt tile is the whole's cut; at the brick's edge, the cut of
            // the brick's)
            let inner = {
                let (t, k) = (world::grow(f.bbox(c), world::MARGIN), f.bbox(c.parent(BRICK_LEVEL)));
                t[0] >= k[0] && t[1] <= k[1] && t[2] >= k[2] && t[3] <= k[3]
            };
            let mut cut = if inner {
                let mut t = world::cut(&road.scene, c, "", 0);
                world::keyed_pieces(&mut t, &keys);
                t
            } else {
                let mut b = world::cut_in(&road.scene, c.parent(BRICK_LEVEL), "", 0, BRICK_MARGIN, BRICK_GROUND_MARGIN);
                world::keyed_pieces(&mut b, &keys);
                world::recut(&b, c, world::MARGIN)
            };
            let bb = f.bbox(c);
            let m = world::MARGIN;
            cut.world.parked = parked
                .iter()
                .filter(|p| p.c[0] >= bb[0] - m && p.c[0] <= bb[1] + m && p.c[1] >= bb[2] - m && p.c[1] <= bb[3] + m)
                .map(|p| m7_scene::format::ParkedRec { kind: crate::vehicles::VehicleKind::ALL.iter().position(|k| *k == p.kind).unwrap_or(0) as u8, c: p.c, yaw: p.yaw })
                .collect();
            let (want, got) = (normalised(cut), normalised(bricks.tile_scene(c).unwrap()));
            assert!(want.to_bytes() == got.to_bytes(), "brick {}: {} differ", c.token(), what_differs(&want, &got));
        }
        for &c in sample.iter() {
            for (low, sh) in [(true, &sh_low), (false, &sh_full)] {
                let from_area = brick_pictures(&road, sh, &f, face, c, low);
                let from_brick = bricks.build_chunks(c, low).unwrap();
                // (the pieces deeper than `world::MARGIN` inside their brick: nearer its edge
                // the brick holds only `BRICK_MARGIN` of what lies beyond)
                let deep = |k: &(u32, u32)| {
                    let kc = Cell { face, level: CHUNK_LEVEL, i: k.0, j: k.1 };
                    f.corners(kc).iter().map(|p| world::depth_in(&f, c.parent(BRICK_LEVEL), p[0], p[1])).fold(f64::INFINITY, f64::min) >= world::MARGIN
                };
                let sums = |m: &BTreeMap<(u32, u32), MeshObject>| m.iter().filter(|(k, _)| deep(k)).map(|(k, o)| (*k, MeshObject::checksum(&o.to_bytes()))).collect::<Vec<_>>();
                assert_eq!(sums(&from_area), sums(&from_brick), "brick {} at {} geometry: pictures differ", c.token(), if low { "low" } else { "full" });
            }
        }
        let _ = (std::fs::remove_dir_all(&a), std::fs::remove_dir_all(&b));
    }

    pub(crate) fn copy_dir(from: &Path, to: &Path) {
        for e in std::fs::read_dir(from).unwrap().flatten() {
            let t = to.join(e.file_name());
            if e.file_type().unwrap().is_dir() {
                std::fs::create_dir_all(&t).unwrap();
                copy_dir(&e.path(), &t);
            } else {
                std::fs::copy(e.path(), &t).unwrap();
            }
        }
    }

    /// A tree moved by a metre changes only the bricks within the margin of it (in both
    /// places), nothing coarse; and baked into the folder of the bake before, the borders
    /// with the bricks it does not make are measured.
    #[test]
    #[ignore = "needs tusa-cefalu.m7scene and .heights in $M7_SCENES (the coast road baked with m7-bake --scene tusa-cefalu); takes minutes"]
    fn an_edit_changes_only_the_bricks_round_it() {
        let (road, heights, f, _) = area().expect("tusa-cefalu.m7scene and .heights in $M7_SCENES");
        let a = scratch("edit-a");
        bake_road(&road, &heights, &f, &a, None).unwrap();
        let mut scene = road.scene.clone();
        let k = scene.trees.len() / 2;
        let was = scene.trees[k].p;
        scene.trees[k].p[0] += 1.0;
        let now = scene.trees[k].p;
        let terrain = Arc::new(SceneTerrain::new(&scene));
        // (from the same file: the parking rows beside it fill the same marked rows)
        let edited = RoadScene { scene, terrain, path: road.path.clone(), file: Default::default() };
        // (rebaked over the bake before, as an edit is published: a copy of it)
        let b = scratch("edit-b");
        std::fs::create_dir_all(&b).unwrap();
        copy_dir(&a, &b);
        bake_road(&edited, &heights, &f, &b, None).unwrap();
        let (ra, rb) = (rows(&a), rows(&b));
        let mut kinds: Vec<(Cell, BKind)> = ra.iter().filter(|(k, v)| rb.get(k) != Some(v)).map(|(k, _)| (Cell::from_id(k.0).unwrap(), k.1)).collect();
        kinds.extend(rb.keys().filter(|k| !ra.contains_key(k)).map(|k| (Cell::from_id(k.0).unwrap(), k.1)));
        let mut changed: Vec<Cell> = kinds.iter().map(|k| k.0).collect();
        changed.sort();
        changed.dedup();
        assert!(!changed.is_empty(), "the edit changed nothing");
        for c in &changed {
            assert_eq!(c.level, BRICK_LEVEL, "a coarse cell changed: {}", c.token());
            // (within the margin of the tree, or of a parked vehicle placed otherwise round it:
            // a vehicle's length and the gaps kept round it, with room, estimate)
            let near = |p: [f32; 3]| world::near_cell(&f, *c, p[0] as f64, p[2] as f64, BRICK_MARGIN + 50.0);
            if !(near(was) || near(now)) {
                let (oa, ob) = (Bricks::open_uncached(&a).unwrap(), Bricks::open_uncached(&b).unwrap());
                let which: Vec<String> = kinds.iter().filter(|k| k.0 == *c).map(|k| format!("{:?}", k.1)).collect();
                let (xa, xb) = (oa.object(BKind::Brick, *c).unwrap(), ob.object(BKind::Brick, *c).unwrap());
                let (tags, why) = match (xa, xb) {
                    (Some(xa), Some(xb)) => (
                        xa.sections.iter().zip(&xb.sections).filter(|(p, q)| p != q).map(|(p, _)| String::from_utf8_lossy(&p.0).into_owned()).collect::<Vec<_>>(),
                        match (xa.get(SCEN).map(Scene::from_bytes), xb.get(SCEN).map(Scene::from_bytes)) {
                            (Some(Ok(p)), Some(Ok(q))) => what_differs(&p, &q),
                            _ => String::new(),
                        },
                    ),
                    (xa, xb) => (Vec::new(), format!("brick before {}, after {}", xa.is_some(), xb.is_some())),
                };
                panic!("brick {} changed ({which:?}), beyond the margin of the tree: sections {tags:?} ({why})", c.token());
            }
        }
        // The edit baked as a section over the bake before: with every changed brick, its
        // borders are the same; without one of them beside another, that border's trees
        // differ, and the report names it.
        let s = changed.clone();
        let said = bake_road(&edited, &heights, &f, &a, Some(&s)).unwrap();
        assert!(said.contains(" 0 differing"), "{said}");
        let c = scratch("edit-c");
        bake_road(&road, &heights, &f, &c, None).unwrap();
        if let Some(&x) = changed.iter().find(|x| x.neighbours().into_iter().flatten().any(|n| changed.contains(&n))) {
            let part: Vec<Cell> = changed.iter().copied().filter(|&y| y != x).collect();
            let said = bake_road(&edited, &heights, &f, &c, Some(&part)).unwrap();
            // (the tree moved by a metre on the border with X: one or two trees on one side only
            // (where it was, where it is), the ground and the roads the same)
            let line = said.lines().find(|l| l.starts_with("border-json") && l.contains(&format!("\"neighbour\": \"{}\"", x.token())) && !l.contains("\"trees\": 0")).unwrap_or_else(|| panic!("no border with {} naming the tree: {said}", x.token()));
            assert!((line.contains("\"trees\": 1,") || line.contains("\"trees\": 2,")) && line.contains("\"ground\": {\"max\": 0.0000") && line.contains("\"road_line\": {\"max\": 0.0000") && line.contains("\"roads_one_side\": []"), "{line}");
        }
        let _ = std::fs::remove_dir_all(&c);
        let _ = (std::fs::remove_dir_all(&a), std::fs::remove_dir_all(&b));
    }
}

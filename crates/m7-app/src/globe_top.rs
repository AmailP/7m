//! The globe's map: pictures of the world's cells from straight above
//! (`m7_scene::topview`; docs/superpowers/specs/2026-12-19-world-globe-design.md, 11).
//!
//! - [`bake`], `7m --bake-top DIR`: every tile of a
//!   folder of scene bricks drawn from its own brick (`Bricks::draw_from_above`), then
//!   each coarser cell's picture from the ones below it. The pictures and their lists lie
//!   in the map's set (`osm/<level>/<token>.<checksum>.top.m7p`, `osm/5/<token>.top.m7l`),
//!   written as `Made` says. No window, no graphics card: the same bytes on every
//!   machine. The level-9 pictures are put together from several bricks', so it is run
//!   last, on the finished folder.
//! - [`Tops`]: the pictures the globe has in memory. A picture is read (from the folder,
//!   or fetched and kept in the cache) on a thread of its own when its cell comes into
//!   view at the zoom its level suits, and let go when many others have been wanted since.

use crate::globe_world::{Folder, Listing, Reader};
use crate::world_bake::{DIR_LEVEL, FAR_LEVEL, MID_LEVEL};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use m7_scene::s2cell::Cell;
use m7_scene::topview::{Canvas, Form, Made, TopList, TopPicture, SIZE};
use m7_scene::world::TILE_LEVEL;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// The levels pictures are made for: tiles, mids, fars.
pub const LEVELS: [u8; 3] = [TILE_LEVEL, MID_LEVEL, FAR_LEVEL];

/// Chunk draw groups left out of the picture: lamps (11), the shallow-water band (12),
/// verge tufts and delineators (13): too small to see, or drawn over the sea only.
fn drawn_group(g: u8) -> bool {
    !matches!(g, 11..=13)
}

/// What a bake wrote: per level the pictures and their bytes.
#[derive(Default, Debug, PartialEq)]
pub struct Baked {
    pub pictures: [usize; 3],
    pub bytes: [usize; 3],
    /// The level-5 cells' lists of pictures written.
    pub lists: usize,
    /// Tiles with nothing to draw (no picture written).
    pub empty: usize,
    /// Older pictures and lists removed (not of this bake).
    pub removed: usize,
}

/// Bake the pictures of a folder of scene bricks. `folder`: the bricks' folder or one
/// holding it (`world_fetch::version_root`). `made`: how the pictures are made (None:
/// `Made::default`).
pub fn bake(folder: &Path, made: Option<Made>) -> Result<Baked, String> {
    let root = crate::world_fetch::version_root(folder);
    if !crate::world_fetch::holds_bricks(&root) {
        return Err(format!("{}: no scene bricks: nothing to picture", root.display()));
    }
    let all: Listing = crate::globe_world::list(&Folder(root.clone()));
    bake_bricks(&root, &all, made.unwrap_or_default())
}

fn put_file(root: &Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let file = root.join(rel);
    std::fs::create_dir_all(file.parent().unwrap())
        .map_err(|e| format!("{}: {e}", file.display()))?;
    std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))
}

/// The pictures of a folder of scene bricks: each tile's from its own brick
/// (`Bricks::draw_from_above`), each brick's from its tiles', each level-9 cell's from its
/// bricks'; one list for each level-5 cell. In the map's set (`osm/`).
fn bake_bricks(root: &Path, all: &Listing, made: Made) -> Result<Baked, String> {
    if let Some(e) = all.unread.first() {
        return Err(e.clone());
    }
    let regions = crate::world_bricks::regions(root)?;
    // (a list the regions left out as unreadable: its cell's pictures would be removed)
    let read = |rel: &str| std::fs::read(root.join(rel)).map_err(|e| format!("{}: {e}", root.join(rel).display()));
    let mut of: BTreeMap<Cell, u64> = BTreeMap::new();
    for c in m7_scene::bricks::index_of(&read(m7_scene::bricks::INDEX)?)? {
        let rel = m7_scene::bricks::List::path(c);
        let b = read(&rel)?;
        m7_scene::bricks::List::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
        if !regions.iter().any(|r| r.cells.contains(&c)) {
            return Err(format!("{rel}: its bricks could not be opened"));
        }
        of.insert(c, m7_scene::format::fnv1a(&b));
    }
    // The tiles by level-9 cell: one such cell's pictures are in memory at a time.
    let mut groups: BTreeMap<Cell, Vec<(usize, Cell)>> = BTreeMap::new();
    for (k, r) in regions.iter().enumerate() {
        for b in r.brick_cells().into_iter().filter_map(Cell::from_id) {
            groups.entry(b.parent(FAR_LEVEL)).or_default().extend(b.children(TILE_LEVEL - b.level).map(|t| (k, t)));
        }
    }
    let mut out = Baked::default();
    let set = root.join(m7_scene::bricks::OSM);
    let mut written: HashSet<String> = HashSet::new();
    let mut lists: BTreeMap<Cell, Vec<(Cell, u64)>> = BTreeMap::new();
    for todo in groups.values() {
        // (on every core)
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done: Mutex<Vec<Result<TopPicture, String>>> = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(todo.len()) {
                s.spawn(|| loop {
                    let Some(&(k, c)) = todo.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
                    let mut canvas = Canvas::new(c, regions[k].frame, SIZE);
                    let p = regions[k].draw_from_above(c, &mut canvas, drawn_group).map(|()| canvas.finish());
                    done.lock().unwrap().push(p);
                });
            }
        });
        let mut below: BTreeMap<Cell, TopPicture> = BTreeMap::new();
        for p in done.into_inner().unwrap() {
            let p = p?;
            if p.is_empty() {
                out.empty += 1;
            } else {
                below.insert(p.cell, p);
            }
        }
        for (k, level) in LEVELS.into_iter().enumerate() {
            if k > 0 {
                let mut parents: BTreeMap<Cell, Vec<&TopPicture>> = BTreeMap::new();
                for p in below.values() {
                    parents.entry(p.cell.parent(level)).or_default().push(p);
                }
                below = parents.into_iter().map(|(c, kids)| (c, TopPicture::mosaic(c, kids, SIZE))).collect();
            }
            for p in below.values() {
                // (drawn and put together at full size, made smaller only as it is written)
                let bytes = if made.size == p.size { p.to_bytes(made.form) } else { TopPicture::mosaic(p.cell, [p], made.size).to_bytes(made.form) };
                let sum = TopPicture::checksum(&bytes);
                let rel = TopPicture::path(p.cell, sum);
                put_file(&set, &rel, &bytes)?;
                written.insert(rel);
                out.pictures[k] += 1;
                out.bytes[k] += bytes.len();
                lists.entry(p.cell.parent(DIR_LEVEL)).or_default().push((p.cell, sum));
            }
        }
    }
    for (cell, mut pictures) in lists {
        pictures.sort();
        let rel = TopList::path(cell);
        let of = *of.get(&cell).ok_or(format!("{cell}: its bricks are in another cell's list"))?;
        put_file(&set, &rel, &TopList { cell, pictures, made: Some((made, of)) }.to_bytes())?;
        written.insert(rel);
        out.lists += 1;
    }
    out.removed = remove_others(&set, &written);
    Ok(out)
}

/// Pictures and lists under `root` that are not of this bake (`written`): gone.
fn remove_others(root: &Path, written: &HashSet<String>) -> usize {
    let mut removed = 0;
    for level in LEVELS.into_iter().chain([DIR_LEVEL]) {
        for e in std::fs::read_dir(root.join(level.to_string())).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let ours = name.ends_with(".top.m7p") || name.ends_with(".top.m7l");
            if ours && !written.contains(&format!("{level}/{name}")) && std::fs::remove_file(e.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// `--top-picture`'s value: `lossless` or `jpeg:QUALITY`, then `,SIDE` when not the full one.
pub fn made_of(v: &str) -> Result<Made, String> {
    let (form, size) = v.split_once(',').map_or((v, SIZE), |(f, s)| (f, s.parse().unwrap_or(0)));
    let form = match form.split_once(':') {
        None if form == "lossless" => Some(Form::Lossless),
        Some(("jpeg", q)) => q.parse().ok().filter(|q| (1..=100).contains(q)).map(Form::Jpeg),
        _ => None,
    };
    let form = form.ok_or(format!("{v:?}: lossless or jpeg:QUALITY (1 to 100), then ,SIDE"))?;
    if size < 64 || SIZE % size != 0 {
        return Err(format!("{v:?}: the side is 64, 128, 256 or {SIZE} pixels"));
    }
    Ok(Made { form, size })
}

/// `7m --bake-top DIR [--top-picture HOW]`: [`bake`], and what it did in words.
pub fn run(folder: &str, how: Option<&str>) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let b = bake(Path::new(folder), how.map(made_of).transpose()?)?;
    let mb = |n: usize| n as f64 / 1e6;
    Ok(format!(
        "{folder}: pictures from above: {} of tiles ({:.1} MB), {} of mid cells ({:.1} MB), {} of far cells ({:.1} MB), in {} lists; {} tiles with nothing to draw; {} older ones removed; {:.1} s",
        b.pictures[0],
        mb(b.bytes[0]),
        b.pictures[1],
        mb(b.bytes[1]),
        b.pictures[2],
        mb(b.bytes[2]),
        b.lists,
        b.empty,
        b.removed,
        t0.elapsed().as_secs_f64()
    ))
}

// ---- The globe's side ----------------------------------------------------------------

/// A cell's pictures are shown when the cell is at least this wide on screen [points]:
/// the finest level that is (a picture is then between half and twice its own size, on a
/// screen of two pixels a point about as it is).
pub const SHOWN_FROM: f64 = 256.0;
/// The coarsest level's pictures are shown from this width already [points].
pub const FAR_FROM: f64 = 64.0;
/// Pictures kept in memory at most (4 bytes a pixel: a megabyte each).
const KEEP: usize = 64;
/// The threads that read pictures.
const READERS: usize = 3;

/// The level whose pictures suit a view, from how wide each level's cells are on screen
/// [points] (`width(level)`).
pub fn level_for(width: impl Fn(u8) -> f64) -> Option<u8> {
    LEVELS
        .into_iter()
        .find(|&l| width(l) >= SHOWN_FROM)
        .or((width(FAR_LEVEL) >= FAR_FROM).then_some(FAR_LEVEL))
}

/// A picture in memory, ready to draw: the cell's patch and its material.
pub struct Shown {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    image: Handle<Image>,
    used: u64,
}

/// The pictures the globe knows and has in memory.
#[derive(Resource, Default)]
pub struct Tops {
    /// The pictures there are, with their checksums (`Listing::pictures`).
    pub sums: BTreeMap<Cell, u64>,
    /// In memory; None: that picture could not be read.
    shown: HashMap<Cell, Option<Shown>>,
    /// Asked of the readers and not shown yet.
    asked: HashSet<Cell>,
    /// To the readers, and what they have read since (`begin` collects it).
    ask: Option<Sender<(Cell, u64)>>,
    got: Option<Mutex<Receiver<(Cell, Option<TopPicture>)>>>,
    read: HashMap<Cell, Option<TopPicture>>,
    tick: u64,
}

impl Tops {
    /// The pictures of a listing, read through `reader` on threads of their own.
    /// None: no reader started.
    pub fn new(reader: Arc<dyn Reader>, l: &Listing) -> Tops {
        if l.pictures.is_empty() {
            return Tops::default();
        }
        let (ask, asked) = channel::<(Cell, u64)>();
        let (give, got) = channel::<(Cell, Option<TopPicture>)>();
        let asked = Arc::new(Mutex::new(asked));
        for _ in 0..READERS {
            let (asked, give, reader) = (asked.clone(), give.clone(), reader.clone());
            // (the pictures lie in the map's set)
            let set = format!("{}/", m7_scene::bricks::OSM);
            std::thread::spawn(move || loop {
                let Ok((c, sum)) = asked.lock().unwrap().recv() else {
                    return;
                };
                let p = reader
                    .whole(&format!("{set}{}", TopPicture::path(c, sum)))
                    .and_then(|b| TopPicture::from_bytes(&b))
                    .ok()
                    .filter(|p| p.cell == c);
                if give.send((c, p)).is_err() {
                    return;
                }
            });
        }
        Tops {
            sums: l.pictures.clone(),
            ask: Some(ask),
            got: Some(Mutex::new(got)),
            ..default()
        }
    }

    /// A new round of drawing: what the readers have read is taken in, and what is asked
    /// for from now on is in use.
    pub fn begin(&mut self) {
        self.tick += 1;
        if let Some(got) = &self.got {
            let got = got.lock().unwrap();
            self.read.extend(got.try_iter());
        }
    }

    /// The cells of a level that have pictures.
    pub fn cells(&self, level: u8) -> impl Iterator<Item = Cell> + '_ {
        self.sums.keys().copied().filter(move |c| c.level == level)
    }

    /// Whether the cell's picture is in memory.
    pub fn has(&self, c: Cell) -> bool {
        self.shown.get(&c).is_some_and(|s| s.is_some())
    }

    /// The picture of a cell. `Ok(None)`: there is none. `Err(())`: it is being read (it
    /// is asked for if it was not): ask again on a later frame. `make_mesh`: the cell's
    /// patch with the picture's 0 to 1 coordinates; `look`: the material that shows an
    /// image.
    #[allow(clippy::result_unit_err)]
    pub fn get(
        &mut self,
        c: Cell,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        make_mesh: impl FnOnce(Cell) -> Mesh,
        look: impl FnOnce(Handle<Image>) -> StandardMaterial,
    ) -> Result<Option<&Shown>, ()> {
        let Some(&sum) = self.sums.get(&c) else {
            return Ok(None);
        };
        if !self.shown.contains_key(&c) {
            let Some(read) = self.read.remove(&c) else {
                if self.asked.insert(c) {
                    if let Some(ask) = &self.ask {
                        let _ = ask.send((c, sum));
                    }
                }
                return Err(());
            };
            self.asked.remove(&c);
            let shown = read.map(|p| {
                let mut image = Image::new(
                    bevy::render::render_resource::Extent3d {
                        width: p.size,
                        height: p.size,
                        depth_or_array_layers: 1,
                    },
                    bevy::render::render_resource::TextureDimension::D2,
                    p.rgba,
                    bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::RENDER_WORLD,
                );
                image.sampler = bevy::image::ImageSampler::linear();
                let image = images.add(image);
                Shown {
                    mesh: meshes.add(make_mesh(c)),
                    material: materials.add(look(image.clone())),
                    image,
                    used: self.tick,
                }
            });
            self.shown.insert(c, shown);
            self.forget(images, meshes, materials);
        }
        let tick = self.tick;
        Ok(self.shown.get_mut(&c).and_then(|s| s.as_mut()).map(|s| {
            s.used = tick;
            &*s
        }))
    }

    /// Let go of the pictures used longest ago, beyond `KEEP` (never one of this round).
    fn forget(
        &mut self,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) {
        let mut held: Vec<(u64, Cell)> = self
            .shown
            .iter()
            .filter_map(|(c, s)| s.as_ref().map(|s| (s.used, *c)))
            .collect();
        if held.len() <= KEEP {
            return;
        }
        held.sort();
        for (used, c) in held.iter().take(held.len() - KEEP) {
            if *used == self.tick {
                break;
            }
            if let Some(Some(s)) = self.shown.remove(c) {
                images.remove(&s.image);
                meshes.remove(&s.mesh);
                materials.remove(&s.material);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_follows_the_zoom() {
        // Widths of a tile on screen; a mid is 4 times as wide, a far 16 times.
        let at = |tile: f64| level_for(|l| tile * (1u32 << (TILE_LEVEL - l)) as f64);
        assert_eq!(at(300.0), Some(TILE_LEVEL));
        assert_eq!(at(255.0), Some(MID_LEVEL));
        assert_eq!(at(64.0), Some(MID_LEVEL));
        assert_eq!(at(63.0), Some(FAR_LEVEL));
        assert_eq!(at(4.0), Some(FAR_LEVEL));
        assert_eq!(at(3.9), None);
    }

    #[test]
    fn how_pictures_are_made_is_read_from_words() {
        let made = |form, size| Ok(Made { form, size });
        assert_eq!(made_of("lossless"), made(Form::Lossless, SIZE));
        assert_eq!(made_of("jpeg:75"), Ok(Made::default()));
        assert_eq!(made_of("jpeg:75,512"), Ok(Made::default()));
        assert_eq!(made_of("lossless,256"), made(Form::Lossless, 256));
        for no in ["", "jpeg", "jpeg:0", "jpeg:101", "png", "lossless:3", "jpeg:75,", "jpeg:75,300", "jpeg:75,1024", "jpeg:75,32"] {
            assert!(made_of(no).is_err(), "{no:?}");
        }
    }

    /// Made-up bricks pictured without loss: each coarser picture is its children's put
    /// together, bit for bit, and a tile whose ground is all there is drawn all over.
    #[test]
    fn a_coarser_picture_is_its_children_s() {
        let base = crate::world_bricks::tests::scratch("mosaic");
        let root = base.join(m7_scene::bricks::FOLDER);
        let t = m7_scene::geo::Tangent::cells(37.98, 14.23);
        let q = t.latlon_to_local(37.98, 14.23);
        let (road, h, f) = crate::world_bricks::tests::made_up_area(t, q, 3072.0, false, (q, [1.0, 0.0], 1e6));
        crate::world_bricks::bake_road(&road, &h, &f, &root, None).unwrap();
        bake(&root, Some(Made { form: Form::Lossless, size: SIZE })).unwrap();
        let reader = Folder(root);
        let l = crate::globe_world::list(&reader);
        let read = |c: Cell| {
            let bytes = reader.whole(&format!("{}/{}", m7_scene::bricks::OSM, TopPicture::path(c, l.pictures[&c]))).unwrap();
            assert_eq!(TopPicture::checksum(&bytes), l.pictures[&c]);
            TopPicture::from_bytes(&bytes).unwrap()
        };
        let tile = f.cell(q[0], q[1], TILE_LEVEL);
        let p = read(tile);
        assert_eq!((p.cell, p.size), (tile, SIZE));
        assert!(p.cover() > 0.99, "{}", p.cover());
        for (above, below) in [(MID_LEVEL, TILE_LEVEL), (FAR_LEVEL, MID_LEVEL)] {
            let c = tile.parent(above);
            let kids: Vec<TopPicture> = l.pictures.keys().filter(|k| k.level == below && c.contains(**k)).map(|k| read(*k)).collect();
            assert!(!kids.is_empty());
            assert!(read(c) == TopPicture::mosaic(c, kids.iter(), SIZE), "the picture of {c} is not its {} children's", kids.len());
        }
        std::fs::remove_dir_all(&base).ok();
    }
}

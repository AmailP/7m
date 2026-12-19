//! Which world the car is in: the parking lot (built in), or a real road baked by
//! `m7-bake` into `assets/scenes/<name>.m7scene`. The baked file is not part of the
//! repository or the release packages (the regional terrain licence is unverified), so it
//! may be missing: then the road scene is simply not offered.

use m7_scene::{Scene, SceneTerrain};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SceneId {
    #[default]
    Lot,
    TusaCefalu,
    /// A region bake of Tusa - Cefalu (`m7-bake --region village`: the village of Castel
    /// di Tusa only, for quick map edits; not in the shipped scenes).
    TusaVillage,
    /// A region bake of Tusa - Cefalu (`m7-bake --region cefalu`: the drivable streets of
    /// Cefal\u{f9} only, for quick map edits; not in the shipped scenes).
    CefaluTown,
    /// The Busa between Riva del Garda and Arco (the SS45bis).
    Busa,
}

impl SceneId {
    /// Every scene, in the order the N key cycles through them.
    pub const ALL: [SceneId; 5] = [SceneId::Lot, SceneId::TusaCefalu, SceneId::TusaVillage, SceneId::CefaluTown, SceneId::Busa];

    pub fn parse(s: &str) -> Option<SceneId> {
        SceneId::ALL.into_iter().find(|id| id.key() == s)
    }
    pub fn key(self) -> &'static str {
        match self {
            SceneId::Lot => "lot",
            SceneId::TusaCefalu => "tusa-cefalu",
            SceneId::TusaVillage => "tusa-village",
            SceneId::CefaluTown => "cefalu-town",
            SceneId::Busa => "busa",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            SceneId::Lot => "parking lot",
            SceneId::TusaCefalu => "SS113 Castel di Tusa \u{2013} Cefal\u{f9} (real road)",
            SceneId::TusaVillage => "Castel di Tusa village (region bake)",
            SceneId::CefaluTown => "Cefal\u{f9} town (region bake)",
            SceneId::Busa => "Busa, Riva del Garda \u{2013} Arco (real road)",
        }
    }
    /// The baked file of a road scene.
    pub fn file(self) -> Option<String> {
        (self != SceneId::Lot).then(|| format!("{}.m7scene", self.key()))
    }
    /// Whether this scene can be loaded (the lot always; a road scene when its file exists).
    pub fn available(self) -> bool {
        match self.file() {
            None => true,
            #[cfg(target_arch = "wasm32")]
            Some(_) => web_bytes::has(self),
            #[cfg(not(target_arch = "wasm32"))]
            Some(f) => candidates(&f).iter().any(|p| p.is_file()),
        }
    }
    /// The next available scene after this one (next-scene key, G by default).
    pub fn next(self) -> SceneId {
        let i = SceneId::ALL.iter().position(|&s| s == self).unwrap_or(0);
        (1..=SceneId::ALL.len())
            .map(|k| SceneId::ALL[(i + k) % SceneId::ALL.len()])
            .find(|s| s.available())
            .unwrap_or(SceneId::Lot)
    }
}

/// A loaded road scene: the baked data (for drawing) and the physics surface over it.
pub struct RoadScene {
    pub scene: Scene,
    pub terrain: Arc<SceneTerrain>,
    pub path: PathBuf,
    /// The file's modification time when it was read (`--watch-scene` reads a newer one;
    /// none in the browser).
    pub modified: Option<std::time::SystemTime>,
}

/// Where a baked scene file may be: `$M7_SCENES/`, `./assets/scenes/`, `assets/scenes/`
/// next to (or above) the executable (also the iOS bundle, `7m.app/assets/scenes/`), the
/// packaged places (`Resources/scenes/` of the macOS bundle, `share/7m/scenes/` of the
/// Linux AppDir), and `scenes/` in the user data folder.
pub fn candidates(file: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(d) = std::env::var_os("M7_SCENES").filter(|v| !v.is_empty()) {
        out.push(PathBuf::from(d).join(file));
    }
    out.push(PathBuf::from("assets/scenes").join(file));
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(5) {
            out.push(dir.join("assets/scenes").join(file));
        }
        for dir in exe.ancestors().skip(2).take(1) {
            out.push(dir.join("Resources/scenes").join(file));
            out.push(dir.join("share/7m/scenes").join(file));
        }
    }
    out.push(crate::paths::dirs().data.join("scenes").join(file));
    out
}

/// The names of a road scene's places (`--at NAME`, `--help`), read from its baked file
/// (no physics surface built; in the browser from the scene handed over).
pub fn place_names(id: SceneId) -> Result<Vec<String>, String> {
    #[cfg(target_arch = "wasm32")]
    return road(id).map(|r| r.scene.places.iter().map(|p| p.name.clone()).collect());
    #[allow(unreachable_code)]
    let Some(file) = id.file() else {
        return Err("the parking lot is not a road scene".into());
    };
    let path = candidates(&file)
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| format!("{file} not found"))?;
    let scene = Scene::load(&path)?;
    Ok(scene.places.into_iter().map(|p| p.name).collect())
}

/// Whether `scene` is drawn with the Cefalù town work's look. Four changes of the drawing
/// came with the town and are held back from the scenes players have (scene pack 3:
/// `tusa-cefalu`, `busa`); there everything is drawn as before them:
/// - `low`: buildings and walls drawn to 200 m, not 350 m (`quality::Preset::range`);
/// - `low`: junction and square paving on a 3 m grid away from retaining walls, not 1.5 m
///   everywhere (`junction_view::patch_surface`);
/// - a bare-stone building 10 m or taller drawn as a monument, not as a house or a row of
///   houses (`scenery_view::is_monument`);
/// - a wall's foot lowered by the deepest ground along both its faces, not along its line
///   alone (`scenery_view::wall_mesh`);
///
/// and two fixes of drawing faults that showed only with the town (on pack 3 they would
/// move cuts and ground vertices where nothing was wrong):
/// - a long block's cuts kept 1.05 m clear of its footprint's corners
///   (`scenery_view::long_block`);
/// - the ground inside a formation held under a rising strip's line
///   (`road_view::edge_pull`).
///
/// Read from the scene file: the drawing rules the baker wrote (`Scene::drawing`, format
/// v9, from the scene's spec), so the coast road with the town and its region bakes are
/// drawn with this look, and the Busa (whose spec keeps the drawing of before) and a file of
/// format v8 or older (scene pack 3) as before it, whatever the game's version. (Before format v9 this was keyed on
/// the scene's name, `cefalu-town`: nothing else told pack 3 from a bake with the town.)
pub(crate) fn town_look(scene: &Scene) -> bool {
    scene.drawing >= m7_scene::format::DRAWING_TOWN
}

/// The loaded road scenes, one slot per scene: filled on first use, replaced by `replace`
/// (`--watch-scene`).
fn cache(id: SceneId) -> &'static Mutex<Option<Result<Arc<RoadScene>, String>>> {
    static CACHE: OnceLock<[Mutex<Option<Result<Arc<RoadScene>, String>>>; SceneId::ALL.len()]> = OnceLock::new();
    let caches = CACHE.get_or_init(Default::default);
    &caches[SceneId::ALL.iter().position(|&s| s == id).unwrap_or(0)]
}

/// A road scene, loaded once (later calls return the same result, until `replace`).
pub fn road(id: SceneId) -> Result<Arc<RoadScene>, String> {
    // (held while loading: two callers never read the file twice)
    let mut slot = cache(id).lock().unwrap_or_else(|e| e.into_inner());
    slot.get_or_insert_with(|| read(id)).clone()
}

/// Read a road scene from its file now and build its physics surface (not cached: see
/// `replace`).
pub fn read(id: SceneId) -> Result<Arc<RoadScene>, String> {
    let Some(file) = id.file() else { return Err("the parking lot is not a road scene".into()) };
    #[cfg(target_arch = "wasm32")]
    return web_bytes::load(id, &file);
    #[allow(unreachable_code)]
    let cands = candidates(&file);
    let Some(path) = cands.iter().find(|p| p.is_file()) else {
        return Err(format!(
            "{} scene not baked ({file} not found). Bake it from the map data with `cargo run --release -p m7-scene --bin m7-bake -- --scene {}` (see docs/real-roads.md)",
            id.key(),
            id.key()
        ));
    };
    let t0 = bevy::platform::time::Instant::now();
    // (taken before the read: a file replaced while it is read is read again)
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let scene = Scene::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let t1 = t0.elapsed().as_secs_f64();
    let terrain = Arc::new(SceneTerrain::new(&scene));
    terrain.warm();
    eprintln!("scene {}: read {} in {:.2} s, physics surface built in {:.2} s", id.key(), path.display(), t1, t0.elapsed().as_secs_f64() - t1);
    Ok(Arc::new(RoadScene { scene, terrain, path: path.clone(), modified }))
}

/// Make `road` the scene `id` from now on (a scene read again after its file changed:
/// `--watch-scene`). Whoever holds the old one keeps it until they ask again.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn replace(id: SceneId, road: Arc<RoadScene>) {
    *cache(id).lock().unwrap_or_else(|e| e.into_inner()) = Some(Ok(road));
}

/// The web build: scene files are downloaded by the page before the game starts
/// (`web::start`) and handed over here as bytes; a road scene is available when its bytes
/// came (no file system to look in).
#[cfg(target_arch = "wasm32")]
pub mod web_bytes {
    use super::*;
    use std::sync::Mutex;

    /// (scene, its file's bytes until `road` has read them)
    static GIVEN: Mutex<Vec<(SceneId, Option<Vec<u8>>)>> = Mutex::new(Vec::new());

    pub fn provide(id: SceneId, bytes: Vec<u8>) {
        GIVEN.lock().unwrap().push((id, Some(bytes)));
    }

    pub fn has(id: SceneId) -> bool {
        GIVEN.lock().unwrap().iter().any(|(s, _)| *s == id)
    }

    pub(super) fn load(id: SceneId, file: &str) -> Result<Arc<RoadScene>, String> {
        let bytes = GIVEN
            .lock()
            .unwrap()
            .iter_mut()
            .find(|(s, _)| *s == id)
            .and_then(|(_, b)| b.take())
            .ok_or_else(|| format!("{} scene not loaded by the page (add ?scene={} to the address)", id.key(), id.key()))?;
        let path = PathBuf::from("assets/scenes").join(file);
        let t0 = bevy::platform::time::Instant::now();
        let scene = Scene::from_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        drop(bytes);
        let t1 = t0.elapsed().as_secs_f64();
        let terrain = Arc::new(SceneTerrain::new(&scene));
        terrain.warm();
        bevy::log::info!("scene {}: read in {:.2} s, physics surface built in {:.2} s", id.key(), t1, t0.elapsed().as_secs_f64() - t1);
        Ok(Arc::new(RoadScene { scene, terrain, path, modified: None }))
    }
}

/// Right-hand lane centre offset of a cross-section (see the baker).
pub fn lane_offset(s: &m7_scene::RoadSample) -> f64 {
    m7_scene::bake::lane_offset(s)
}

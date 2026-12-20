//! Which world the car is in: the parking lot (built in), or a real road baked by
//! `m7-bake` into `assets/scenes/<name>.m7scene`. The baked file is not part of the
//! repository or the release packages (the regional terrain licence is unverified), so it
//! may be missing: then the road scene is simply not offered.

use m7_scene::{Scene, SceneTerrain};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SceneId {
    #[default]
    Lot,
    TusaCefalu,
    /// A region bake of Tusa - Cefalu (`m7-bake --region village`: the village of Castel
    /// di Tusa only, for quick map edits; not in the shipped scenes).
    TusaVillage,
    /// The Busa between Riva del Garda and Arco (the SS45bis).
    Busa,
    /// The world scene: baked S2 objects in a folder (`world_store`), not a single file.
    /// For now the Busa again, baked by `m7-bake --world busa` and `7m --bake-world`.
    World,
}

impl SceneId {
    /// Every scene, in the order the N key cycles through them.
    pub const ALL: [SceneId; 5] = [SceneId::Lot, SceneId::TusaCefalu, SceneId::TusaVillage, SceneId::Busa, SceneId::World];

    pub fn parse(s: &str) -> Option<SceneId> {
        SceneId::ALL.into_iter().find(|id| id.key() == s)
    }
    pub fn key(self) -> &'static str {
        match self {
            SceneId::Lot => "lot",
            SceneId::TusaCefalu => "tusa-cefalu",
            SceneId::TusaVillage => "tusa-village",
            SceneId::Busa => "busa",
            SceneId::World => "world",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            SceneId::Lot => "parking lot",
            SceneId::TusaCefalu => "SS113 Castel di Tusa \u{2013} Cefal\u{f9} (real road)",
            SceneId::TusaVillage => "Castel di Tusa village (region bake)",
            SceneId::Busa => "Busa, Riva del Garda \u{2013} Arco (real road)",
            SceneId::World => "World: the Busa from baked tiles (in the making)",
        }
    }
    /// The baked file of a road scene.
    pub fn file(self) -> Option<String> {
        (self != SceneId::Lot && self != SceneId::World).then(|| format!("{}.m7scene", self.key()))
    }
    /// Whether this scene can be loaded (the lot always; a road scene when its file exists).
    pub fn available(self) -> bool {
        if self == SceneId::World {
            #[cfg(target_arch = "wasm32")]
            return false;
            #[allow(unreachable_code)]
            // (a baked folder; or the bucket, once its first directory is in the cache: the
            // scene key does not wait for the network)
            return crate::world_fetch::ready();
        }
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

/// A road scene, loaded once (later calls return the same result).
pub fn road(id: SceneId) -> Result<Arc<RoadScene>, String> {
    static CACHE: OnceLock<[OnceLock<Result<Arc<RoadScene>, String>>; SceneId::ALL.len()]> = OnceLock::new();
    let caches = CACHE.get_or_init(Default::default);
    let i = SceneId::ALL.iter().position(|&s| s == id).unwrap_or(0);
    caches[i]
        .get_or_init(|| {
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
            let scene = Scene::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let t1 = t0.elapsed().as_secs_f64();
            let terrain = Arc::new(SceneTerrain::new(&scene));
        terrain.warm();
            eprintln!("scene {}: read {} in {:.2} s, physics surface built in {:.2} s", id.key(), path.display(), t1, t0.elapsed().as_secs_f64() - t1);
            Ok(Arc::new(RoadScene { scene, terrain, path: path.clone() }))
        })
        .clone()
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
        Ok(Arc::new(RoadScene { scene, terrain, path }))
    }
}

/// Right-hand lane centre offset of a cross-section (see the baker).
pub fn lane_offset(s: &m7_scene::RoadSample) -> f64 {
    m7_scene::bake::lane_offset(s)
}

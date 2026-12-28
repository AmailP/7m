//! Which world the car is in: the parking lot (built in), or the world of scene bricks
//! (`world_store`).

use crate::world_store::World;
use m7_scene::{places::{List, Place}, s2cell::Cell, Scene, SceneTerrain};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SceneId {
    #[default]
    Lot,
    /// The world scene: the bricks of every area in one folder or bucket (`world_store`);
    /// opened in one area at a time (the folder's first, or the one a jump goes to).
    World,
}

impl SceneId {
    /// The scenes, in the order of the next-scene key: the lot, and the world of scene bricks.
    pub const ALL: [SceneId; 2] = [SceneId::Lot, SceneId::World];

    pub fn parse(s: &str) -> Option<SceneId> {
        SceneId::ALL.into_iter().find(|id| id.key() == s)
    }
    pub fn key(self) -> &'static str {
        match self {
            SceneId::Lot => "lot",
            SceneId::World => "world",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            SceneId::Lot => "parking lot",
            SceneId::World => "World: baked bricks (beta)",
        }
    }
    /// Whether this scene can be loaded (the lot always).
    pub fn available(self) -> bool {
        // (this machine's bricks, an address given to the run, or the world open last: the
        // online bricks are not looked for before they are chosen)
        self == SceneId::Lot || crate::world_store::is_open() || crate::world_fetch::ready()
    }
    /// The next available scene after this one (next-scene key, G by default).
    pub fn next(self) -> SceneId {
        let all = SceneId::ALL;
        let i = all.iter().position(|&s| s == self).unwrap_or(0);
        (1..=all.len())
            .map(|k| all[(i + k) % all.len()])
            .find(|s| s.available())
            .unwrap_or(SceneId::Lot)
    }
}

/// The places of the scene of bricks `w`, of every region of its folder, that have their
/// starting brick there, and every challenge on the earth whose start box does and whose
/// course the world builds (`offered`), in G's order
/// (`m7_scene::places`): the listed ones, with the headers' for bricks no list answers for.
/// None: mixed bricks baked before places were listed.
pub fn places(w: &World) -> Option<Vec<Place>> {
    listed(&w.root).map(|v| offered(v, w))
}

/// The places of `places` that the bricks at `root` themselves list, without the challenges: no
/// world of them need be open.
pub fn listed(root: &std::path::Path) -> Option<Vec<Place>> {
    let regions = crate::world_bricks::regions(root).ok()?;
    let headers = header_places(&regions);
    let lists: Vec<&(Cell, List)> = regions.iter().flat_map(|b| &b.places).collect();
    let of = |(c, l): &&(Cell, List)| l.places(&headers.iter().filter(|h| c.contains(h.home())).cloned().collect::<Vec<_>>());
    let unlisted = headers.iter().filter(|h| !lists.iter().any(|(c, _)| c.contains(h.home()))).cloned();
    // (the two folders list none: their headers name every place)
    (!lists.is_empty() || regions.iter().any(|b| b.two.is_some())).then(|| {
        let v: Vec<Place> = lists.iter().flat_map(of).chain(unlisted).collect();
        // (said once a run for each)
        static SAID: Mutex<std::collections::BTreeSet<String>> = Mutex::new(std::collections::BTreeSet::new());
        for s in idle(&regions, &v) {
            let line = format!("{}: the start for {} near {:?} fits no place, or its ground is not here", root.display(), s.name, s.near);
            if SAID.lock().unwrap_or_else(|e| e.into_inner()).insert(line.clone()) {
                bevy::log::warn!("{line}");
            }
        }
        // (the lot's own, where the set puts it: they have their starts)
        let lot = regions.iter().flat_map(|b| b.lot.iter().flat_map(|l| l.places(&b.frame)));
        started(&regions, v).into_iter().chain(lot).collect()
    })
}

/// The places G stops at in the scene of bricks `w`: of `places`, or, where none are
/// listed, of the headers'. None: its bricks cannot be read.
pub fn stops(w: &World) -> Option<Vec<Place>> {
    let regions = crate::world_bricks::regions(&w.root).ok()?;
    let mut v = places(w).unwrap_or_else(|| offered(started(&regions, header_places(&regions)), w));
    v.retain(|p| p.stop);
    Some(v)
}

/// The start chosen for a place (`metadata/`), where there is one and the bricks have the ground of it.
fn chosen<'a>(regions: &'a [Arc<crate::world_bricks::Bricks>], p: &Place) -> Option<&'a m7_scene::metadata::Start> {
    let there = |c: Cell| regions.iter().any(|b| match &b.two {
        Some(t) => t.bricks().contains(&c),
        None => b.rows.contains_key(&(c.id(), m7_scene::bricks::Kind::Brick)),
    });
    regions.iter().find_map(|b| m7_scene::metadata::start_for(&b.starts, &p.name, p.point)).filter(|s| there(p.starting(s).brick))
}

/// The chosen starts that are for none of these places: another name, a point too far off, no ground.
fn idle<'a>(regions: &'a [Arc<crate::world_bricks::Bricks>], v: &[Place]) -> Vec<&'a m7_scene::metadata::Start> {
    regions.iter().flat_map(|b| &b.starts).filter(|s| !v.iter().any(|p| chosen(regions, p) == Some(*s))).collect()
}

/// These places, each where the car was chosen to start for it.
fn started(regions: &[Arc<crate::world_bricks::Bricks>], v: impl IntoIterator<Item = Place>) -> Vec<Place> {
    v.into_iter().map(|p| chosen(regions, &p).map(|s| p.starting(s)).unwrap_or(p)).collect()
}

/// Where the car was chosen to start for the place `p` of the world's own directory, in its metres, and
/// its yaw; None: nothing was chosen for it.
pub fn chosen_start(w: &World, p: &m7_scene::format::Place) -> Option<([f64; 2], f64)> {
    let regions = crate::world_bricks::regions(&w.root).ok()?;
    let at = m7_scene::s2cell::latlon_of_xyz(w.frame.xyz(p.p[0], p.p[1]));
    let p = Place::new(&p.name, &p.kind, at, None);
    // (this world has the ground of its own area alone)
    let s = chosen(&regions, &p).filter(|s| w.area_of(p.starting(s).brick).is_some_and(|a| a.name == w.area))?;
    let to_local = |la: f64, lo: f64| w.frame.local_of(m7_scene::s2cell::xyz_of_latlon(la, lo));
    Some((to_local(s.at[0], s.at[1]), crate::challenge_file::bearing_yaw(&to_local, s.at[0], s.at[1], s.heading_deg)))
}

/// The places the bricks' headers name that have a start, there or chosen for them, each on the road nearest it.
fn header_places(regions: &[Arc<crate::world_bricks::Bricks>]) -> Vec<Place> {
    let of = |b: &Arc<crate::world_bricks::Bricks>| -> Vec<Place> {
        let dir = b.directory();
        let named = dir.places.iter().filter(|p| p.kind != "start");
        let at = |p: [f64; 2]| m7_scene::s2cell::latlon_of_xyz(b.frame.xyz(p[0], p[1]));
        let all = named.map(|p| (p.start.is_some(), Place::new(&p.name, &p.kind, at(p.p), None)));
        all.filter(|(start, p)| *start || chosen(regions, p).is_some()).map(|p| p.1).collect()
    };
    regions.iter().flat_map(of).collect()
}

/// `v` and the challenges on the earth whose course a world of bricks builds
/// (`course_run::world_builds`), those whose brick `w`'s folder holds, in G's
/// order: G and `--at` stop at no box with no run.
fn offered(mut v: Vec<Place>, w: &World) -> Vec<Place> {
    let list = crate::challenge_list::list();
    v.extend(
        list.iter()
            .filter(|e| e.on_earth() && crate::course_run::world_builds(e, w))
            .map(|e| Place::new(&e.name, "challenge", e.start.at, Some(e.start.deg))),
    );
    v.retain(|p| w.area_of(p.brick).is_some());
    v.sort_by(|a, b| a.order().cmp(&b.order()));
    v
}

/// Ground to be drawn: the baked data, the physics surface over it, and the vehicles parked there.
pub struct RoadScene {
    pub scene: Arc<Scene>,
    pub terrain: Arc<SceneTerrain>,
    pub parked: Vec<crate::parking::Parked>,
}

#[cfg(test)]
impl RoadScene {
    /// A made-up place of the tests (`made`), its vehicles parked.
    pub(crate) fn made(of: &(Scene, Arc<SceneTerrain>)) -> RoadScene {
        RoadScene { scene: Arc::new(of.0.clone()), terrain: of.1.clone(), parked: crate::parking::place(&of.0, &of.1) }
    }
}

/// (One part, the whole scene.)
impl m7_scene::roads::Part for RoadScene {
    fn scene(&self) -> &Scene {
        &self.scene
    }
    fn terrain(&self) -> &SceneTerrain {
        &self.terrain
    }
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
/// v9, from the scene's spec), so every scene baked today is drawn with this look, and a file of
/// format v8 or older (scene pack 3) as before it, whatever the game's version. (Before format v9 this was keyed on
/// the scene's name, `cefalu-town`: nothing else told pack 3 from a bake with the town.)
pub(crate) fn town_look(scene: &Scene) -> bool {
    scene.drawing >= m7_scene::format::DRAWING_TOWN
}

/// Right-hand lane centre offset of a cross-section (`m7_scene::shapes`).
pub fn lane_offset(s: &m7_scene::RoadSample) -> f64 {
    m7_scene::shapes::lane_offset(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// The made-up area in the game (`tools/test-made-up-area.sh` bakes it): its village's start is the one of
    /// the set's file, for G, `--at` and the world's opening; without the file, and with one that is not
    /// right, it is the road nearest the village.
    #[test]
    #[ignore = "reads the made-up area's bricks: M7_MADE_UP and M7_MADE_UP_PLAIN"]
    fn a_place_starts_where_its_file_says() {
        let area = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/made-up-area/expected.json");
        let want: serde_json::Value = serde_json::from_slice(&std::fs::read(area).unwrap()).unwrap();
        let start = &want["start"];
        let pair = |v: &serde_json::Value| [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()];
        let folder = |k: &str| PathBuf::from(std::env::var(k).expect(k));
        // (the told set with another file in the place of its own: one cut short, and one that has the
        // village under another name)
        let other = |name: &str, change: &dyn Fn(String) -> String| {
            let to = std::env::temp_dir().join(format!("m7-start-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&to);
            copy(&folder("M7_MADE_UP"), &to);
            let file = std::fs::read_dir(to.join("metadata/starts")).unwrap().next().unwrap().unwrap().path();
            let text = std::fs::read_to_string(&file).unwrap();
            std::fs::write(&file, change(text)).unwrap();
            to
        };
        let bad = other("bad", &|t| t[..t.len() / 2].into());
        let lost = other("lost", &|t| t.replace(start["place"].as_str().unwrap(), "Nowhere"));
        // (the hamlet, which has no start of its own, is a place to go to where one was chosen for it)
        for (root, told, hamlet, off) in [(folder("M7_MADE_UP"), true, true, 0), (folder("M7_MADE_UP_PLAIN"), false, false, 0), (bad.clone(), false, false, 0), (lost.clone(), false, true, 1)] {
            let said = root.display();
            let list = listed(&root).expect("a list");
            assert_eq!(idle(&crate::world_bricks::regions(&root).unwrap(), &list).len(), off, "{said}");
            let h = &want["hamlet"];
            let there = list.iter().find(|p| Some(p.name.as_str()) == h["place"].as_str());
            assert_eq!(there.map(|p| (p.at, p.heading_deg)), hamlet.then(|| (pair(&h["at"]), h["bearing"].as_f64())), "{said}");
            let p = list.iter().find(|p| Some(p.name.as_str()) == start["place"].as_str()).expect("the village");
            let near = |a: [f64; 2], b: [f64; 2]| m7_scene::places::metres(a, b);
            assert!(near(p.point, pair(&start["point"])) < 0.02 && p.stop, "{said}");
            let w = World::open(&root, None).unwrap();
            let (at, yaw) = w.layout().spawn;
            let at = m7_scene::s2cell::latlon_of_xyz(w.frame.xyz(at[0], at[1]));
            if told {
                assert_eq!((p.at, p.heading_deg), (pair(&start["at"]), start["bearing"].as_f64()), "{said}");
                assert!(near(at, p.at) < 0.01, "{said}: opened {} m from the start", near(at, p.at));
                let to_local = |la: f64, lo: f64| w.frame.local_of(m7_scene::s2cell::xyz_of_latlon(la, lo));
                let asked = crate::challenge_file::bearing_yaw(&to_local, p.at[0], p.at[1], p.heading_deg.unwrap());
                assert!((yaw - asked).cos() > 0.999_999, "{said}: {yaw} for {asked}");
            } else {
                assert_eq!((p.at, p.heading_deg), (p.point, None), "{said}");
                assert!(near(at, pair(&start["at"])) > 20.0, "{said}: opened at the start of a file it has not");
            }
        }
        for d in [bad, lost] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    fn copy(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().map(|e| e.unwrap()) {
            let to = to.join(e.file_name());
            if e.path().is_dir() { copy(&e.path(), &to) } else { _ = std::fs::copy(e.path(), to).unwrap(); }
        }
    }
}

//! The list of every challenge: what stands of a challenge before it is accepted. Each entry
//! names its challenge, its type and its ground, and places the two marks that stand at its
//! start at all times: the start box painted on the ground (`start`: its middle and the run's
//! way) and the start flag (`flag`: its pole and the way its cloth flies). Nothing of a
//! challenge is baked into a scene or read from one.
//!
//! A race on the roads is listed by its own file (`races`), with nothing else to write. The lot's
//! challenges stand in `assets/challenges/list.json` (the design note
//! `docs/superpowers/specs/2026-12-21-challenge-files-design.md`), or the player's copy of it.
//!
//! On the earth a point is a latitude and longitude [deg] and a heading a compass bearing
//! (`heading_deg`); on the lot (`"ground": "lot"`) a point is the lot's metres (x, z) and a
//! heading a car's yaw (`yaw_deg`), as in a challenge's own file (`challenge_file`).
//!
//! The list is read once and kept; `--watch-challenges` reads it again when the user's
//! copy changes (`reload`), and each reading of it or of a challenge's file moves the
//! `generation` on, by which what is built from them is built again. Its readers: the
//! courses' marks in a world scene (`course_view`), the places G goes
//! through (`globe_jump`), the globe's rings (`globe`) and the records pane (`road_board`).

use crate::challenge_file::{bearing_yaw, Kind, ToLocal};
use crate::challenges::Place;
use crate::data_file::{self, join, key, FileError, Seg};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// A point and a heading as the list gives them (unconverted: the scene puts them in its
/// metres, `Entry::marks`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: [f64; 2],
    pub deg: f64,
}

/// One challenge of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The key of its results and its file (`<id>.json`); never renamed.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// `lot`, or where on the earth it lies, in the few words the drawer's list shows.
    pub ground: String,
    /// The route's length; none for a challenge of set tasks with no route (the yard).
    pub length_m: Option<f64>,
    pub description: String,
    /// The start box's middle and the run's way.
    pub start: Spot,
    /// The flag's pole and the way its cloth flies.
    pub flag: Spot,
}

/// An entry's two marks in a scene's metres: the box's middle and the run's way, the
/// flag's pole and the way its cloth flies, each way a car's yaw [rad] (`[cos, -sin]`
/// forward in x, z; the flag's cloth lies along it, `world::flag_sweep`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marks {
    pub box_at: [f64; 2],
    pub box_yaw: f64,
    pub flag_at: [f64; 2],
    pub flag_yaw: f64,
}

impl Entry {
    /// Whether its points are on the earth (else the lot's metres).
    pub fn on_earth(&self) -> bool {
        self.ground != "lot"
    }

    /// Its marks in a scene's metres: on the earth through the scene's georeference
    /// (`to_local`; none: not drawn), on the lot as they are.
    pub fn marks(&self, to_local: Option<ToLocal>) -> Option<Marks> {
        let put = |s: &Spot| -> Option<([f64; 2], f64)> {
            if !self.on_earth() {
                return Some((s.at, s.deg.to_radians()));
            }
            let f = to_local?;
            Some((f(s.at[0], s.at[1]), bearing_yaw(f, s.at[0], s.at[1], s.deg)))
        };
        let (box_at, box_yaw) = put(&self.start)?;
        let (flag_at, flag_yaw) = put(&self.flag)?;
        Some(Marks {
            box_at,
            box_yaw,
            flag_at,
            flag_yaw,
        })
    }
}

/// Reads the list. A field missing, of the wrong kind or out of range, or an id given
/// twice, is refused with the file's name, the line and the field.
pub fn read(file: &str, text: &str) -> Result<Vec<Entry>, FileError> {
    let root = data_file::parse(file, text)?;
    let r = data_file::Reader { file, text };
    let top: &[Seg] = &[];
    let all = r.arr(r.get(&root, top, "challenges")?, &[key("challenges")])?;
    let mut out: Vec<Entry> = Vec::new();
    for (i, v) in all.iter().enumerate() {
        let p = join(&[key("challenges")], Seg::Idx(i));
        out.push(entry(&r, v, &p, &out)?);
    }
    Ok(out)
}

/// One entry, `before` the ones read before it (an id given twice is refused at its
/// second place).
fn entry(
    r: &data_file::Reader,
    v: &Value,
    p: &[Seg],
    before: &[Entry],
) -> Result<Entry, FileError> {
    let id = r.str(v, p, "id")?.to_string();
    if before.iter().any(|o| o.id == id) {
        return Err(r.err(&join(p, key("id")), format!("\"{id}\" is listed twice")));
    }
    let ground = r.str(v, p, "ground")?.to_string();
    if id.is_empty() || ground.is_empty() {
        let k = if id.is_empty() { "id" } else { "ground" };
        return Err(r.err(&join(p, key(k)), "should not be empty".into()));
    }
    let file = r.str(v, p, "file")?;
    if file != format!("{id}.json") {
        return Err(r.err(&join(p, key("file")), format!("should be \"{id}.json\"")));
    }
    let earth = ground != "lot";
    let spot = |k: &str, head: &str| -> Result<Spot, FileError> {
        let sp = join(p, key(k));
        let s = r.get(v, p, k)?;
        let ap = join(&sp, key("at"));
        let a = r.arr(r.get(s, &sp, "at")?, &ap)?;
        if a.len() != 2 {
            return Err(r.err(
                &ap,
                format!("should be a point of 2 numbers, has {}", a.len()),
            ));
        }
        let at = [
            r.num(&a[0], &join(&ap, Seg::Idx(0)))?,
            r.num(&a[1], &join(&ap, Seg::Idx(1)))?,
        ];
        if earth && (!(-90.0..=90.0).contains(&at[0]) || !(-180.0..=180.0).contains(&at[1])) {
            return Err(r.err(&ap, format!("{at:?} is not a latitude and longitude")));
        }
        let deg = r.num(r.get(s, &sp, head)?, &join(&sp, key(head)))?;
        Ok(Spot { at, deg })
    };
    let head = if earth { "heading_deg" } else { "yaw_deg" };
    Ok(Entry {
        kind: Kind::read(r, v, p)?,
        name: r.str(v, p, "name")?.to_string(),
        length_m: match r.opt(v, "length_m") {
            Some(x) => Some(r.positive(x, &join(p, key("length_m")))?),
            None => None,
        },
        description: r.str(v, p, "description")?.to_string(),
        start: spot("start", head)?,
        flag: spot("flag", head)?,
        id,
        ground,
    })
}

/// The list as it stands (`list`), and how many times it or a challenge's file has been
/// read again (`generation`): what is built from them is built again when it moves.
static LIST: RwLock<Option<Arc<Vec<Entry>>>> = RwLock::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// How many times a challenge's own file has been read again (`file_moved`).
static FILE_GENERATION: AtomicU64 = AtomicU64::new(0);

/// The game's own list, built in.
fn own() -> Vec<Entry> {
    let text = crate::challenge_file::built_in("list").unwrap_or_default();
    read("list.json (built in)", text).unwrap_or_default()
}

/// The user's copy of the list if there is one, else the game's own; `Err` names the
/// user's file, the line and the field of what does not read.
fn read_current() -> Result<Vec<Entry>, String> {
    let all = match crate::challenge_file::load("list") {
        Some((file, text)) => read(&file, &text).map_err(|e| e.to_string())?,
        None => own(),
    };
    Ok(with_races(all))
}

/// The races before the challenges listed; an entry of a race's id is the race's own file's.
fn with_races(listed: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = crate::races::races().iter().map(|l| l.entry()).collect();
    let rest: Vec<Entry> = listed.into_iter().filter(|e| out.iter().all(|r| r.id != e.id)).collect();
    out.extend(rest);
    out
}

/// The list the game draws from: the user's copy if there is one, else the game's own
/// (`challenge_file::load`), read once and kept until `reload`. A user's copy that does not
/// read is reported once, naming the file, the line and the field, and the game's own is
/// used.
pub fn list() -> Arc<Vec<Entry>> {
    #[cfg(test)]
    if crate::made_run::races().is_some() {
        return Arc::new(with_races(own()));
    }
    if let Some(l) = LIST.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return l.clone();
    }
    let l = Arc::new(read_current().unwrap_or_else(|e| {
        bevy::log::warn!("{e}; the game's own list is used");
        with_races(own())
    }));
    LIST.write()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert(l)
        .clone()
}

/// Reads the list again (`--watch-challenges`, its file changed): the new list from now
/// on, and a new `generation`. A list that does not read keeps the one there is; `Err`
/// says why (the file, the line and the field).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (`--watch-challenges` is native)
pub fn reload() -> Result<usize, String> {
    let l = read_current()?;
    let n = l.len();
    *LIST.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(l));
    moved();
    Ok(n)
}

/// The list was read again: what is built from it (the courses' marks in a scene,
/// `course_view::marks`) is built again at its next asking.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (`--watch-challenges` is native)
fn moved() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// A challenge's own file changed (`--watch-challenges`): the list is put together again, and what
/// is built from the file (a race's course, `road_course::for_world`) and from it with the list
/// (the marks) is built again at its next asking.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (`--watch-challenges` is native)
pub fn file_moved() {
    // (a test's own races are its thread's: the others' courses are not built again for them)
    #[cfg(test)]
    if crate::made_run::races().is_some() {
        return crate::made_run::MOVES.set(crate::made_run::MOVES.get() + 1);
    }
    FILE_GENERATION.fetch_add(1, Ordering::Relaxed);
    *LIST.write().unwrap_or_else(|e| e.into_inner()) = None;
    moved();
}

/// How many times the list or a challenge's file has been read again.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// How many times a challenge's own file has been read again (`file_moved`).
pub fn file_generation() -> u64 {
    #[cfg(test)]
    return FILE_GENERATION.load(Ordering::Relaxed) + crate::made_run::MOVES.get();
    #[cfg(not(test))]
    FILE_GENERATION.load(Ordering::Relaxed)
}

/// The entries a world scene holds, with their marks in its frame's metres: those on the
/// earth whose start box lies where the open world has ground (`world_store::AreaFrame::
/// holds`: in a folder or zip of scene bricks, a brick of it there).
pub fn in_world(w: &crate::world_store::World) -> Vec<(Entry, Marks)> {
    list()
        .iter()
        .filter_map(|e| Some((e.clone(), world_marks(w, e)?)))
        .collect()
}

/// The marks of every start whose box lies in the frame of a level-5 cell, in that frame's metres.
pub fn marks_in(cell: m7_scene::s2cell::Cell, frame: &m7_scene::s2frame::S2Frame) -> Vec<Marks> {
    let g = m7_scene::geo::Georef::World(*frame);
    let f = |lat: f64, lon: f64| g.latlon_to_local(lat, lon);
    let here = |e: &&Entry| e.on_earth() && m7_scene::s2cell::Cell::of_latlon(e.start.at[0], e.start.at[1], cell.level) == cell;
    list().iter().filter(here).filter_map(|e| e.marks(Some(&f))).collect()
}

/// One entry's marks in the open world (as `in_world`), if the world holds its start box.
pub fn world_marks(w: &crate::world_store::World, e: &Entry) -> Option<Marks> {
    if !e.on_earth() {
        return None;
    }
    let area = w.areas.iter().find(|a| a.name == w.area)?;
    let xyz = m7_scene::s2cell::xyz_of_latlon(e.start.at[0], e.start.at[1]);
    area.holds(xyz)?;
    let g = m7_scene::geo::Georef::World(w.frame);
    let f = |lat: f64, lon: f64| g.latlon_to_local(lat, lon);
    e.marks(Some(&f))
}

/// The game's own list, for tests: whatever the user's folder holds.
#[cfg(test)]
pub fn games() -> Vec<Entry> {
    with_races(own())
}

/// Where an entry lies, in a few words.
pub fn where_text(e: &Entry) -> &str {
    if e.on_earth() { &e.ground } else { crate::scene::SceneId::Lot.label() }
}

/// The timed place of a list entry (`challenge_list`: its id is the place's key), if the
/// game runs it: none for an entry with a box and no course yet.
pub fn place_of(e: &Entry) -> Option<Place> {
    let race = || crate::races::races().iter().find(|l| l.race.id == e.id).map(|l| l.place);
    Place::LOT.into_iter().find(|p| p.key() == e.id).or_else(race)
}

/// The region of a world of bricks that holds `place`'s run, the open one before the others,
/// its ground in memory or not: a race's (`road_course::region`), the lot's
/// challenges' (`lot_brick::region`).
pub fn region_of(w: &crate::world_store::World, place: Place) -> Option<String> {
    match place.def().lot {
        Some(_) => crate::lot_brick::region(w),
        None => crate::road_course::region(w, &*crate::races::race(place)?),
    }
}

/// Whether the world of bricks `w` builds the course of a list entry on the earth
/// (a race's): one of its regions holds the whole run (`road_course::region`: bricks of
/// its start alone do not). G's stops and an `--at` with a challenge's name land in that
/// world, so they are judged by it, not by the ground open now.
pub fn world_builds(e: &Entry, w: &crate::world_store::World) -> bool {
    e.on_earth()
        && place_of(e).is_some_and(|p| p.is_race() && region_of(w, p).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = include_str!("../../../assets/challenges/list.json");

    /// A start on the earth is found from the frame it lies in, at its place there, and from no other.
    #[test]
    fn a_start_is_known_to_the_bricks_of_its_frame() {
        use m7_scene::s2cell::{xyz_of_latlon, Cell};
        let l = list();
        let e = l.iter().find(|e| e.on_earth()).expect("a start on the earth");
        let c = Cell::of_latlon(e.start.at[0], e.start.at[1], 5);
        let f = m7_open_format::frame_of(c);
        let at = f.local_of(xyz_of_latlon(e.start.at[0], e.start.at[1]));
        let off = |m: &Marks| (m.box_at[0] - at[0]).hypot(m.box_at[1] - at[1]);
        assert!(marks_in(c, &f).iter().any(|m| off(m) < 0.01));
        let away = Cell::of_latlon(-e.start.at[0], e.start.at[1] - 90.0, 5);
        assert!(marks_in(away, &m7_open_format::frame_of(away)).iter().all(|m| off(m) > 0.01));
    }

    /// The races and the lot's challenges are listed, each with its file; the keys their saved
    /// times have are never renamed.
    #[test]
    fn the_list_has_every_challenge() {
        let l = list();
        for k in ["coast", "yard", "circuit"] {
            assert_eq!(l.iter().filter(|e| e.id == k).count(), 1, "{k}");
        }
        for e in l.iter() {
            assert!(crate::challenge_file::built_in(&e.id).is_some(), "{} has its file built in", e.id);
            assert_eq!(e.on_earth(), crate::races::races().iter().any(|r| r.race.id == e.id), "{}", e.id);
        }
        // (a player's older copy of the list with a race in it: the race's own file counts)
        let moved = |e: &Entry| Entry { name: "MOVED".into(), start: Spot { at: [0.0, 0.0], deg: 0.0 }, ..e.clone() };
        assert_eq!(with_races(l.iter().filter(|e| e.on_earth()).map(moved).collect()), l[..l.len() - 2]);
    }

    #[test]
    fn a_broken_list_is_refused_at_its_field() {
        let cases = [
            (
                "\"file\": \"circuit.json\"",
                "\"file\": \"other.json\"",
                "challenges[0].file",
            ),
            (
                "\"yaw_deg\": -90.0",
                "\"yaw_deg\": \"south\"",
                "challenges[0].start.yaw_deg",
            ),
            (
                "\"id\": \"yard\"",
                "\"id\": \"circuit\"",
                "challenges[1].id",
            ),
        ];
        for (from, to, field) in cases {
            assert!(LIST.contains(from), "{from} in the list");
            let e = read("list.json", &LIST.replacen(from, to, 1)).unwrap_err();
            assert_eq!(e.field, field, "{e}");
            assert!(e.line > 1, "{e}");
        }
    }

    /// The lot's entries are the lot's courses as code builds them: the start box's middle
    /// and the way out of it, the flag the lot stands (`world::flag_choices`' first), and
    /// the loop's length.
    #[test]
    fn the_lot_entries_are_the_lot_s_courses() {
        let l = read("list.json", LIST).unwrap();
        for ((place, ch), course) in crate::challenges::Place::lot().zip(crate::courses::courses(0)) {
            let e = l.iter().find(|e| e.id == place.key()).expect("each lot challenge listed");
            assert!(!e.on_earth(), "{} on the lot", e.id);
            let sb = course.start_box;
            let mid = [0.5 * (sb[0] + sb[1]), 0.5 * (sb[2] + sb[3])];
            let (side, turn) = (ch.board)();
            let (p, fly) = crate::world::flag_choices(mid, [side, sb[3]], turn)[0];
            let m = e.marks(None).expect("lot marks");
            let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-3;
            assert!(near(m.box_at, mid), "{}: box {:?} against {mid:?}", e.id, m.box_at);
            assert!((m.box_yaw - course.home.1).abs() < 1e-5, "{}: way out", e.id);
            assert!(near(m.flag_at, p) && (m.flag_yaw - fly as f64).abs() < 1e-5, "{}: flag", e.id);
            let len = course.ways.first().map_or(0.0, |w| w.1.len);
            match e.length_m {
                Some(x) => assert!((x / len - 1.0).abs() < 0.02, "{}: {x} m against {len:.0} m", e.id),
                None => assert!(len <= 0.0, "{}: a length for a course with a way", e.id),
            }
        }
    }

    /// Where each entry lies, in the drawer's words: the lot's, a race's as its file says.
    #[test]
    fn entries_say_where_they_are() {
        let l = list();
        let at = |id: &str| where_text(l.iter().find(|e| e.id == id).unwrap());
        assert_eq!(at("yard"), "parking lot");
        for r in crate::races::races().iter() {
            assert_eq!(at(&r.race.id), r.race.ground);
        }
    }

    /// A lot entry's marks are its numbers as they are; an earth entry's go through the
    /// georeference, and a bearing due east is a yaw of 0 on a frame with north up.
    #[test]
    fn marks_in_a_scenes_metres() {
        let l = list();
        let yard = l.iter().find(|e| e.id == "yard").unwrap();
        let m = yard.marks(None).unwrap();
        assert_eq!(
            (m.box_at, m.box_yaw),
            (yard.start.at, yard.start.deg.to_radians())
        );
        let coast = l.iter().find(|e| e.on_earth()).unwrap();
        assert!(
            coast.marks(None).is_none(),
            "an earth entry needs a georeference"
        );
        // (x east, z south: a plain local frame about the box)
        let o = coast.start.at;
        let f = |lat: f64, lon: f64| {
            [
                (lon - o[1]) * 111_320.0 * o[0].to_radians().cos(),
                -(lat - o[0]) * 110_574.0,
            ]
        };
        let east = Entry {
            start: Spot { at: o, deg: 90.0 },
            ..coast.clone()
        };
        let m = east.marks(Some(&f)).unwrap();
        assert!(m.box_at[0].abs() < 1e-9 && m.box_at[1].abs() < 1e-9);
        assert!(m.box_yaw.abs() < 1e-3, "{}", m.box_yaw);
    }
}

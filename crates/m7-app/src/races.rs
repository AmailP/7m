//! The races on the roads there are, each by its file (`race_file`): the game's own
//! (`assets/challenges/`, every file there built in, `build.rs`) and the player's, in the
//! `challenges` folder beside their setups. A file alone is a race: nothing lists it and no code
//! names it. A player's file of one of the game's ids is driven in its place.
//!
//! A file is named by its race (`<id>.json`). One that does not read is said in the log once, with
//! its line and field; where the game has a file of that id, the game's own is used.
//!
//! The files are read once and kept; `--watch-challenges` reads those that change again
//! (`read_again`, `take_in`).

use crate::challenge_file::BUILT_IN;
use crate::challenge_list::{Entry, Spot};
use crate::challenges::Place;
use crate::data_file::FileError;
use crate::race_file::{self, Race};
use std::sync::{Arc, RwLock};

/// A race as read: its place in the table of timed places, its file's name and text (an error found
/// later, on the ground, is said at its line), and what it says.
#[derive(Debug)]
pub struct Loaded {
    pub place: Place,
    pub file: String,
    pub text: String,
    pub race: Race,
}

impl Loaded {
    pub fn read(file: &str, text: &str) -> Result<Loaded, FileError> {
        let race = race_file::read(file, text)?;
        Ok(Loaded { place: Place::race(&race.id, &race.name), file: file.into(), text: text.into(), race })
    }

    /// The race as the list of challenges shows it.
    pub fn entry(&self) -> Entry {
        let r = &self.race;
        let spot = |s: race_file::Spot| Spot { at: s.at, deg: s.deg };
        Entry {
            id: r.id.clone(),
            name: r.name.clone(),
            kind: crate::challenge_file::Kind::Race,
            ground: r.ground.clone(),
            length_m: r.length,
            description: r.description.clone(),
            start: spot(r.box_at),
            flag: spot(r.flag_spot()),
        }
    }

    /// Whether `--at`'s word `name` names its start: by the start's name or by its id.
    pub fn starts_at(&self, name: &str) -> bool {
        let plain = |n: &str| n.trim().to_lowercase().replace(['-', '_'], " ");
        [&self.race.start, &self.race.id].iter().any(|n| plain(n) == plain(name))
    }
}

/// The races, in the order of their ids.
pub type Races = Arc<Vec<Arc<Loaded>>>;

static RACES: RwLock<Option<Races>> = RwLock::new(None);

/// The game's own file of the race `id`.
fn own(id: &str) -> Option<Result<Loaded, String>> {
    let (_, text) = BUILT_IN.iter().find(|(k, _)| *k == id)?;
    let root = serde_json::from_str(text).ok()?;
    race_file::is_race(&root).then(|| Loaded::read(&format!("{id}.json (built in)"), text).map_err(|e| e.to_string()))
}

/// The player's file of the race `id`; None: no such file, or it is no race's.
fn players(id: &str) -> Option<Result<Loaded, String>> {
    let path = crate::challenge_file::user_file(id);
    let text = crate::store::read_to_string(&path).ok()?;
    let file = path.display().to_string();
    let l = match crate::data_file::parse(&file, &text) {
        // (a file of the lot's: `challenge_file::load`, `challenge_list`)
        Ok(root) if !race_file::is_race(&root) => return None,
        Ok(_) => Loaded::read(&file, &text).map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    Some(l.and_then(|l| match l.race.id == id {
        true => Ok(l),
        false => Err(format!("{file}: its id is \"{}\": a race's file has its id for a name", l.race.id)),
    }))
}

/// The ids of the player's files.
pub fn players_ids() -> Vec<String> {
    let folder = crate::paths::dirs().data.join("challenges");
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut ids: Vec<String> = files.filter_map(|f| Some(f.file_name().to_str()?.strip_suffix(".json")?.to_string())).collect();
    ids.sort();
    ids
}

/// The race `id` as its file has it now: the player's, else the game's own; `Ok(None)`: no such race.
pub fn read_again(id: &str) -> Result<Option<Loaded>, String> {
    players(id).or_else(|| own(id)).transpose()
}

fn read_all() -> Races {
    let mut ids: Vec<String> = BUILT_IN.iter().map(|(k, _)| k.to_string()).chain(players_ids()).collect();
    ids.sort();
    ids.dedup();
    let read = |id: &String| match read_again(id) {
        Ok(l) => l,
        Err(e) => {
            let own = own(id).and_then(Result::ok);
            bevy::log::warn!("{e}{}", if own.is_some() { ": the game's own is used" } else { ": this race is not offered" });
            own
        }
    };
    Arc::new(ids.iter().filter_map(read).map(Arc::new).collect())
}

/// The races there are.
pub fn races() -> Races {
    #[cfg(test)]
    if let Some(made) = crate::made_run::races() {
        return made;
    }
    if let Some(r) = RACES.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return r.clone();
    }
    let all = read_all();
    RACES.write().unwrap_or_else(|e| e.into_inner()).get_or_insert(all).clone()
}

/// The race of `place`; None for a challenge of the lot, or a race whose file has gone.
pub fn race(place: Place) -> Option<Arc<Loaded>> {
    races().iter().find(|l| l.place == place).cloned()
}

/// The race whose start `--at`'s word `name` names.
pub fn named(name: &str) -> Option<Arc<Loaded>> {
    races().iter().find(|l| l.starts_at(name)).cloned()
}

/// Takes in the race `id` as read again (None: its file has gone, and the race with it). What is
/// built from it is built again (`challenge_list::file_moved`).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (`--watch-challenges` is native)
pub fn take_in(id: &str, new: Option<Loaded>) {
    let mut all: Vec<Arc<Loaded>> = races().iter().filter(|l| l.race.id != id).cloned().collect();
    all.extend(new.map(Arc::new));
    all.sort_by(|a, b| a.race.id.cmp(&b.race.id));
    *RACES.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(all));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every race the game carries reads, is known by its file's name, and is laid out as `pretty` has it.
    #[test]
    fn the_games_own_races_read() {
        let mut n = 0;
        for (id, text) in BUILT_IN {
            let root: serde_json::Value = serde_json::from_str(text).unwrap();
            let Some(l) = own(id) else { continue };
            assert_eq!(crate::challenge_file::pretty(&root), *text, "{id}.json as `pretty` writes it");
            let l = l.unwrap();
            assert_eq!(l.race.id, *id);
            assert_eq!((l.place.key(), l.place.label()), (*id, l.race.name.as_str()));
            n += 1;
        }
        assert!(n >= 2, "{n} races");
    }

    /// A file in the player's folder is a race; one of a game's race's id is driven in its place; one that does
    /// not read, or whose name is not its id's, is none, and the game's own stays.
    #[test]
    fn a_file_in_the_players_folder_is_a_race() {
        // (those the other tests read: kept before the files are there)
        let before = races();
        let own_text = BUILT_IN.iter().find(|(k, _)| *k == before[0].race.id).unwrap().1;
        let first = &before[0].race.id;
        let file = |id: &str, text: &str| {
            let p = crate::challenge_file::user_file(id);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
            p
        };
        let named = |id: &str, name: &str| {
            own_text.replacen(&format!("\"id\": \"{first}\""), &format!("\"id\": \"{id}\""), 1).replacen(&format!("\"name\": \"{}\"", before[0].race.name), &format!("\"name\": \"{name}\""), 1)
        };
        let made = [
            file("a-players-race", &named("a-players-race", "OURS")),
            file("a-wrong-name", &named("another-id", "WRONG")),
            file(first, &named(first, "EDITED")),
            file("not-read", "{\"type\": \"race\""),
        ];
        let now = read_all();
        std::fs::write(&made[2], "{").unwrap();
        let broken = read_all();
        made.iter().for_each(|p| std::fs::remove_file(p).unwrap());
        let name = |r: &Races, id: &str| r.iter().find(|l| l.race.id == id).map(|l| l.race.name.clone());
        assert_eq!(now.len(), before.len() + 1, "{:?}", now.iter().map(|l| &l.race.id).collect::<Vec<_>>());
        assert_eq!(name(&now, "a-players-race").as_deref(), Some("OURS"));
        assert_eq!(name(&now, first).as_deref(), Some("EDITED"));
        assert_eq!(name(&broken, first), Some(before[0].race.name.clone()), "the game's own");
    }

    #[test]
    fn a_start_is_named_by_its_word_or_the_races_id() {
        for l in races().iter() {
            assert!(l.starts_at(&l.race.id) && l.starts_at(&l.race.start.to_uppercase()));
            assert!(!l.starts_at("nowhere at all"));
        }
    }
}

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
        Ok(Loaded::of(file, text, race_file::read(file, text)?))
    }

    /// As `read`, a race that is being made too.
    pub fn read_made(file: &str, text: &str) -> Result<Loaded, FileError> {
        Ok(Loaded::of(file, text, race_file::read_draft(file, text)?))
    }

    /// The race `race`, read from `text`.
    pub fn of(file: &str, text: &str, race: Race) -> Loaded {
        // (its place alone: what is shown of a race there is stays, should this file be refused, `accept`)
        let place = Place::of_race(&race.id).unwrap_or_else(|| Place::race(&race.id, &race.name));
        Loaded { place, file: file.into(), text: text.into(), race }
    }

    /// The race as one of those there are, shown under its name.
    fn accept(self) -> Arc<Loaded> {
        Place::race(&self.race.id, &self.race.name);
        Arc::new(self)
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

/// Whether a race of the game's other than `id` keeps its times under `key`.
fn games_key(key: &str, id: &str) -> bool {
    BUILT_IN.iter().filter(|(k, _)| *k != id).filter_map(|(k, _)| own(k)?.ok()).any(|l| l.race.runs_key() == key)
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
        Err(_) if race_file::taken(id) => return None,
        Err(e) => Err(e.to_string()),
    };
    Some(l.and_then(|mut l| match l.race.id == id {
        true => {
            // (a copy of a race of the game's under another id is another race, with times of its own)
            if l.race.saved_as.is_some() && games_key(l.race.runs_key(), id) {
                l.race.saved_as = None;
            }
            match games_key(l.race.runs_key(), id) {
                true => Err(format!("{file}: the times of a race of the game's are kept under \"{id}\": another id")),
                false => Ok(l),
            }
        }
        false => Err(format!("{file}: its id is \"{}\": a race's file has its id for a name", l.race.id)),
    }))
}

/// Whether the race `id` is one the game carries (whether or not a player's file is driven in its place).
pub fn is_games(id: &str) -> bool {
    BUILT_IN.iter().any(|(k, _)| *k == id)
}

/// An id for a new race of the player's called `name`: its letters and figures, and a number after them where
/// another file, race or list of times goes by that already.
pub fn new_id(name: &str) -> String {
    let plain = |c: char| match c.to_lowercase().next().unwrap_or(c) {
        'à' | 'á' | 'â' | 'ä' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        c if c.is_ascii_alphanumeric() => c,
        _ => ' ',
    };
    let words: String = name.chars().take(40).map(plain).collect();
    let word = words.split_whitespace().collect::<Vec<_>>().join("-");
    let word = if word.is_empty() { "race".into() } else { word };
    let free = |id: &String| {
        let used = is_games(id) || race_file::taken(id) || games_key(id, "") || *id == crate::race_draft::ID;
        !used && !crate::store::exists(&crate::challenge_file::user_file(id)) && races().iter().all(|l| l.race.id != *id)
    };
    std::iter::once(word.clone()).chain((2..).map(|n| format!("{word}-{n}"))).find(free).expect("one is free")
}

/// Writes the player's race `l` to its file and takes it in: a race like the others from now on. `was`: the
/// print of the file it is a change of (`race_draft::print`); a file that is another by now is kept beside it.
pub fn save(l: Loaded, was: Option<&String>) -> Result<(), String> {
    let id = l.race.id.clone();
    if is_games(&id) {
        return Err(format!("\"{id}\" is a race of the game's"));
    }
    let path = crate::challenge_file::user_file(&id);
    if let Some(now) = crate::store::read_to_string(&path).ok().filter(|t| was != Some(&crate::race_draft::print(t))) {
        crate::store::keep_copy(&path.with_extension("old"), &now)?;
    }
    let folder = path.parent().map_or(Ok(()), crate::store::create_dir_all);
    folder.and_then(|_| crate::store::write_whole(&path, &l.text)).map_err(|e| format!("{}: {e}", path.display()))?;
    take_in(&id, Some(l));
    Ok(())
}

/// The ids of the player's files.
pub fn players_ids() -> Vec<String> {
    let folder = crate::paths::dirs().data.join("challenges");
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let id = |f: std::fs::DirEntry| {
        let id = f.file_name().to_str()?.strip_suffix(".json")?.to_string();
        // (on a disk that takes "A.json" for "a.json" it is the file of the race "a")
        let small = id.to_lowercase();
        Some(if crate::challenge_file::user_file(&small).exists() { small } else { id })
    };
    let mut ids: Vec<String> = files.filter_map(id).collect();
    ids.sort();
    ids.dedup();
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
    Arc::new(ids.iter().filter_map(read).map(Loaded::accept).collect())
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
    all.extend(new.map(Loaded::accept));
    all.sort_by(|a, b| a.race.id.cmp(&b.race.id));
    #[cfg(test)]
    if crate::made_run::races().is_some() {
        return crate::made_run::put(Arc::new(all));
    }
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
            // (its description: its name is shown in the other tests too)
            file(first, &own_text.replacen(&format!("\"description\": \"{}\"", before[0].race.description), "\"description\": \"EDITED\"", 1)),
            file("not-read", "{\"type\": \"race\""),
            // (read after the race whose id it still has)
            file("zz-copy", &named(&before[before.len() - 1].race.id, "COPIED")),
            file("yard", &named("yard", "NO YARD")),
        ];
        let now = read_all();
        let shown = before[before.len() - 1].place.label();
        std::fs::write(&made[2], "{").unwrap();
        let broken = read_all();
        made.iter().for_each(|p| std::fs::remove_file(p).unwrap());
        assert_ne!(shown, "COPIED", "a file refused names no race");
        let name = |r: &Races, id: &str| r.iter().find(|l| l.race.id == id).map(|l| l.race.name.clone());
        assert_eq!(now.len(), before.len() + 1, "{:?}", now.iter().map(|l| &l.race.id).collect::<Vec<_>>());
        assert_eq!(name(&now, "a-players-race").as_deref(), Some("OURS"));
        // (a copy of a race that keeps its times under a name of its own: under the copy's id)
        let key = |id: &str| now.iter().find(|l| l.race.id == id).unwrap().race.runs_key().to_string();
        assert_ne!(before[0].race.runs_key(), first.as_str());
        assert_eq!((key("a-players-race").as_str(), key(first).as_str()), ("a-players-race", before[0].race.runs_key()));
        assert!(!before[0].race.description.is_empty());
        let said = |r: &Races| r.iter().find(|l| l.race.id == *first).map(|l| l.race.description.clone());
        assert_eq!(said(&now).as_deref(), Some("EDITED"));
        assert_eq!(said(&broken), Some(before[0].race.description.clone()), "the game's own");
    }

    #[test]
    fn a_start_is_named_by_its_word_or_the_races_id() {
        for l in races().iter() {
            assert!(l.starts_at(&l.race.id) && l.starts_at(&l.race.start.to_uppercase()));
            assert!(!l.starts_at("nowhere at all"));
        }
    }
}

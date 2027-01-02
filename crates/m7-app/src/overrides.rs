//! What is put over a set's bricks when they are drawn, read from the source files of its folder
//! `overrides/` (`m7_scene::overrides`; docs/superpowers/specs/2026-12-28-overrides-design.md). In
//! this stage: the models of the kinds of tree, `models/<kind>.glb`; what stands in a place, with
//! what of the map goes for it ([`Places`]); and the ground's colours by area (`area_look`), of the places' files too. A file that does not read is
//! left out and named in the log, and what it is for is drawn as the code draws it. A folder on this disk
//! is read again when a file of it changes (`overrides_watch`), and one given for the run
//! (`--overrides DIR`) stands for every set's own.

use crate::area_look::{near, Areas};
use crate::landmark_models::{landmark, Landmark};
use crate::tree_models::{tree_model, TreeModel, KINDS};
use crate::world_store::{overrides_files, overrides_in, read_override};
use bevy::platform::time::Instant;
use m7_scene::outline;
use m7_scene::overrides::{checksum, rel, Listed, Part, FOLDER};
use m7_scene::s2cell::Cell;
use m7_scene::tree_rules::{self, Rules};
use m7_scene::{placed, taken};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

/// What a set's overrides say, in memory.
#[derive(Clone, Default)]
pub(crate) struct Overrides {
    /// The models of the kinds of tree, by the kind (`m7_scene::format::Tree::kind`).
    pub trees: BTreeMap<u8, Arc<TreeModel>>,
    /// Of the files that were taken in, their names and their bytes; 0 where there is none.
    pub sum: u64,
    /// What stands where, and what goes for it: one reading for the whole run (`look_again`).
    pub places: Arc<Places>,
    /// How the ground looks by area.
    pub look: Arc<Areas>,
    /// What each places' file says of that, by its name in the set: one that stops reading keeps what it gave.
    looks: Looks,
    /// The file each kind's model was read from: its name and its checksum.
    taken: BTreeMap<u8, String>,
}

type Looks = BTreeMap<String, Vec<placed::Look>>;

impl Overrides {
    /// Takes these looks in the place of its own.
    fn look(&mut self, looks: Looks) {
        self.look = Arc::new(Areas::of(
            looks.iter().map(|(file, l)| (file.as_str(), &l[..])),
        ));
        self.looks = looks;
    }
}

/// The kind of tree the file `path` of a part is the model of, with its key.
fn kind_of(path: &str) -> Option<(&'static str, u8)> {
    let key = path.strip_prefix("models/")?.strip_suffix(".glb")?;
    KINDS.into_iter().find(|k| k.0 == key)
}

/// Read from what `files` lists; every fault as a line, and what has one is left out. A file nothing
/// here is made of (another model, a place's file) is not asked for.
#[cfg(test)]
pub(crate) fn read(
    files: &[(Part, Listed)],
    get: &dyn Fn(Part, &Listed) -> Result<Vec<u8>, String>,
) -> (Overrides, Vec<String>) {
    read_over(files, get, &Overrides::default())
}

/// `read`, where what `before` has of a kind stands for a file of it that has a fault now.
fn read_over(
    files: &[(Part, Listed)],
    get: &dyn Fn(Part, &Listed) -> Result<Vec<u8>, String>,
    before: &Overrides,
) -> (Overrides, Vec<String>) {
    let (mut out, mut faults) = (Overrides::default(), Vec::new());
    for (part, file) in files {
        let Some((key, kind)) = kind_of(&file.path) else {
            continue;
        };
        let name = rel(*part, &file.path);
        if out.trees.contains_key(&kind) {
            faults.push(format!("{name}: a second model of {key}"));
            continue;
        }
        match get(*part, file).and_then(|b| Ok((checksum(&b), tree_model(&name, &b, key)?))) {
            Ok((sum, model)) => {
                out.trees.insert(kind, Arc::new(model));
                out.taken.insert(kind, format!("{name} {sum:016x}\n"));
            }
            Err(e) => {
                faults.push(e);
                if let (Some(m), Some(t)) = (before.trees.get(&kind), before.taken.get(&kind)) {
                    out.trees.insert(kind, m.clone());
                    out.taken.insert(kind, t.clone());
                }
            }
        }
    }
    if !out.taken.is_empty() {
        let all: String = out.taken.values().map(String::as_str).collect();
        out.sum = checksum(all.as_bytes()).max(1);
    }
    (out, faults)
}

/// The set's own overrides, read now, and their faults, those of the places' models too
/// (`--check-bricks`).
pub(crate) fn read_set(root: &Path) -> (Overrides, Vec<String>) {
    let (mut out, mut faults) = read_for(None, root);
    let (places, wrong) = places_for(None, root);
    faults.extend(wrong);
    faults.extend(places.check());
    out.look(places.looks());
    out.places = Arc::new(places);
    (out, faults)
}

// ---- What stands in a place --------------------------------------------------------------

/// Why a file is not there to be read.
pub(crate) enum Unread {
    /// It is not in the set, or what is there is not it.
    Gone(String),
    /// An address did not answer: it may do so later.
    Silent(String),
}

type Get = Box<dyn Fn(Part, &Listed) -> Result<Vec<u8>, Unread> + Send + Sync>;
/// What a file gives, read once it is asked for; locked while it is read.
struct Late<T> {
    file: Listed,
    read: Mutex<Reading<T>>,
}

struct Reading<T> {
    made: Option<Option<Arc<T>>>,
    /// Since when it does not answer.
    silent: Option<Instant>,
}

impl<T> Late<T> {
    fn of(file: &Listed) -> Late<T> {
        Late {
            file: file.clone(),
            read: Mutex::new(Reading {
                made: None,
                silent: None,
            }),
        }
    }
}

/// How long a file is asked for that an address does not answer for, each time a brick needs it, before the run
/// goes on without it [s]. (Our choice: the ground matters more than what stands on it. The store asks for a
/// brick again 2, 7, 17 and 47 s after its first failure, so with this it is there without the landmark after 17.)
const PATIENCE: Duration = Duration::from_secs(10);

/// What the text files of a set say of its places. They alone are read when the set is opened: over an
/// address each file is a request, and a car may never come near most places. A place's model, and its list of
/// trees, are read when a brick that they can reach is joined (`model`, `list`).
#[derive(Default)]
pub(crate) struct Places {
    /// The places' files, by their names in the set: `<place>.ron` of `open/` or `ours/`.
    pub files: BTreeMap<String, (Part, placed::File)>,
    /// What of the map goes: `osm/<place>.json`.
    pub taken: BTreeMap<String, Vec<taken::Taken>>,
    /// The models the places name that are there.
    models: BTreeMap<(Part, String), Late<Landmark>>,
    /// The shares of the kinds of tree by area: `ours/trees.ron`.
    pub rules: Rules,
    /// The trees given one by one that the places name.
    pub trees: Vec<OneByOne>,
    /// The text files that did not answer (`places`).
    unanswered: Vec<String>,
    get: Option<Get>,
    patience: Duration,
}

/// Trees given one by one, as a place's file names them.
pub(crate) struct OneByOne {
    /// The file and the entry, for the log.
    pub name: String,
    /// Corners in turn, latitude and longitude [deg].
    pub outline: Vec<[f64; 2]>,
    part: Part,
    trees: Late<Vec<tree_rules::Listed>>,
}

/// The rules for trees by area.
const TREES: &str = "trees.ron";

/// Whether the file `path` of `part` is a place's, and whether it is one of the map's part.
fn place_file(part: Part, path: &str) -> bool {
    !path.contains('/') && part != Part::Osm && path != TREES && path.ends_with(".ron")
}

fn taken_file(part: Part, path: &str) -> bool {
    !path.contains('/') && part == Part::Osm && path.ends_with(".json")
}

fn model_path(key: &str) -> String {
    format!("models/{key}.glb")
}

impl Places {
    /// The text files among `files` read, and every fault in them as a line; what has one is left out.
    pub(crate) fn of(files: &[(Part, Listed)], get: Get) -> (Places, Vec<String>) {
        let (mut out, mut faults) = (
            Places {
                patience: PATIENCE,
                ..Default::default()
            },
            Vec::new(),
        );
        for (part, file) in files {
            let (place, gone) = (place_file(*part, &file.path), taken_file(*part, &file.path));
            let rules = file.path == TREES;
            if !place && !gone && !rules {
                continue;
            }
            let name = rel(*part, &file.path);
            if rules && *part != Part::Ours {
                faults.push(format!(
                    "{name}: the rules for trees are read in ours/ alone"
                ));
                continue;
            }
            let text = match get(*part, file) {
                Ok(b) => String::from_utf8(b).map_err(|e| e.to_string()),
                Err(Unread::Gone(e)) => Err(e),
                Err(Unread::Silent(e)) => {
                    out.unanswered.push(format!("{name}: {e}"));
                    continue;
                }
            };
            let read = text.and_then(|t| {
                if gone {
                    out.taken.insert(name.clone(), taken::of(&t)?);
                } else if rules {
                    out.rules = tree_rules::of(&t)?;
                } else {
                    out.files.insert(name.clone(), (*part, placed::of(&t)?));
                }
                Ok(())
            });
            faults.extend(read.err().map(|e| format!("{name}: {e}")));
        }
        for (name, (part, file)) in &out.files {
            for p in &file.places {
                if KINDS.iter().any(|k| k.0 == p.model) {
                    faults.push(format!(
                        "{name}: {}: {} is a kind of tree, and no landmark",
                        p.label, p.model
                    ));
                    continue;
                }
                // (of its own part alone: no file names one of another part)
                match files
                    .iter()
                    .find(|(q, l)| q == part && l.path == model_path(&p.model))
                {
                    Some((_, l)) => {
                        _ = out
                            .models
                            .entry((*part, p.model.clone()))
                            .or_insert_with(|| Late::of(l))
                    }
                    None => faults.push(format!(
                        "{name}: no model {}",
                        rel(*part, &model_path(&p.model))
                    )),
                }
            }
        }
        out.name_lists(files, &mut faults);
        out.get = Some(get);
        (out, faults)
    }

    /// The lists of trees that the places name, in the files' order. One that is not there is a fault, and so is one
    /// whose outline lies over that of one before it: a tree there would stand twice.
    fn name_lists(&mut self, files: &[(Part, Listed)], faults: &mut Vec<String>) {
        let ring = |o: &[[f64; 2]]| -> Vec<_> { o.iter().map(|p| placed::steps(*p)).collect() };
        for (file, (part, f)) in &self.files {
            for t in &f.trees {
                let name = format!("{file}: {}", t.label);
                let there = files.iter().find(|(q, l)| q == part && l.path == t.list);
                let Some((_, l)) = there else {
                    faults.push(format!("{name}: no list {}", rel(*part, &t.list)));
                    continue;
                };
                let mine = ring(&t.outline);
                let under = self
                    .trees
                    .iter()
                    .find(|o| outline::over(&ring(&o.outline), &mine));
                if let Some(o) = under {
                    faults.push(format!("{name}: its outline lies over that of {}", o.name));
                    continue;
                }
                self.trees.push(OneByOne {
                    name,
                    outline: t.outline.clone(),
                    part: *part,
                    trees: Late::of(l),
                });
            }
        }
    }

    /// What its files say of how the ground looks.
    fn looks(&self) -> Looks {
        let some = self.files.iter().filter(|f| !f.1 .1.look.is_empty());
        some.map(|(name, f)| (name.clone(), f.1.look.clone()))
            .collect()
    }

    /// The trees of list `n` (of `trees`), as `model`.
    pub(crate) fn list(&self, n: usize) -> Result<Option<Arc<Vec<tree_rules::Listed>>>, String> {
        let t = &self.trees[n];
        self.read_list(t, &|e| {
            bevy::log::warn!("{e}: left out, and the trees that the lidar shows there stay")
        })
    }

    fn read_list(
        &self,
        t: &OneByOne,
        say: &dyn Fn(String),
    ) -> Result<Option<Arc<Vec<tree_rules::Listed>>>, String> {
        let name = rel(t.part, &t.trees.file.path);
        self.late(t.part, &t.trees, say, &|b| {
            let text = String::from_utf8(b).map_err(|e| e.to_string());
            let all = text.and_then(|t| tree_rules::list(&t));
            let all = all.map_err(|e| format!("{name}: {e}"))?;
            let ring: Vec<_> = t.outline.iter().map(|p| placed::steps(*p)).collect();
            let out = |l: &&tree_rules::Listed| !outline::holds(&ring, placed::steps(l.at));
            let out = all.iter().filter(out).count();
            if out > 0 {
                bevy::log::info!(
                    "{}: {out} of the trees in {name} lie outside its outline: left out",
                    t.name
                );
            }
            Ok(all)
        })
    }

    /// Where the parts stand that are to be seen from far (latitude, longitude); None while a text file did not answer.
    pub(crate) fn from_far(&self) -> Option<Vec<[f64; 2]>> {
        let parts = self
            .files
            .values()
            .flat_map(|f| &f.1.places)
            .flat_map(|p| &p.parts);
        let far = parts.filter(|p| p.shown == placed::Shown::Always);
        self.unanswered
            .is_empty()
            .then(|| far.map(|p| p.at).collect())
    }

    /// The model `key` of a part, read when it is first asked for and kept. `Ok(None)`: it is not there or
    /// has a fault, which is said once. An error: it did not answer, and is asked for again next time, for a
    /// while (`PATIENCE`).
    pub(crate) fn model(&self, part: Part, key: &str) -> Result<Option<Arc<Landmark>>, String> {
        self.read(part, key, &|e| {
            bevy::log::warn!("{e}: left out, and what it would stand for stays")
        })
    }

    fn read(
        &self,
        part: Part,
        key: &str,
        say: &dyn Fn(String),
    ) -> Result<Option<Arc<Landmark>>, String> {
        let Some(model) = self.models.get(&(part, key.to_string())) else {
            return Ok(None);
        };
        let name = rel(part, &model.file.path);
        self.late(part, model, say, &|b| {
            landmark(key, &b).map_err(|e| e.replacen(&format!("{key}.glb"), &name, 1))
        })
    }

    /// What `made` makes of a file, read when it is first asked for and kept (`model`).
    fn late<T>(
        &self,
        part: Part,
        what: &Late<T>,
        say: &dyn Fn(String),
        made: &dyn Fn(Vec<u8>) -> Result<T, String>,
    ) -> Result<Option<Arc<T>>, String> {
        let Some(get) = &self.get else {
            return Ok(None);
        };
        let mut reading = what.read.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = &reading.made {
            return Ok(m.clone());
        }
        let name = rel(part, &what.file.path);
        let read = match get(part, &what.file) {
            Ok(b) => made(b),
            Err(Unread::Gone(e)) => Err(format!("{name}: {e}")),
            Err(Unread::Silent(e))
                if reading.silent.get_or_insert_with(Instant::now).elapsed() < self.patience =>
            {
                return Err(format!("{name}: {e}"))
            }
            Err(Unread::Silent(e)) => Err(format!("{name}: {e}")),
        };
        let made = read.map_err(say).ok().map(Arc::new);
        reading.made = Some(made.clone());
        Ok(made)
    }

    /// Reads every model and every list the places name: a line for each that has a fault, and for each part a place
    /// names that its model does not have. (To be asked before `model` and `list`: a fault is said once.)
    pub(crate) fn check(&self) -> Vec<String> {
        let faults = std::cell::RefCell::new(Vec::new());
        for (name, (part, file)) in &self.files {
            for p in &file.places {
                match self.read(*part, &p.model, &|e| faults.borrow_mut().push(e)) {
                    Err(e) => faults.borrow_mut().push(e),
                    Ok(None) => {}
                    Ok(Some(m)) => {
                        let not = p
                            .parts
                            .iter()
                            .filter(|q| m.parts.iter().all(|h| h.name != q.node));
                        faults.borrow_mut().extend(not.map(|q| {
                            format!(
                                "{name}: {}: \"{}\" is no part of {}",
                                p.label,
                                q.node,
                                rel(*part, &model_path(&p.model))
                            )
                        }));
                    }
                }
            }
        }
        for t in &self.trees {
            let read = self.read_list(t, &|e| faults.borrow_mut().push(e));
            faults.borrow_mut().extend(read.err());
        }
        faults.into_inner()
    }
}

/// What the set at `root` says of its places, read now: of the folder `given`, else of its own.
pub(crate) fn places_for(given: Option<&Path>, root: &Path) -> (Places, Vec<String>) {
    // (a list that does not read is said with the trees' models, which ask for it too)
    let (files, list) = match given.map_or_else(|| overrides_files(root), |d| Ok(overrides_in(d))) {
        Ok(f) => (f, None),
        Err(e) => (Vec::new(), Some(e).filter(|_| may_answer(root))),
    };
    let (dir, root) = (given.map(Path::to_path_buf), root.to_path_buf());
    let get = move |part: Part, file: &Listed| match &dir {
        Some(dir) => std::fs::read(dir.join(part.name()).join(&file.path))
            .map_err(|e| Unread::Gone(e.to_string())),
        None => read_override(&root, part, file).map_err(|e| {
            // (what an address has not, and what it has in the file's place, is not there; the rest is)
            let answered =
                crate::world_bricks::is_absent(&e) || e.contains(crate::world_fetch::DAMAGED);
            if answered || !may_answer(&root) {
                Unread::Gone(e)
            } else {
                Unread::Silent(e)
            }
        }),
    };
    let (mut out, faults) = Places::of(&files, Box::new(get));
    out.unanswered.extend(list);
    (out, faults)
}

/// Whether what the set at `root` did not give may come later: it is read from an address, and that has answered in
/// this run. (With the network down a set is read from its cache: a file that is not there will not come.)
fn may_answer(root: &Path) -> bool {
    crate::world_fetch::fetched_at(root).is_some_and(|f| f.answers())
}

/// What the set at `root` is drawn with, read now: of the folder `given`, else of its own.
fn read_for(given: Option<&Path>, root: &Path) -> (Overrides, Vec<String>) {
    read_for_over(given, root, &Overrides::default())
}

fn read_for_over(
    given: Option<&Path>,
    root: &Path,
    before: &Overrides,
) -> (Overrides, Vec<String>) {
    if let Some(dir) = given {
        let get = |part: Part, file: &Listed| {
            let at = dir.join(part.name()).join(&file.path);
            std::fs::read(&at).map_err(|e| format!("{}: {e}", rel(part, &file.path)))
        };
        return read_over(&overrides_in(dir), &get, before);
    }
    match overrides_files(root) {
        Ok(files) => read_over(
            &files,
            &|part, file| read_override(root, part, file),
            before,
        ),
        Err(e) => (Overrides::default(), vec![e]),
    }
}

/// What the places' files of the folder `given`, else of the set at `root`, say now of how the ground looks: of one that
/// does not read, what it gave `before`. And every fault in them.
fn looks_again(given: Option<&Path>, root: &Path, before: &Looks) -> (Looks, Vec<String>) {
    // (a list that does not read is said with the trees' models, which ask for it too)
    let files = match given.map_or_else(|| overrides_files(root), |d| Ok(overrides_in(d))) {
        Ok(f) => f,
        Err(_) => return (before.clone(), Vec::new()),
    };
    let (mut out, mut faults) = (Looks::new(), Vec::new());
    for (part, file) in files.iter().filter(|f| place_file(f.0, &f.1.path)) {
        let name = rel(*part, &file.path);
        let bytes = match given {
            Some(d) => {
                std::fs::read(d.join(part.name()).join(&file.path)).map_err(|e| e.to_string())
            }
            None => read_override(root, *part, file),
        };
        let text = bytes.and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()));
        let look = match text.and_then(|t| placed::of(&t)) {
            Ok(f) => Some(f.look),
            Err(e) => {
                faults.push(format!("{name}: {e}"));
                before.get(&name).cloned()
            }
        };
        if let Some(l) = look.filter(|l| !l.is_empty()) {
            out.insert(name, l);
        }
    }
    (out, faults)
}

// ---- The folder given for a run ----------------------------------------------------------

/// The folder read in the place of every set's own: `--overrides DIR`, else `M7_OVERRIDES`.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the option is for the desktop)
pub fn given(args: &[String]) -> Option<PathBuf> {
    let dir = crate::cli::value(args, "--overrides").or_else(|| std::env::var("M7_OVERRIDES").ok());
    dir.filter(|d| !d.is_empty()).map(PathBuf::from)
}

/// This run's (`install`).
static GIVEN: OnceLock<PathBuf> = OnceLock::new();

/// Whether `dir` can be given: a folder that holds one of the three parts at least.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the option is for the desktop)
fn usable(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err(format!("--overrides {}: no such folder", dir.display()));
    }
    if !Part::ALL.iter().any(|p| dir.join(p.name()).is_dir()) {
        return Err(format!("--overrides {}: none of osm/, open/ and ours/ is in it (the repository's folder is assets/overrides)", dir.display()));
    }
    Ok(())
}

/// Takes the folder given for this run, if one is, before any brick is drawn.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the option is for the desktop)
pub fn install(given: Option<PathBuf>) -> Result<(), String> {
    let Some(dir) = given else { return Ok(()) };
    usable(&dir)?;
    // (printed, as the models' lines are: there is no log yet)
    println!(
        "overrides: {} in the place of the bricks' own",
        dir.display()
    );
    GIVEN
        .set(dir)
        .map_err(|_| "--overrides: given twice".to_string())
}

/// The folder on this disk whose files the set at `root` is read from, if it is one: the given one, or
/// `overrides/` of a set that is a folder, there or not yet. None for a zip and an address.
pub fn folder_of(root: &Path) -> Option<PathBuf> {
    folder_for(GIVEN.get().map(PathBuf::as_path), root)
}

fn folder_for(given: Option<&Path>, root: &Path) -> Option<PathBuf> {
    let own =
        || (root.is_dir() && !crate::world_fetch::is_fetched(root)).then(|| root.join(FOLDER));
    given.map(Path::to_path_buf).or_else(own)
}

// ---- What was read -----------------------------------------------------------------------

/// A folder's files, as a change shows: their names, sizes and modification times.
type Stamps = Vec<(String, u64, Option<SystemTime>)>;

fn stamps(root: &Path) -> Stamps {
    let Some(dir) = folder_of(root) else {
        return Vec::new();
    };
    let one = |(part, file): (Part, Listed)| {
        let m = std::fs::metadata(dir.join(part.name()).join(&file.path)).ok();
        (
            rel(part, &file.path),
            m.as_ref().map_or(0, |m| m.len()),
            m.and_then(|m| m.modified().ok()),
        )
    };
    overrides_in(&dir).into_iter().map(one).collect()
}

/// A set's overrides once read, with its folder's files as they were just before.
struct Kept {
    seen: Stamps,
    made: Arc<Overrides>,
    /// Since when a text file of its places does not answer.
    silent: Option<Instant>,
}

/// Locked while they are read.
type Slot = Arc<Mutex<Option<Kept>>>;

fn slot(root: &Path) -> Slot {
    static SETS: Mutex<Vec<(PathBuf, Slot)>> = Mutex::new(Vec::new());
    let mut sets = SETS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = sets.iter().find(|s| s.0 == root) {
        return s.1.clone();
    }
    let s = Slot::default();
    sets.push((root.into(), s.clone()));
    s
}

/// What a place's file says that the game does not act on yet.
fn unused(f: &placed::File) -> Vec<&'static str> {
    let not = [
        ("ground", f.ground.is_empty()),
        ("faces", f.faces.is_empty()),
    ];
    not.iter().filter(|s| !s.1).map(|s| s.0).collect()
}

/// The overrides of the set at `root`, read once and kept, their faults said in the log once.
pub(crate) fn of(root: &Path) -> Arc<Overrides> {
    let slot = slot(root);
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    let kept = slot.get_or_insert_with(|| {
        let seen = stamps(root);
        let given = GIVEN.get().map(PathBuf::as_path);
        let (mut made, mut faults) = read_for(given, root);
        let (places, wrong) = places_for(given, root);
        faults.extend(wrong);
        for f in faults {
            bevy::log::warn!("{}: {f}: left out", root.display());
        }
        for (name, (_, f)) in &places.files {
            let not = unused(f);
            if !not.is_empty() {
                bevy::log::info!(
                    "{}: {name}: its {} are not used by this game yet",
                    root.display(),
                    not.join(", ")
                );
            }
        }
        made.look(places.looks());
        if places.unanswered.is_empty() {
            say_outside(root, &made.look, &places);
        }
        made.places = Arc::new(places);
        Kept {
            seen,
            made: Arc::new(made),
            silent: None,
        }
    });
    kept.made.clone()
}

/// What stands in the places of the set at `root`, for a brick that is joined. Where a text file did not answer it is
/// asked for again, for a while (`PATIENCE`): until then this is an error, and the brick waits as for a part of its own.
pub(crate) fn places(root: &Path) -> Result<Arc<Places>, String> {
    let now = of(root).places.clone();
    if now.unanswered.is_empty() {
        return Ok(now);
    }
    let slot = slot(root);
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    let Some(kept) = slot.as_mut() else {
        return Ok(now);
    };
    if kept.made.places.unanswered.is_empty() {
        return Ok(kept.made.places.clone());
    }
    // (those that answered come from the fetcher's cache: the network is asked for the others alone)
    let (mut places, faults) = places_for(GIVEN.get().map(PathBuf::as_path), root);
    if !places.unanswered.is_empty()
        && kept.silent.get_or_insert_with(Instant::now).elapsed() < now.patience
    {
        return Err(places.unanswered.join("; "));
    }
    for f in faults
        .into_iter()
        .chain(std::mem::take(&mut places.unanswered))
    {
        bevy::log::warn!("{}: {f}: left out", root.display());
    }
    let places = Arc::new(places);
    let mut made = Overrides {
        places: places.clone(),
        ..(*kept.made).clone()
    };
    made.look(places.looks());
    say_outside(root, &made.look, &places);
    // (what was drawn before the answer came has the colours of before)
    let other = made.look.stamp() != kept.made.look.stamp();
    kept.made = Arc::new(made);
    if other {
        GENERATION.fetch_add(1, Ordering::Release);
    }
    Ok(places)
}

/// Says which of the areas lie nowhere in the set at `root`, nor beside its ground.
fn say_outside(root: &Path, look: &Areas, places: &Places) {
    // (those with colours or beds are the look's)
    let looks = places
        .files
        .iter()
        .flat_map(|(name, f)| f.1.look.iter().map(move |l| (name, l)));
    let kinds: Vec<_> = looks
        .filter(|(_, l)| l.ground.is_some() && !crate::area_look::drawn(l))
        .collect();
    if look.is_empty() && places.rules.areas.is_empty() && kinds.is_empty() {
        return;
    }
    let far = |outline: &[[f64; 2]], c: &[Cell]| !c.iter().any(|c| near(outline, *c));
    let names = crate::world_folders::cells(root).map_or(Vec::new(), |c| {
        let trees = places.rules.areas.iter().filter(|a| far(&a.outline, &c));
        let trees = trees.map(|a| format!("{}: {}", rel(Part::Ours, TREES), a.label));
        let kinds = kinds.iter().filter(|(_, l)| far(&l.outline, &c));
        let kinds = kinds.map(|(name, l)| format!("{name}: {}", l.label));
        look.outside(&c)
            .into_iter()
            .chain(trees)
            .chain(kinds)
            .collect()
    });
    if !names.is_empty() {
        bevy::log::info!(
            "{}: nothing of the set lies in the areas {}",
            root.display(),
            names.join(", ")
        );
    }
}

/// Whether the folder the set's overrides were read from has changed since (never before they are read
/// first).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the watch is native)
pub fn changed(root: &Path) -> bool {
    let slot = slot(root);
    let slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    slot.as_ref().is_some_and(|k| k.seen != stamps(root))
}

/// Those of the changed files that a place is made of. They are not taken in while the game runs: what is
/// joined later would not agree with what was joined before. The next start reads them. (A places' file in which nothing
/// but the ground's colours changed is not one of them, nor one that does not read now: what it will say nobody knows.)
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the watch is native)
pub fn late(root: &Path) -> Vec<String> {
    let slot = slot(root);
    let slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    let Some(k) = slot.as_ref() else {
        return Vec::new();
    };
    let now = stamps(root);
    let other = |a: &Stamps, b: &Stamps| -> Vec<String> {
        a.iter()
            .filter(|f| !b.contains(f))
            .map(|f| f.0.clone())
            .collect()
    };
    let mut names = [other(&k.seen, &now), other(&now, &k.seen)].concat();
    names.sort();
    names.dedup();
    let model = |part: Part, path: &str| {
        k.made
            .places
            .models
            .keys()
            .any(|m| m.0 == part && model_path(&m.1) == path)
    };
    let list = |part: Part, path: &str| {
        let mut all = k.made.places.trees.iter();
        all.any(|t| t.part == part && t.trees.file.path == path)
    };
    let dir = folder_of(root);
    // (what the rules say now, None where they do not read)
    let rules = || match std::fs::read_to_string(dir.as_ref()?.join(Part::Ours.name()).join(TREES))
    {
        Ok(t) => tree_rules::of(&t).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Rules::default()),
        Err(_) => None,
    };
    let waits = |name: &str, path: &str, part: Part| {
        let read = |d: &PathBuf| std::fs::read_to_string(d.join(part.name()).join(path));
        let now = match dir.as_ref().map(read) {
            Some(Ok(t)) => placed::of(&t).ok(),
            Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => None,
            _ => Some(placed::File::default()),
        };
        let first = k.made.places.files.get(name).map(|f| f.1.without_colours());
        now.is_some_and(|f| f.without_colours() != first.unwrap_or_default())
    };
    let is = |n: &String| {
        m7_scene::overrides::known(n).is_some_and(|(part, path)| {
            if place_file(part, &path) {
                return waits(n, &path, part);
            }
            if part == Part::Ours && path == TREES {
                return rules().is_some_and(|r| r != k.made.places.rules);
            }
            taken_file(part, &path) || model(part, &path) || list(part, &path)
        })
    };
    names.retain(is);
    names
}

/// Reads the folder's models of trees and the ground's colours again. `Ok(true)`: what it says changed and was taken in; `Ok(false)`: the same;
/// `Err`: a file does not read, and what was read of it before stays (the others are taken in all the
/// same: `generation` says whether anything was).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the watch is native)
pub fn look_again(root: &Path) -> Result<bool, String> {
    let slot = slot(root);
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    // (the files as they are before the reading: one that is still being written is seen again)
    let seen = stamps(root);
    let before = slot.as_ref().map(|k| k.made.clone()).unwrap_or_default();
    let given = GIVEN.get().map(PathBuf::as_path);
    let (mut made, mut faults) = read_for_over(given, root, &before);
    let (looks, wrong) = looks_again(given, root, &before.looks);
    faults.extend(wrong);
    made.look(looks);
    made.places = before.places.clone();
    let other = made.sum != before.sum || made.look.stamp() != before.look.stamp();
    *slot = Some(Kept {
        seen,
        made: if other { Arc::new(made) } else { before },
        silent: None,
    });
    if other {
        GENERATION.fetch_add(1, Ordering::Release);
    }
    if faults.is_empty() {
        Ok(other)
    } else {
        Err(faults.join("; "))
    }
}

static GENERATION: AtomicU32 = AtomicU32::new(0);

/// Counts the times the overrides of any set were taken in anew.
pub fn generation() -> u32 {
    GENERATION.load(Ordering::Acquire)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::glb;
    use bevy::prelude::{Color, ColorToComponents};

    /// The repository's folder `assets/`, whose `overrides/` a set takes: a root as a set's is.
    pub(crate) fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    const CYPRESS: &str = "models/cypress.glb";

    /// The repository's cypress, changed.
    pub(crate) fn cypress(change: impl FnOnce(&mut glb::Scene)) -> Vec<u8> {
        let mut s =
            glb::read(&std::fs::read(assets().join("overrides/ours").join(CYPRESS)).unwrap());
        change(&mut s);
        glb::write(&s)
    }

    /// Makes the cypress `s` the model of the kind `key`: its root's name and its foliage's.
    fn rename(s: &mut glb::Scene, key: &str) {
        s.nodes
            .iter_mut()
            .filter(|n| n.name == "cypress")
            .for_each(|n| n.name = key.into());
        s.materials[0].name = format!("foliage_{key}");
    }

    /// What `trunked` colours the foliage and the trunk (sRGB): the code's cypress, its trunks.
    pub(crate) const FOLIAGE: [f32; 4] = [0.15, 0.29, 0.15, 1.0];
    const TRUNK: [f32; 4] = [0.40, 0.30, 0.20, 1.0];

    /// The cypress's shape as the model of the kind `key`, the first triangle of either node a trunk's.
    pub(crate) fn trunked(key: &str) -> Vec<u8> {
        cypress(|s| {
            rename(s, key);
            let mut trunk = s.materials[0].clone();
            trunk.name = "trunk".into();
            trunk.colour = Color::srgba(TRUNK[0], TRUNK[1], TRUNK[2], TRUNK[3])
                .to_linear()
                .to_f32_array();
            s.materials.push(trunk);
            for m in &mut s.meshes {
                let p = &mut m.primitives[0];
                let rest = glb::Primitive {
                    material: 0,
                    pos: p.pos.split_off(3),
                    nor: p.nor.split_off(3),
                    col: None,
                };
                p.material = 1;
                m.primitives.push(rest);
            }
        })
    }

    /// `trunked`, whose foliage has these tones beside its own (linear).
    pub(crate) fn toned(key: &str, more: &[[f32; 3]]) -> Vec<u8> {
        let mut s = glb::read(&trunked(key));
        let own = &s.materials[0].colour[..3];
        let all: Vec<f32> = own.iter().chain(more.iter().flatten()).copied().collect();
        say_tones(&mut s, serde_json::json!(all));
        glb::write(&s)
    }

    fn say_tones(s: &mut glb::Scene, tones: serde_json::Value) {
        let near = s.nodes.iter_mut().find(|n| n.name == "near").unwrap();
        near.extras = Some(serde_json::json!({ "m7_lighter": "lighter", "m7_tones": tones }));
    }

    /// A set's overrides that have one model, of this kind.
    pub(crate) fn one_of(kind: u8, model: Vec<u8>) -> Overrides {
        let key = KINDS.iter().find(|k| k.1 == kind).unwrap().0;
        let (o, faults) = read_of(&[(Part::Ours, &format!("models/{key}.glb"), model)]);
        assert!(faults.is_empty(), "{faults:?}");
        o
    }

    /// The made-up open country as a set of its own, with its villages, and a round tree every 24 m from
    /// the western one to past the middle: the lidar's tops there, on ground the map calls no wood.
    pub(crate) fn wooded(name: &str) -> PathBuf {
        let (map, mut ground) = crate::made::country_records();
        let node =
            crate::made::middle(crate::made::cell()).map(|v| (v / m7_open_format::NODE) as i64);
        ground.tops = (-20..=20)
            .flat_map(|k| {
                (-40..=20).map(move |i| m7_open_format::Top {
                    k: node[1] + 12 * k,
                    i: node[0] + 12 * i,
                    dm: 60,
                    low: false,
                })
            })
            .collect();
        let map = crate::world_folders::with_villages(map);
        crate::world_folders::set_of(name, map, ground)
    }

    /// Puts the cypress's shape into the set at `root` as the model of its round trees, in this colour
    /// (linear).
    pub(crate) fn round_model(root: &Path, colour: [f32; 4]) {
        let to = root.join("overrides/ours/models");
        std::fs::create_dir_all(&to).unwrap();
        let model = cypress(|s| {
            rename(s, "round");
            s.materials[0].colour = colour;
        });
        std::fs::write(to.join("round.glb"), model).unwrap();
    }

    /// What is read of files of these parts, paths and bytes, and the faults.
    fn read_of(files: &[(Part, &str, Vec<u8>)]) -> (Overrides, Vec<String>) {
        let listed: Vec<(Part, Listed)> = files
            .iter()
            .map(|f| {
                (
                    f.0,
                    Listed {
                        path: f.1.into(),
                        bytes: 0,
                        sum: 0,
                    },
                )
            })
            .collect();
        read(&listed, &|part, l| {
            files
                .iter()
                .find(|f| f.0 == part && f.1 == l.path)
                .map(|f| f.2.clone())
                .ok_or("not there".into())
        })
    }

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    #[test]
    fn a_trunk_has_a_colour_of_its_own() {
        let o = one_of(2, trunked("cypress"));
        for shape in [&o.trees[&2].near, &o.trees[&2].lighter] {
            for (n, f) in shape.iter().enumerate() {
                let want = if n == 0 { TRUNK } else { FOLIAGE };
                assert!(
                    f.shaded == (n > 0) && close(f.colour, want),
                    "{n}: {:?}",
                    f.colour
                );
            }
        }
    }

    #[test]
    fn our_own_cypress_is_read() {
        let o = of(&assets());
        let ours = KINDS
            .iter()
            .filter(|k| crate::tree_models::TREES.contains(&k.0));
        let mut ours: Vec<u8> = ours.map(|k| k.1).collect();
        ours.sort_unstable();
        assert_eq!(o.trees.keys().copied().collect::<Vec<_>>(), ours);
        let t = &o.trees[&2];
        assert_eq!((t.near.len(), t.lighter.len()), (30, 5));
        // (the code's own dark green, before a tree's shade)
        for f in t.near.iter().chain(&t.lighter) {
            assert!(f.shaded && close(f.colour, FOLIAGE), "{:?}", f.colour);
        }
        assert_ne!(o.sum, 0);
        assert!(Arc::ptr_eq(&o, &of(&assets())), "read twice");
    }

    #[test]
    fn a_model_that_does_not_read_is_left_out_and_said() {
        let good = cypress(|_| {});
        for (bytes, what) in [
            (b"no model".to_vec(), "not a GLB"),
            (good[..good.len() / 2].to_vec(), "not a GLB"),
            (
                cypress(|s| s.nodes.retain(|n| n.name != "lighter")),
                "no node \"lighter\"",
            ),
            (
                cypress(|s| {
                    s.nodes
                        .iter_mut()
                        .filter(|n| n.name == "near")
                        .for_each(|n| n.extras = None)
                }),
                "m7_lighter",
            ),
            (
                cypress(|s| {
                    s.nodes
                        .iter_mut()
                        .filter(|n| n.name == "near")
                        .for_each(|n| n.extras = Some(serde_json::json!({ "m7_lighter": "near" })))
                }),
                "m7_lighter",
            ),
            (
                cypress(|s| {
                    s.nodes
                        .iter_mut()
                        .filter(|n| n.name == "near")
                        .for_each(|n| n.mesh = None)
                }),
                "no triangles",
            ),
            (
                cypress(|s| s.materials[0].name = "bark".into()),
                "material \"bark\"",
            ),
            (
                cypress(|s| s.materials[0].name = "foliage_round".into()),
                "material \"foliage_round\"",
            ),
            (
                cypress(|s| s.materials[0].name = "trunk".into()),
                "no material \"foliage_cypress\"",
            ),
        ] {
            let (o, faults) = read_of(&[(Part::Ours, CYPRESS, bytes)]);
            assert!(o.trees.is_empty() && o.sum == 0, "{what}");
            assert!(
                faults.len() == 1
                    && faults[0].starts_with("overrides/ours/models/cypress.glb: ")
                    && faults[0].contains(what),
                "{what}: {faults:?}"
            );
        }
        // (a word to the game that it does not read, there or anywhere; another program's is let be)
        let word = |key: &str| Some(serde_json::json!({ key: "lighter", "m7_lighter": "lighter" }));
        let says = |name: &'static str, key: &str| {
            let extras = word(key);
            cypress(|s| s.nodes.iter_mut().find(|n| n.name == name).unwrap().extras = extras)
        };
        for (bytes, whose, key) in [
            (says("near", "m7_tone"), "node \"near\"", "m7_tone"),
            (says("lighter", "note"), "node \"lighter\"", "m7_lighter"),
            (says("cypress", "note"), "the root", "m7_lighter"),
            (
                cypress(|s| s.materials[0].extras = Some(serde_json::json!({ "m7_tones": [] }))),
                "material \"foliage_cypress\"",
                "m7_tones",
            ),
        ] {
            let (o, faults) = read_of(&[(Part::Ours, CYPRESS, bytes)]);
            assert!(o.trees.is_empty(), "{whose}, {key}");
            assert!(
                faults.len() == 1
                    && faults[0].starts_with("overrides/ours/models/cypress.glb: ")
                    && faults[0].contains(&format!("{whose}: its property \"{key}\"")),
                "{whose}, {key}: {faults:?}"
            );
        }
        let (o, faults) = read_of(&[(Part::Ours, CYPRESS, says("near", "note"))]);
        assert!(o.trees.len() == 1 && faults.is_empty(), "{faults:?}");
        // (tones that are no colours, or that do not begin with the foliage's own)
        let own = glb::read(&good).materials[0].colour;
        let json = |v: &[f32]| serde_json::json!(v);
        for tones in [
            serde_json::json!("green"),
            serde_json::json!([own[0], own[1], "blue"]),
            json(&[]),
            json(&own[..2]),
            json(&[own[0], own[1], own[2], 0.5]),
            json(&[own[0], own[1], own[2], 0.5, 1.5, 0.5]),
            json(&[0.5, 0.5, 0.5, own[0], own[1], own[2]]),
        ] {
            let bytes = cypress(|s| say_tones(s, tones.clone()));
            let (o, faults) = read_of(&[(Part::Ours, CYPRESS, bytes)]);
            assert!(o.trees.is_empty(), "{tones}");
            assert!(
                faults.len() == 1
                    && faults[0].starts_with("overrides/ours/models/cypress.glb: ")
                    && faults[0].contains("m7_tones"),
                "{tones}: {faults:?}"
            );
        }
        // (one that cannot be fetched, and a second model of one kind: the first by name stays)
        let (o, faults) = read(
            &[(
                Part::Ours,
                Listed {
                    path: CYPRESS.into(),
                    bytes: 0,
                    sum: 0,
                },
            )],
            &|_, _| Err("overrides/ours/models/cypress.glb: gone".into()),
        );
        assert!(
            o.trees.is_empty() && faults == ["overrides/ours/models/cypress.glb: gone"],
            "{faults:?}"
        );
        let (o, faults) = read_of(&[
            (Part::Open, CYPRESS, good.clone()),
            (Part::Ours, CYPRESS, good),
        ]);
        assert!(
            o.trees.len() == 1
                && faults.len() == 1
                && faults[0].contains("a second model of cypress"),
            "{faults:?}"
        );
    }

    #[test]
    fn a_set_without_overrides_has_none() {
        let dir = crate::world_bricks::tests::scratch("no-overrides");
        std::fs::create_dir_all(&dir).unwrap();
        let o = of(&dir);
        assert!(o.trees.is_empty() && o.sum == 0);
        let (o, faults) = read_of(&[]);
        assert!(o.trees.is_empty() && o.sum == 0 && faults.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// What a later stage reads, or a newer set has, is passed over: not even asked for.
    #[test]
    fn another_models_file_is_no_fault() {
        let files = [
            "models/tower.glb",
            "models/cypress/near.glb",
            "cypress.glb",
            "trees.ron",
            "arco-castle.trees.tsv",
        ];
        let listed: Vec<(Part, Listed)> = files
            .iter()
            .map(|f| {
                (
                    Part::Open,
                    Listed {
                        path: f.to_string(),
                        bytes: 0,
                        sum: 0,
                    },
                )
            })
            .collect();
        let (o, faults) = read(&listed, &|_, l| panic!("{} is asked for", l.path));
        assert!(
            o.trees.is_empty() && o.sum == 0 && faults.is_empty(),
            "{faults:?}"
        );
    }

    #[test]
    fn the_sum_says_what_is_read() {
        let one = |bytes: Vec<u8>| read_of(&[(Part::Ours, CYPRESS, bytes)]).0.sum;
        let (a, b) = (
            one(cypress(|_| {})),
            one(cypress(|s| s.materials[0].colour[0] += 0.1)),
        );
        assert_ne!(a, b);
        assert_eq!(a, one(cypress(|_| {})));
        let pine = |s: &mut glb::Scene| rename(s, "umbrella-pine");
        let (two, faults) = read_of(&[
            (Part::Ours, CYPRESS, cypress(|_| {})),
            (Part::Ours, "models/umbrella-pine.glb", cypress(pine)),
        ]);
        assert_eq!(
            (two.trees.keys().copied().collect::<Vec<_>>(), faults),
            (vec![1, 2], Vec::new())
        );
        assert!(two.sum != a && two.sum != b);
    }

    const PLACE: &str = r#"(drawn_from: "a test", places: [(label: "a mill", model: "mill", parts: [(node: "walls", at: (47.0, 9.0), heading_deg: 30.0)])])"#;
    const GONE: &str = r#"{"drawn_from": "a test", "elements": [{"type": "node", "id": -1, "lat": 47.0, "lon": 9.0, "tags": {"7m:replaced": "building"}}]}"#;

    /// The made-up area's tower, by another key.
    pub(crate) fn mill() -> Vec<u8> {
        let tower = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/made-up-area/overrides/open/models/tower.glb"
        );
        let mut s = glb::read(&std::fs::read(tower).unwrap());
        s.nodes
            .iter_mut()
            .filter(|n| n.name == "tower")
            .for_each(|n| n.name = "mill".into());
        glb::write(&s)
    }

    /// The places of a set with these files, what is wrong with them, and the files asked for so far. A file
    /// whose bytes are None does not answer.
    #[allow(clippy::type_complexity)]
    pub(crate) fn places(
        files: Vec<(Part, &'static str, Option<Vec<u8>>)>,
    ) -> (Places, Vec<String>, Arc<Mutex<Vec<String>>>) {
        let listed: Vec<(Part, Listed)> = files
            .iter()
            .map(|f| {
                (
                    f.0,
                    Listed {
                        path: f.1.into(),
                        bytes: 0,
                        sum: 0,
                    },
                )
            })
            .collect();
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let said = asked.clone();
        let get = move |part: Part, l: &Listed| {
            said.lock().unwrap().push(rel(part, &l.path));
            let f = files
                .iter()
                .find(|f| f.0 == part && f.1 == l.path)
                .ok_or(Unread::Gone("not there".into()))?;
            f.2.clone().ok_or(Unread::Silent("no connection".into()))
        };
        let (p, faults) = Places::of(&listed, Box::new(get));
        (p, faults, asked)
    }

    /// The text files alone are read when a set is opened: no model, and nothing of a later stage.
    #[test]
    fn opening_reads_no_model() {
        let (p, faults, asked) = places(vec![
            (Part::Osm, "mill.json", Some(GONE.into())),
            (Part::Open, "mill.ron", Some(PLACE.into())),
            (Part::Open, "mill.far.json", None),
            (Part::Open, "mill.trees.tsv", None),
            (Part::Open, "models/mill.glb", Some(mill())),
            (Part::Open, "models/other.glb", None),
            (Part::Ours, "trees.ron", Some(RULES.into())),
        ]);
        assert_eq!(faults, Vec::<String>::new());
        assert_eq!(
            *asked.lock().unwrap(),
            [
                "overrides/osm/mill.json",
                "overrides/open/mill.ron",
                "overrides/ours/trees.ron"
            ]
        );
        assert_eq!(p.rules.areas.len(), 1);
        assert_eq!(p.files["overrides/open/mill.ron"].1.places[0].model, "mill");
        assert_eq!(p.taken["overrides/osm/mill.json"].len(), 1);
    }

    const RULES: &str = r#"(drawn_from: "a test", areas: [(label: "the hill", kinds: { "olive": 40 }, outline: [(47.0, 9.0), (47.0, 9.1), (47.1, 9.1)])])"#;
    /// A place with a list, its outline a box `w` degrees wide from longitude `lon`.
    fn grove(lon: f64, w: f64) -> String {
        let (a, b) = (lon, lon + w);
        format!("(drawn_from: \"a test\", trees: [(label: \"a grove\", list: \"grove.tsv\", outline: [(47.0, {a}), (47.0, {b}), (47.1, {b}), (47.1, {a})])])")
    }
    const LIST: &str = "lat\tlon\theight\tkind\n47.05\t9.05\t5.2\tolive\n47.06\t9.06\t9\tcypress\n47.06\t9.9\t9\tround\n";

    /// A list is read when it is asked for, once; one that does not answer is asked again, for a while.
    #[test]
    fn a_list_is_read_once_and_one_that_does_not_answer_is_asked_again() {
        let set = |list: Option<&str>| {
            places(vec![
                (Part::Open, "grove.ron", Some(grove(9.0, 0.1).into())),
                (Part::Open, "grove.tsv", list.map(|l| l.into())),
            ])
        };
        let (p, faults, asked) = set(Some(LIST));
        assert!(
            faults.is_empty() && asked.lock().unwrap().len() == 1,
            "{faults:?}"
        );
        assert_eq!(
            (p.trees.len(), p.trees[0].name.as_str()),
            (1, "overrides/open/grove.ron: a grove")
        );
        let (a, b) = (p.list(0).unwrap().unwrap(), p.list(0).unwrap().unwrap());
        assert!(Arc::ptr_eq(&a, &b) && asked.lock().unwrap().len() == 2);
        assert_eq!((a.len(), a[0].kind, a[0].height), (3, 6, 5.2));
        let (p, _, asked) = set(None);
        for _ in 0..2 {
            let e = p.list(0).err().unwrap();
            assert!(
                e.contains("overrides/open/grove.tsv") && e.contains("no connection"),
                "{e}"
            );
        }
        assert_eq!(asked.lock().unwrap().len(), 3);
        let (mut p, _, asked) = set(None);
        p.patience = Duration::ZERO;
        assert!((0..2).all(|_| matches!(p.list(0), Ok(None))) && asked.lock().unwrap().len() == 2);
        // One with a fault is left out; the set's check names it with its line.
        let (p, _, _) = set(Some(&LIST.replace("cypress", "oak")));
        let said = p.check();
        assert!(
            said.len() == 1
                && said[0].contains("overrides/open/grove.tsv: ")
                && said[0].contains("line 3: \"oak\""),
            "{said:?}"
        );
        assert!(matches!(p.list(0), Ok(None)));
        assert!(set(Some(LIST)).0.check().is_empty());
    }

    #[test]
    fn what_the_rules_and_the_lists_cannot_have_is_said() {
        let one = |files, what: &str| {
            let (p, faults, _) = places(files);
            assert!(
                faults.len() == 1 && faults[0].contains(what),
                "{what}: {faults:?}"
            );
            p
        };
        let bad = RULES.replace("olive", "oak");
        let p = one(
            vec![(Part::Ours, "trees.ron", Some(bad.into()))],
            "overrides/ours/trees.ron: ",
        );
        assert!(p.rules.areas.is_empty());
        one(
            vec![(Part::Open, "trees.ron", Some(RULES.into()))],
            "overrides/open/trees.ron: the rules for trees are read in ours/ alone",
        );
        // A list that is not there, in its own part.
        let p = one(
            vec![
                (Part::Open, "grove.ron", Some(grove(9.0, 0.1).into())),
                (Part::Ours, "grove.tsv", Some(LIST.into())),
            ],
            "overrides/open/grove.ron: a grove: no list overrides/open/grove.tsv",
        );
        assert!(p.trees.is_empty());
        // Of two over each other the later file's is left out; two apart stand.
        let two = |lon: f64| {
            vec![
                (Part::Open, "a.ron", Some(grove(9.0, 0.1).into())),
                (Part::Open, "b.ron", Some(grove(lon, 0.1).into())),
                (Part::Open, "grove.tsv", Some(LIST.into())),
            ]
        };
        for lon in [9.0, 9.05, 9.1] {
            let p = one(two(lon), "overrides/open/b.ron: a grove: its outline lies over that of overrides/open/a.ron: a grove");
            assert_eq!(
                p.trees.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
                ["overrides/open/a.ron: a grove"]
            );
        }
        // (one wholly inside the other too)
        let inside = vec![
            (Part::Open, "a.ron", Some(grove(9.0, 0.5).into())),
            (
                Part::Open,
                "b.ron",
                Some(
                    grove(9.2, 0.1)
                        .replace("47.0,", "47.02,")
                        .replace("47.1,", "47.08,")
                        .into(),
                ),
            ),
            (Part::Open, "grove.tsv", Some(LIST.into())),
        ];
        one(inside, "lies over that of");
        let (p, faults, _) = places(two(9.2));
        assert!(faults.is_empty() && p.trees.len() == 2, "{faults:?}");
        // Rules that do not answer hold the bricks, as a place's file does.
        let (p, faults, _) = places(vec![(Part::Ours, "trees.ron", None)]);
        assert!(faults.is_empty() && p.unanswered == ["overrides/ours/trees.ron: no connection"]);
    }

    /// Rules and lists that change under the game wait for the next start, said once each.
    #[test]
    fn changed_rules_and_lists_are_read_at_the_next_start() {
        let root = crate::world_bricks::tests::scratch("rules-again");
        let put = |rel: &str, text: &str| {
            let at = root.join("overrides").join(rel);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        };
        put("ours/trees.ron", RULES);
        put("open/grove.ron", &grove(9.0, 0.1));
        put("open/grove.tsv", LIST);
        put("open/other.tsv", LIST);
        let first = of(&root);
        assert_eq!(
            (first.places.rules.areas.len(), first.places.trees.len()),
            (1, 1)
        );
        let looked = |rel: &str, text: &str| {
            put(rel, text);
            assert!(changed(&root));
            let late = late(&root);
            assert_eq!(look_again(&root), Ok(false));
            assert!(!changed(&root) && Arc::ptr_eq(&of(&root).places, &first.places));
            late
        };
        assert_eq!(
            looked("ours/trees.ron", &RULES.replace("40", "45")),
            ["overrides/ours/trees.ron"]
        );
        assert_eq!(
            looked("open/grove.tsv", &LIST.replace("5.2", "6.25")),
            ["overrides/open/grove.tsv"]
        );
        // (one that no place names, rules that say the same, and rules that do not read)
        assert!(looked("open/other.tsv", "").is_empty());
        assert!(looked("ours/trees.ron", &format!("{RULES}  ")).is_empty());
        assert!(looked("ours/trees.ron", "(").is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_model_is_read_once_and_one_that_does_not_answer_is_asked_again() {
        let set = |model| {
            places(vec![
                (Part::Open, "mill.ron", Some(PLACE.into())),
                (Part::Open, "models/mill.glb", model),
            ])
        };
        let model = "overrides/open/models/mill.glb";
        let times = |asked: &Mutex<Vec<String>>| {
            asked.lock().unwrap().iter().filter(|a| *a == model).count()
        };
        let (p, _, asked) = set(Some(mill()));
        let (a, b) = (
            p.model(Part::Open, "mill").unwrap().unwrap(),
            p.model(Part::Open, "mill").unwrap().unwrap(),
        );
        assert!(Arc::ptr_eq(&a, &b) && a.parts[0].name == "walls" && times(&asked) == 1);
        // (one with a fault is left out, and not read again)
        let (p, _, asked) = set(Some(b"no model".to_vec()));
        assert!(
            (0..2).all(|_| matches!(p.model(Part::Open, "mill"), Ok(None))) && times(&asked) == 1
        );
        // (one that does not answer is no model that is not there: whoever needs it asks again)
        let (p, _, asked) = set(None);
        assert!(
            (0..2).all(|_| p
                .model(Part::Open, "mill")
                .err()
                .unwrap()
                .contains("no connection"))
                && times(&asked) == 2
        );
        // (but not for ever: the ground there matters more than what stands on it)
        let (mut p, _, asked) = set(None);
        p.patience = Duration::ZERO;
        assert!(
            (0..2).all(|_| matches!(p.model(Part::Open, "mill"), Ok(None))) && times(&asked) == 1
        );
        // (nor is a text file that does not answer one with a fault)
        let (p, faults, _) = places(vec![
            (Part::Open, "mill.ron", None),
            (Part::Osm, "mill.json", Some(GONE.into())),
        ]);
        assert!(
            faults.is_empty()
                && p.unanswered == ["overrides/open/mill.ron: no connection"]
                && p.taken.len() == 1
        );
    }

    #[test]
    fn what_is_not_used_yet_is_named() {
        let always = PLACE.replace("heading_deg: 30.0", "heading_deg: 30.0, shown: Always");
        let grove = "(drawn_from: \"a test\", trees: [(label: \"a grove\", list: \"grove.tsv\", outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)])])";
        for text in [PLACE, &always, grove] {
            assert!(unused(&placed::of(text).unwrap()).is_empty(), "{text}");
        }
        // (of a look the colours are used, and a kind of ground)
        let look = hill("B9B4A8", 100.0);
        let yard = look.replace("fade_m", "ground: Rock, fade_m");
        for text in [look, yard] {
            assert!(unused(&placed::of(&text).unwrap()).is_empty(), "{text}");
        }
        let faces = "(drawn_from: \"a test\", faces: [(label: \"a cliff\", list: \"cliff.tsv\")])";
        assert_eq!(unused(&placed::of(faces).unwrap()), ["faces"]);
    }

    #[test]
    fn what_a_place_cannot_have_is_said() {
        // A model of another part, whose terms are others; none at all; a kind of tree's.
        for (part, path) in [
            (Part::Ours, "models/mill.glb"),
            (Part::Open, "models/other.glb"),
        ] {
            let (p, faults, asked) = places(vec![
                (Part::Open, "mill.ron", Some(PLACE.into())),
                (part, path, Some(mill())),
            ]);
            assert!(
                faults.len() == 1
                    && faults[0].contains(
                        "overrides/open/mill.ron: no model overrides/open/models/mill.glb"
                    ),
                "{faults:?}"
            );
            assert!(
                matches!(p.model(Part::Open, "mill"), Ok(None)) && asked.lock().unwrap().len() == 1
            );
        }
        let palm = PLACE.replace("\"mill\"", "\"palm\"");
        let (_, faults, _) = places(vec![
            (Part::Open, "mill.ron", Some(palm.into())),
            (Part::Open, "models/palm.glb", Some(mill())),
        ]);
        assert!(
            faults.len() == 1 && faults[0].contains("palm is a kind of tree"),
            "{faults:?}"
        );
        // A file with a fault is left out, the others stand.
        let (p, faults, _) = places(vec![
            (Part::Osm, "a.json", Some(b"{}".to_vec())),
            (Part::Osm, "mill.json", Some(GONE.into())),
            (Part::Ours, "a.ron", Some(b"()".to_vec())),
            (Part::Ours, "mill.ron", Some(PLACE.into())),
            (Part::Ours, "models/mill.glb", Some(mill())),
        ]);
        assert!(
            faults.len() == 2
                && faults[0].starts_with("overrides/osm/a.json: ")
                && faults[1].starts_with("overrides/ours/a.ron: "),
            "{faults:?}"
        );
        assert!(
            p.files.len() == 1
                && p.taken.len() == 1
                && p.model(Part::Ours, "mill").unwrap().is_some()
        );
        // The set's check reads the models too, and the parts the places name in them.
        let node = PLACE.replace("walls", "wheel");
        let (p, faults, _) = places(vec![
            (Part::Open, "mill.ron", Some(node.into())),
            (Part::Open, "models/mill.glb", Some(mill())),
        ]);
        assert_eq!((faults, p.check()), (Vec::new(), vec!["overrides/open/mill.ron: a mill: \"wheel\" is no part of overrides/open/models/mill.glb".to_string()]));
        let (p, _, _) = places(vec![
            (Part::Open, "mill.ron", Some(PLACE.into())),
            (Part::Open, "models/mill.glb", Some(b"no model".to_vec())),
        ]);
        let said = p.check();
        assert!(
            said.len() == 1 && said[0].contains("overrides/open/models/mill.glb: not a GLB"),
            "{said:?}"
        );
    }

    /// While the game runs a changed place is not taken in: what is joined later would not agree with what
    /// was joined before. It is said once. A tree's model beside it is taken in.
    #[test]
    fn a_changed_place_is_said_once_and_not_taken_in() {
        let root = crate::world_bricks::tests::scratch("places-again");
        let put = |rel: &str, b: &[u8]| {
            let at = root.join("overrides").join(rel);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, b).unwrap();
        };
        put("open/mill.ron", PLACE.as_bytes());
        put("open/models/mill.glb", &mill());
        put("osm/mill.json", GONE.as_bytes());
        put("open/mill.trees.tsv", b"1");
        let first = of(&root);
        assert_eq!(
            (
                first.places.files.len(),
                first.places.taken.len(),
                first.sum
            ),
            (1, 1, 0)
        );
        let looked = |what: &dyn Fn()| {
            what();
            assert!(changed(&root), "not seen");
            let late = late(&root);
            let said = look_again(&root);
            assert!(
                !changed(&root) && super::late(&root).is_empty(),
                "said twice"
            );
            assert!(Arc::ptr_eq(&of(&root).places, &first.places), "taken in");
            (late, said)
        };
        let moved = PLACE.replace("9.0", "9.01") + " ";
        assert_eq!(
            looked(&|| put("open/mill.ron", moved.as_bytes())),
            (vec!["overrides/open/mill.ron".to_string()], Ok(false))
        );
        assert_eq!(
            looked(&|| put("open/models/mill.glb", b"no model")),
            (
                vec!["overrides/open/models/mill.glb".to_string()],
                Ok(false)
            )
        );
        assert_eq!(
            looked(&|| std::fs::remove_file(root.join("overrides/osm/mill.json")).unwrap()),
            (vec!["overrides/osm/mill.json".to_string()], Ok(false))
        );
        // (a file nothing here reads is not named; a tree's model is read again as before)
        assert_eq!(
            looked(&|| put("open/mill.trees.tsv", b"12")),
            (vec![], Ok(false))
        );
        assert_eq!(
            looked(&|| put("ours/models/cypress.glb", &cypress(|_| {}))),
            (vec![], Ok(true))
        );
        assert_eq!(of(&root).trees.len(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A places' file with one area in this colour, a square `half` [m] to each side of the made-up brick's middle.
    fn hill(rgb: &str, half: f64) -> String {
        use crate::area_look::tests::{entry, square, text};
        let ring = square([0.0; 2], half);
        text(&[entry("a hill", &format!("\"rock\": {rgb:?}"), 40.0, &ring)])
    }

    /// A folder with these files under `overrides/`.
    fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = crate::world_bricks::tests::scratch(name);
        files.iter().for_each(|(rel, text)| save(&root, rel, text));
        root
    }

    fn save(root: &Path, rel: &str, text: &str) {
        let at = root.join("overrides").join(rel);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }

    #[test]
    fn a_sets_look_comes_with_its_places() {
        let good = hill("B9B4A8", 100.0);
        let root = folder(
            "look-set",
            &[("ours/hill.ron", &good), ("open/mill.ron", PLACE)],
        );
        let o = of(&root);
        assert!(!o.look.is_empty() && o.look.stamp() != 0 && o.places.files.len() == 2);
        assert_eq!(o.sum, 0, "the trees' alone");
        // A fault in it is named once, and what is right beside it is taken.
        save(&root, "ours/pale.ron", &good.replace("B9B4A8", "B9B4A"));
        let (read, faults) = read_set(&root);
        let of_it: Vec<_> = faults
            .iter()
            .filter(|f| f.contains("overrides/ours/pale.ron"))
            .collect();
        assert!(
            of_it.len() == 1 && of_it[0].contains("\"B9B4A\" is no colour"),
            "{faults:?}"
        );
        assert_eq!(read.look.stamp(), o.look.stamp());
        let none = folder("look-set-none", &[("open/mill.ron", PLACE)]);
        assert_eq!(
            (of(&none).look.is_empty(), of(&none).look.stamp()),
            (true, 0)
        );
        [root, none]
            .iter()
            .for_each(|d| std::fs::remove_dir_all(d).unwrap());
    }

    /// While the game runs a colour is taken in, its area moved or a new one too, and is not said to wait for the next
    /// start; what a place is made of waits, and so does a kind of ground.
    #[test]
    fn a_changed_colour_is_taken_in_and_a_changed_place_is_not() {
        let first = hill("B9B4A8", 100.0);
        let root = folder(
            "look-colour",
            &[("ours/hill.ron", &first), ("open/mill.ron", PLACE)],
        );
        of(&root);
        // (as the watch does it: what is late is asked before the folder is read again)
        let next = |what: &dyn Fn()| {
            let (stamp, before) = (of(&root).look.stamp(), generation());
            what();
            assert!(changed(&root), "not seen");
            let late = late(&root);
            let said = look_again(&root);
            assert!(!changed(&root), "seen twice");
            let moved = of(&root).look.stamp() != stamp;
            assert!(!moved || generation() > before);
            (late, said, moved)
        };
        let taken = (Vec::<String>::new(), Ok(true), true);
        let two = {
            use crate::area_look::tests::{entry, square, text};
            let of = |rgb: &str, half: f64| entry("a hill", rgb, 40.0, &square([0.0; 2], half));
            text(&[
                of("\"rock\": \"B9B4A8\"", 100.0),
                of("\"hill\": \"112233\"", 20.0),
            ])
        };
        for text in [
            hill("000000", 100.0),
            hill("000000", 120.0),
            two,
            first
                .replace("a test", "another test")
                .replace("B9B4A8", "B9B4A7"),
        ] {
            assert_eq!(
                next(&|| save(&root, "ours/hill.ron", &text)),
                taken,
                "{text}"
            );
        }
        // A file of colours alone that comes, and goes again; and one of beds alone, which are changed between.
        let beds = |slant: &str| {
            hill("FFFFFF", 50.0).replace(
                "colours: { \"rock\": \"FFFFFF\" }",
                &format!("rock: Layered(slant_deg: {slant})"),
            )
        };
        assert!(m7_scene::placed::of(&beds("9.0")).unwrap().look[0].rock.is_some());
        for texts in [vec![hill("FFFFFF", 50.0)], vec![beds("9.0"), beds("10.0")]] {
            for text in texts {
                assert_eq!(
                    next(&|| save(&root, "open/pale.ron", &text)),
                    taken,
                    "{text}"
                );
            }
            assert_eq!(
                next(&|| std::fs::remove_file(root.join("overrides/open/pale.ron")).unwrap()),
                taken
            );
        }
        // What waits: a place turned, a kind of ground, a place's file that goes.
        let waits = |name: &str| (vec![format!("overrides/{name}")], Ok(false), false);
        assert_eq!(
            next(&|| save(&root, "open/mill.ron", &PLACE.replace("30.0", "31.0"))),
            waits("open/mill.ron")
        );
        let yard = "(drawn_from: \"a test\", look: [(label: \"a yard\", ground: Rock, outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)])])";
        assert_eq!(
            next(&|| save(&root, "ours/yard.ron", yard)),
            waits("ours/yard.ron")
        );
        assert_eq!(
            next(&|| std::fs::remove_file(root.join("overrides/open/mill.ron")).unwrap()),
            waits("open/mill.ron")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_look_that_does_not_read_keeps_the_one_before() {
        let (one, other) = (hill("B9B4A8", 100.0), hill("112233", 50.0));
        let root = folder(
            "look-broken",
            &[("ours/hill.ron", &one), ("ours/other.ron", &other)],
        );
        let first = of(&root).look.stamp();
        save(&root, "ours/hill.ron", &one[..one.len() / 2]);
        assert_eq!(
            late(&root),
            Vec::<String>::new(),
            "it does not read: nobody knows what it will say"
        );
        let said = look_again(&root).unwrap_err();
        assert!(
            said.contains("overrides/ours/hill.ron") && !said.contains("other.ron"),
            "{said}"
        );
        assert_eq!(of(&root).look.stamp(), first);
        // The other file's colour changes meanwhile: taken in, the broken one's still there.
        let dark = hill("000000", 50.0);
        save(&root, "ours/other.ron", &dark);
        assert!(look_again(&root).is_err());
        let both = folder(
            "look-broken-both",
            &[("ours/hill.ron", &one), ("ours/other.ron", &dark)],
        );
        assert_eq!(of(&root).look.stamp(), of(&both).look.stamp());
        // Whole again, with another colour.
        save(&root, "ours/hill.ron", &hill("B9B4A7", 100.0));
        assert_eq!(look_again(&root), Ok(true));
        assert_ne!(of(&root).look.stamp(), of(&both).look.stamp());
        [root, both]
            .iter()
            .for_each(|d| std::fs::remove_dir_all(d).unwrap());
    }

    /// The colours of the kinds that have a model, by the kind.
    fn colours(o: &Overrides) -> Vec<(u8, [f32; 4])> {
        o.trees.iter().map(|t| (*t.0, t.1.near[0].colour)).collect()
    }

    #[test]
    fn a_changed_file_is_taken_in_and_a_broken_one_is_not() {
        let root = crate::world_bricks::tests::scratch("look-again");
        let models = root.join("overrides/ours/models");
        std::fs::create_dir_all(&models).unwrap();
        let good = cypress(|_| {});
        let file = models.join("cypress.glb");
        std::fs::write(&file, &good).unwrap();
        let first = of(&root);
        assert!(first.trees.len() == 1 && !changed(&root));
        assert_eq!(look_again(&root), Ok(false));
        assert!(Arc::ptr_eq(&of(&root), &first));
        // (the generation is every set's: other tests may count it up too)
        let next = |what: &dyn Fn()| {
            what();
            assert!(changed(&root), "not seen");
            let before = generation();
            let said = look_again(&root);
            assert!(!changed(&root), "seen twice");
            (said, generation() > before)
        };
        // Another model in its place.
        let dark = cypress(|s| s.materials[0].colour = [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(
            next(&|| std::fs::write(&file, &dark).unwrap()),
            (Ok(true), true)
        );
        assert_eq!(colours(&of(&root)), [(2, [0.0, 0.0, 0.0, 1.0])]);
        // Bytes that are no model, and a file half written: what was read stays.
        for bad in [&b"no model"[..], &good[..good.len() / 2]] {
            let (said, _) = next(&|| std::fs::write(&file, bad).unwrap());
            assert!(said
                .unwrap_err()
                .contains("overrides/ours/models/cypress.glb"));
            assert_eq!(colours(&of(&root)), [(2, [0.0, 0.0, 0.0, 1.0])]);
        }
        // Beside a broken file another is taken in all the same.
        let palm = cypress(|s| rename(s, "palm"));
        let (said, more) = next(&|| std::fs::write(models.join("palm.glb"), &palm).unwrap());
        assert!(said.is_err() && more);
        assert_eq!(of(&root).trees.keys().collect::<Vec<_>>(), [&2, &8]);
        // Whole again; and the folder gone, which leaves the trees to the code.
        assert_eq!(
            next(&|| std::fs::write(&file, &good).unwrap()),
            (Ok(true), true)
        );
        assert_eq!(colours(&of(&root))[0], colours(&first)[0]);
        assert_eq!(
            next(&|| std::fs::remove_dir_all(root.join("overrides")).unwrap()),
            (Ok(true), true)
        );
        assert!(of(&root).trees.is_empty() && of(&root).sum == 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_given_folder_stands_for_every_set() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(given(&args(&["--overrides", "mine"])), Some("mine".into()));
        let dir = crate::world_bricks::tests::scratch("given");
        let root = dir.join("v12");
        crate::world_folders::made_up(&root);
        let pack = dir.join("pack.zip");
        m7_scene::brick_zip::pack(&root, &pack).unwrap();
        assert_eq!(folder_for(None, &root), Some(root.join("overrides")));
        assert_eq!(folder_for(None, &pack), None);
        let mine = assets().join("overrides");
        for set in [&root, &pack] {
            assert_eq!(folder_for(Some(&mine), set), Some(mine.clone()));
            let trees = read_for(Some(&mine), set).0.trees.len();
            assert_eq!(trees, crate::tree_models::TREES.len());
            assert!(read_for(None, set).0.trees.is_empty());
        }
        assert!(usable(&mine).is_ok());
        for no in [dir.join("none"), pack] {
            assert!(
                usable(&no).unwrap_err().contains("--overrides"),
                "{}",
                no.display()
            );
        }
        // (the folder that holds it, or one of its parts, given in its place)
        assert!(usable(&assets())
            .unwrap_err()
            .contains("osm/, open/ and ours/"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

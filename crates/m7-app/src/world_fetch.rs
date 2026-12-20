//! The world scene's objects, fetched and kept in a cache on disk (design:
//! `docs/world-publishing.md`; the objects: docs/superpowers/specs/2026-12-19-world-scene-design.md,
//! 9 and 10.4). One entry point, `get`: an object's bytes by its name under `f1/`, checked.
//!
//! - The source is `M7_WORLD` (a folder holding `f1/`, or an `http(s)://` base), else a
//!   baked world in `assets/world` (here, or beside the program: a developer's), else the
//!   `base = URL` line of `packaging/world.txt`, compiled in.
//! - The directories are found by name (`directories`): a bucket does not list. From the
//!   places the game knows to be in the world (`seeds`), each one's level-5 cell, then the
//!   neighbours of every directory found, a neighbour that is not there answering 404.
//! - From a folder: read as it is (the bake checked it), nothing copied.
//! - Over HTTP (native: ureq, rustls): a cached object is used without asking the network
//!   (its name carries its checksum). Otherwise it is downloaded (10 s to connect, 30 s for
//!   the object, at most `DOWNLOADS` at once, three tries 1 and 2 s apart; a 4xx answer is
//!   not tried again), checked, written beside its place as `.part` and renamed into place:
//!   a file in the cache is always whole and checked.
//! - A directory (level 5, a fixed name) is asked for once a run, with the ETag it was last
//!   given (`If-None-Match`). Without an answer the cached copy is used and `out_of_date`
//!   says so.
//! - The cache is kept under `CACHE_LIMIT` by deleting the files used longest ago (their
//!   modification time is set when they are used), never one used in this run.
//! - The web build: the browser's `fetch` and its HTTP cache; `get` never blocks there (see
//!   `web`).

// (the web build has no world store yet: what only the store uses is not used there)
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use m7_scene::s2cell::Cell;
use std::path::PathBuf;

/// The format generation this build reads (`<base>/f1/...`).
pub const GENERATION: &str = "f1";

/// `packaging/world.txt`: the bucket's base, when there is one.
const LIST: &str = include_str!("../../../packaging/world.txt");

/// The cache's size limit [bytes]: 4 GB, the owner's choice. The Busa whole is 610 MB of
/// objects, both geometries (meshfile version 2).
pub const CACHE_LIMIT: u64 = 4_000_000_000;

/// Downloads at once (the design's four download threads).
pub const DOWNLOADS: usize = 4;

/// The largest object accepted [bytes]. The largest of the Busa is 2.7 MB (a chunk at full
/// geometry); this only stops a wrong answer from filling memory.
const MAX_OBJECT: u64 = 64 << 20;

/// An object's bytes by its name under `f1/` (`13/<token>.<sum>.m7t`, ...), checked; from
/// the source of this run.
#[cfg(not(target_arch = "wasm32"))]
pub fn get(rel: &str) -> Result<Vec<u8>, String> {
    fetcher()?.get(rel)
}

/// Whether a directory was taken from the cache because the network did not answer (the
/// world may be out of date).
#[cfg(not(target_arch = "wasm32"))]
pub fn out_of_date() -> bool {
    fetcher().is_ok_and(|f| f.out_of_date())
}

/// The source of this run: `M7_WORLD`, else a baked world in `assets/world`, else the
/// bucket `packaging/world.txt` names.
#[cfg(not(target_arch = "wasm32"))]
pub fn source() -> Option<Source> {
    let env = std::env::var("M7_WORLD").ok();
    choose_source(env.as_deref(), local_world(), LIST)
}

/// A baked world beside the game: `assets/world` here, or next to (or above) the program,
/// the first holding `f1/5`.
#[cfg(not(target_arch = "wasm32"))]
fn local_world() -> Option<PathBuf> {
    let mut c = vec![PathBuf::from("assets/world")];
    if let Ok(exe) = std::env::current_exe() {
        c.extend(
            exe.ancestors()
                .skip(1)
                .take(5)
                .map(|d| d.join("assets/world")),
        );
    }
    c.into_iter()
        .find(|p| p.join(GENERATION).join("5").is_dir())
}

/// The folder holding the `f1/` this run reads: the source's when it is a folder, the cache
/// when it is a download.
#[cfg(not(target_arch = "wasm32"))]
pub fn home() -> Option<PathBuf> {
    fetcher().ok().map(|f| f.home())
}

/// Whether `folder` is this run's cache of a download: what is read from it is to be
/// fetched (`get`), not only read.
#[cfg(not(target_arch = "wasm32"))]
pub fn is_fetched(folder: &std::path::Path) -> bool {
    fetcher().is_ok_and(|f| matches!(f.source(), Source::Http(_)) && f.home() == folder)
}

/// Whether an object is at hand without the network (in the folder, or in the cache).
#[cfg(not(target_arch = "wasm32"))]
pub fn has(rel: &str) -> bool {
    fetcher().is_ok_and(|f| f.has(rel))
}

/// The last `n` bytes of an object (`Fetcher::tail`).
#[cfg(not(target_arch = "wasm32"))]
pub fn tail(rel: &str, n: usize) -> Result<Vec<u8>, String> {
    fetcher()?.tail(rel, n)
}

/// The directories that exist, with their objects' bytes (`Fetcher::directories`), from the
/// places the game knows to be in the world.
#[cfg(not(target_arch = "wasm32"))]
pub fn directories() -> Result<Vec<(Cell, Vec<u8>)>, String> {
    fetcher()?.directories(&seeds())
}

/// Whether the world can be opened without waiting for the network: a folder, or a
/// download whose first directory is in the cache.
#[cfg(not(target_arch = "wasm32"))]
pub fn ready() -> bool {
    fetcher().is_ok_and(|f| match f.source() {
        Source::Folder(root) => root.join(GENERATION).join("5").is_dir(),
        Source::Http(_) => seeds()
            .iter()
            .any(|s| f.has(&directory_name(Cell::of_latlon(s[0], s[1], 5)))),
    })
}

/// Places known to be in the world (latitude, longitude): the world areas' own points
/// (`m7_scene::bake::spec::WORLD`).
pub fn seeds() -> Vec<[f64; 2]> {
    m7_scene::bake::spec::WORLD
        .iter()
        .map(|a| a.latlon)
        .collect()
}

/// A directory's name under `f1/`.
pub fn directory_name(c: Cell) -> String {
    format!("{}/{}.m7t", c.level, c.token())
}

#[cfg(not(target_arch = "wasm32"))]
fn fetcher() -> Result<&'static Fetcher, String> {
    static F: std::sync::OnceLock<Result<Fetcher, String>> = std::sync::OnceLock::new();
    F.get_or_init(|| {
        let source = source().ok_or("no world: set M7_WORLD to a folder holding f1/ or to an http(s) base, or put a baked world in assets/world (packaging/world.txt names no bucket)")?;
        Ok(Fetcher::new(source, crate::paths::dirs().data.join("scenes").join("world"), CACHE_LIMIT))
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// The web build has no world store yet: what the store asks beyond `get` is not there.
#[cfg(target_arch = "wasm32")]
mod no_store {
    use super::*;
    const NOT: &str = "the world scene is not in the web build yet";
    pub fn home() -> Option<PathBuf> {
        None
    }
    pub fn is_fetched(_: &std::path::Path) -> bool {
        false
    }
    pub fn has(_: &str) -> bool {
        false
    }
    pub fn tail(_: &str, _: usize) -> Result<Vec<u8>, String> {
        Err(NOT.into())
    }
    pub fn directories() -> Result<Vec<(Cell, Vec<u8>)>, String> {
        Err(NOT.into())
    }
    pub fn ready() -> bool {
        false
    }
    pub fn source() -> Option<Source> {
        None
    }
    pub fn out_of_date() -> bool {
        false
    }
}
#[cfg(target_arch = "wasm32")]
#[allow(unused_imports)]
pub use no_store::*;

#[cfg(target_arch = "wasm32")]
#[allow(unused_imports)] // (as `get` above: called by the world store once the branches meet)
pub use web::{get, is_pending};

/// An object's name under `f1/`, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub level: u8,
    pub token: String,
    /// The checksum in the name (none for a directory, level 5).
    pub sum: Option<u64>,
    pub kind: ObjKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ObjKind {
    /// `5/<token>.m7t`
    Directory,
    /// `9/<token>.<sum>.far.m7m`
    Far,
    /// `11/<token>.<sum>.mid.m7m`
    Mid,
    /// `13/<token>.<sum>.m7t`
    Tile,
    /// `15/<token>.<sum>.low.m7m`
    ChunkLow,
    /// `15/<token>.<sum>.full.m7m`
    ChunkFull,
    /// `9|11|13/<token>.<sum>.top.m7p`: a cell's picture from above (`m7_scene::topview`).
    Top,
    /// `5/<token>.top.m7l`: the pictures of a directory's cells (a fixed name, as the
    /// directory's).
    TopList,
}

impl Name {
    /// `<level>/<token>[.<sum>][.<kind>].<ext>`, nothing else: no other folder, no `..`.
    pub fn parse(rel: &str) -> Result<Name, String> {
        let bad = || format!("{rel:?} is not a world object's name");
        let (level, file) = rel.split_once('/').ok_or_else(bad)?;
        let level: u8 = match level {
            "5" | "9" | "11" | "13" | "15" => level.parse().unwrap(),
            _ => return Err(bad()),
        };
        let parts: Vec<&str> = file.split('.').collect();
        let kind = match (level, parts.as_slice()) {
            (5, [_, "m7t"]) => ObjKind::Directory,
            (5, [_, "top", "m7l"]) => ObjKind::TopList,
            (9 | 11 | 13, [_, _, "top", "m7p"]) => ObjKind::Top,
            (9, [_, _, "far", "m7m"]) => ObjKind::Far,
            (11, [_, _, "mid", "m7m"]) => ObjKind::Mid,
            (13, [_, _, "m7t"]) => ObjKind::Tile,
            (15, [_, _, "low", "m7m"]) => ObjKind::ChunkLow,
            (15, [_, _, "full", "m7m"]) => ObjKind::ChunkFull,
            _ => return Err(bad()),
        };
        let hex = |s: &str| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        let token = parts[0];
        if !hex(token) || token.len() > 16 {
            return Err(bad());
        }
        let sum = match kind {
            ObjKind::Directory | ObjKind::TopList => None,
            _ if parts[1].len() == 16 && hex(parts[1]) => {
                Some(u64::from_str_radix(parts[1], 16).unwrap())
            }
            _ => return Err(bad()),
        };
        Ok(Name {
            level,
            token: token.to_string(),
            sum,
            kind,
        })
    }
}

/// A body followed by the FNV-1a 64 of the rest, as scene files and picture objects end:
/// that checksum, if the body matches it.
fn sealed_sum(b: &[u8]) -> Option<u64> {
    let (body, tail) = b.split_at_checked(b.len().checked_sub(8)?)?;
    let sum = u64::from_le_bytes(tail.try_into().ok()?);
    (m7_scene::format::fnv1a(body) == sum).then_some(sum)
}

/// Whether `bytes` are the object `name` says: whole, and with the checksum in its name.
/// A picture object (`.m7m`) ends with its checksum; a scene object (`.m7t`) is checked
/// inside, on the scene file it holds; a picture from above and a list of them end with
/// theirs. A directory's name and a list's carry no checksum: they are only checked to be
/// whole.
pub fn verify(name: &Name, bytes: &[u8]) -> Result<(), String> {
    let sealed_as = |magic: &[u8]| {
        bytes
            .starts_with(magic)
            .then(|| sealed_sum(bytes))
            .flatten()
    };
    let got = match name.kind {
        ObjKind::Directory | ObjKind::Tile => m7_scene::world::object_scene_file(bytes)
            .ok()
            .and_then(|f| sealed_sum(&f)),
        ObjKind::Top => sealed_as(m7_scene::topview::MAGIC),
        ObjKind::TopList => sealed_as(m7_scene::topview::LIST_MAGIC),
        _ => sealed_as(m7_scene::meshfile::MAGIC),
    };
    match (got, name.sum) {
        (None, _) => Err("damaged or truncated".into()),
        (Some(g), Some(want)) if g != want => {
            Err(format!("checksum {g:016x}, its name says {want:016x}"))
        }
        _ => Ok(()),
    }
}

/// Where the objects come from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A folder holding `f1/`.
    Folder(PathBuf),
    /// An `http(s)://` base holding `f1/`.
    Http(String),
}

/// The source: `M7_WORLD` when set (a folder or an `http(s)://` base), else `local` (a
/// baked world beside the game), else the `base = URL` line of `packaging/world.txt`.
pub fn choose_source(env: Option<&str>, local: Option<PathBuf>, list: &str) -> Option<Source> {
    let http = |s: &str| Source::Http(s.trim_end_matches('/').to_string());
    match env.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) if s.starts_with("http://") || s.starts_with("https://") => Some(http(s)),
        Some(s) => Some(Source::Folder(PathBuf::from(s))),
        None if local.is_some() => local.map(Source::Folder),
        None => list
            .lines()
            .find_map(|l| {
                l.trim()
                    .strip_prefix("base")?
                    .trim_start()
                    .strip_prefix('=')
                    .map(str::trim)
            })
            .filter(|s| !s.is_empty())
            .map(http),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::Fetcher;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use std::collections::HashSet;
    use std::path::Path;
    use std::sync::{Condvar, Mutex};
    use std::time::{Duration, SystemTime};

    /// Downloads and the cache. One per run (`get`); the tests make their own.
    pub struct Fetcher {
        source: Source,
        /// Holds `f1/` (`<user data>/scenes/world`).
        cache: PathBuf,
        /// Bytes the cache is kept under.
        limit: u64,
        /// The pauses between tries of one object (three tries).
        pub(super) waits: Vec<Duration>,
        agent: ureq::Agent,
        state: Mutex<State>,
        /// Downloads under way (at most `DOWNLOADS`).
        busy: (Mutex<usize>, Condvar),
    }

    #[derive(Default)]
    struct State {
        /// Objects asked for in this run: never deleted to make room.
        used: HashSet<String>,
        /// Directories already asked of the network in this run.
        dirs: HashSet<String>,
        /// The cache's size, once counted [bytes].
        total: Option<u64>,
        /// The size at which the cache is trimmed next: the limit, or more when the last trim
        /// could not get under it (everything left was used in this run).
        trim_at: Option<u64>,
        out_of_date: bool,
    }

    enum Got {
        Body(Vec<u8>, Option<String>),
        NotModified,
    }

    enum Fail {
        /// Worth another try (no connection, a cut transfer, a server error, damaged bytes).
        Again(String),
        /// Not (the server says the object is not there, or not to be had).
        Final(String),
    }

    impl Fetcher {
        pub fn new(source: Source, cache: PathBuf, limit: u64) -> Fetcher {
            let tls = ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(ureq::tls::RootCerts::WebPki)
                .build();
            let agent = ureq::Agent::config_builder()
                .tls_config(tls)
                .timeout_connect(Some(Duration::from_secs(10)))
                .timeout_global(Some(Duration::from_secs(30)))
                .http_status_as_error(false)
                .user_agent(format!("7m/{}", env!("CARGO_PKG_VERSION")))
                .build()
                .new_agent();
            Fetcher {
                source,
                cache,
                limit,
                waits: vec![Duration::from_secs(1), Duration::from_secs(2)],
                agent,
                state: Mutex::default(),
                busy: (Mutex::new(0), Condvar::new()),
            }
        }

        /// An object's bytes by its name under `f1/`, checked.
        pub fn get(&self, rel: &str) -> Result<Vec<u8>, String> {
            let name = Name::parse(rel)?;
            let base = match &self.source {
                // (the bake's folder, checked when it was written: not inflated again here)
                Source::Folder(root) => {
                    return std::fs::read(root.join(GENERATION).join(rel))
                        .map_err(|e| format!("{rel}: {e}"))
                }
                Source::Http(base) => base,
            };
            let file = self.cache.join(GENERATION).join(rel);
            // (a fixed name: asked once a run, with the ETag it was last given)
            if name.sum.is_none() {
                return self.directory(base, rel, &name, &file);
            }
            if let Ok(b) = std::fs::read(&file) {
                self.used(rel, &file);
                return Ok(b);
            }
            match self.download(base, rel, &name, None)? {
                Got::Body(b, _) => {
                    self.store(rel, &file, &b)?;
                    Ok(b)
                }
                Got::NotModified => Err(format!("{rel}: 304 to a plain request")),
            }
        }

        pub fn source(&self) -> &Source {
            &self.source
        }

        /// The folder holding the `f1/` this reads: the source's, or the cache.
        pub fn home(&self) -> PathBuf {
            match &self.source {
                Source::Folder(root) => root.clone(),
                Source::Http(_) => self.cache.clone(),
            }
        }

        /// Whether an object is at hand without the network.
        pub fn has(&self, rel: &str) -> bool {
            self.home().join(GENERATION).join(rel).is_file()
        }

        /// The last `n` bytes of an object: of its file when it is at hand, else asked of
        /// the server alone (a range request; the object is neither checked nor cached: for
        /// what an object says at its end, the children a far or mid object lists).
        pub fn tail(&self, rel: &str, n: usize) -> Result<Vec<u8>, String> {
            use std::io::{Read, Seek, SeekFrom};
            Name::parse(rel)?;
            let file = self.home().join(GENERATION).join(rel);
            match std::fs::File::open(&file) {
                Ok(mut f) => {
                    let len = f.metadata().map_err(|e| format!("{rel}: {e}"))?.len();
                    let n = (n as u64).min(len);
                    let mut b = vec![0u8; n as usize];
                    f.seek(SeekFrom::End(-(n as i64)))
                        .and_then(|_| f.read_exact(&mut b))
                        .map_err(|e| format!("{rel}: {e}"))?;
                    Ok(b)
                }
                Err(e) => match &self.source {
                    Source::Folder(_) => Err(format!("{rel}: {e}")),
                    Source::Http(base) => {
                        let url = format!("{base}/{GENERATION}/{rel}");
                        let mut last = String::new();
                        for k in 0..=self.waits.len() {
                            if k > 0 {
                                std::thread::sleep(self.waits[k - 1]);
                            }
                            let got = {
                                let _slot = self.slot();
                                self.ask_tail(&url, n)
                            };
                            match got {
                                Ok(b) => return Ok(b),
                                Err(Fail::Final(e)) => return Err(format!("{rel}: {e}")),
                                Err(Fail::Again(e)) => last = e,
                            }
                        }
                        Err(format!("{rel}: {last} ({} tries)", self.waits.len() + 1))
                    }
                },
            }
        }

        fn ask_tail(&self, url: &str, n: usize) -> Result<Vec<u8>, Fail> {
            let mut resp = self
                .agent
                .get(url)
                .header("Range", format!("bytes=-{n}"))
                .call()
                .map_err(|e| Fail::Again(e.to_string()))?;
            match resp.status().as_u16() {
                // (206: the range; 200: a server that sends the whole object anyway)
                200 | 206 => {
                    let b = resp
                        .body_mut()
                        .with_config()
                        .limit(MAX_OBJECT)
                        .read_to_vec()
                        .map_err(|e| Fail::Again(e.to_string()))?;
                    Ok(b[b.len().saturating_sub(n)..].to_vec())
                }
                s @ (408 | 429 | 500..) => Err(Fail::Again(format!("HTTP {s}"))),
                s => Err(Fail::Final(format!("HTTP {s}"))),
            }
        }

        /// The directories that exist, with their objects' bytes, sorted by cell.
        ///
        /// From a folder: those in it. From a download, which cannot be listed: found by
        /// name from `seeds` (latitude, longitude of places known to be in the world): each
        /// seed's level-5 cell, then the neighbours of every directory found, until none is
        /// new; a neighbour that is not there answers 404, and any other failure of a
        /// neighbour is logged and taken as none. Without the network (a seed's directory
        /// came from the cache): the directories in the cache, as found before.
        pub fn directories(&self, seeds: &[[f64; 2]]) -> Result<Vec<(Cell, Vec<u8>)>, String> {
            use std::collections::{BTreeMap, BTreeSet};
            let dir = self.home().join(GENERATION).join("5");
            let in_folder = |found: &mut BTreeMap<Cell, Vec<u8>>| {
                for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    let cell = name
                        .strip_suffix(".m7t")
                        .and_then(Cell::from_token)
                        .filter(|c| c.level == 5);
                    if let (Some(c), Ok(b)) = (cell, std::fs::read(e.path())) {
                        found.entry(c).or_insert(b);
                    }
                }
            };
            let mut found: BTreeMap<Cell, Vec<u8>> = BTreeMap::new();
            if matches!(self.source, Source::Folder(_)) {
                in_folder(&mut found);
                return match found.is_empty() {
                    true => Err(format!("{}: no directory", dir.display())),
                    false => Ok(found.into_iter().collect()),
                };
            }
            let mut asked: BTreeSet<Cell> = BTreeSet::new();
            let mut wave: Vec<Cell> = Vec::new();
            let mut first_error = None;
            for s in seeds {
                let c = Cell::of_latlon(s[0], s[1], 5);
                if !asked.insert(c) {
                    continue;
                }
                match self.get(&directory_name(c)) {
                    Ok(b) => {
                        found.insert(c, b);
                        wave.push(c);
                    }
                    Err(e) => first_error = first_error.or(Some(e)),
                }
            }
            if found.is_empty() {
                return Err(first_error.unwrap_or_else(|| "no place of the world is known".into()));
            }
            if self.out_of_date() {
                in_folder(&mut found);
                return Ok(found.into_iter().collect());
            }
            while !wave.is_empty() {
                let next: Vec<Cell> = wave
                    .iter()
                    .flat_map(|c| c.neighbours().into_iter().flatten())
                    .filter(|c| asked.insert(*c))
                    .collect();
                let got: Vec<(Cell, Result<Vec<u8>, String>)> = std::thread::scope(|sc| {
                    let asks: Vec<_> = next
                        .iter()
                        .map(|&c| sc.spawn(move || (c, self.get(&directory_name(c)))))
                        .collect();
                    asks.into_iter().map(|h| h.join().unwrap()).collect()
                });
                wave.clear();
                for (c, r) in got {
                    match r {
                        Ok(b) => {
                            found.insert(c, b);
                            wave.push(c);
                        }
                        Err(e) if e.contains("HTTP 404") => {}
                        Err(e) => bevy::log::warn!("world: {e}; taken as no directory there"),
                    }
                }
            }
            Ok(found.into_iter().collect())
        }

        /// Whether a directory came from the cache because the network did not answer.
        pub fn out_of_date(&self) -> bool {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .out_of_date
        }

        fn directory(
            &self,
            base: &str,
            rel: &str,
            name: &Name,
            file: &Path,
        ) -> Result<Vec<u8>, String> {
            let cached = std::fs::read(file).ok();
            let asked = self
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .dirs
                .contains(rel);
            if let (true, Some(b)) = (asked, &cached) {
                self.used(rel, file);
                return Ok(b.clone());
            }
            let tag_file = tag_path(file);
            let tag = cached
                .as_ref()
                .and_then(|_| std::fs::read_to_string(&tag_file).ok());
            let got = self.download(base, rel, name, tag.as_deref());
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .dirs
                .insert(rel.to_string());
            match (got, cached) {
                (Ok(Got::Body(b, tag)), _) => {
                    self.store(rel, file, &b)?;
                    match tag {
                        Some(t) => std::fs::write(&tag_file, t)
                            .map_err(|e| format!("{}: {e}", tag_file.display()))?,
                        None => {
                            let _ = std::fs::remove_file(&tag_file);
                        }
                    }
                    Ok(b)
                }
                (Ok(Got::NotModified), Some(b)) => {
                    self.used(rel, file);
                    Ok(b)
                }
                (Ok(Got::NotModified), None) => Err(format!("{rel}: 304 without a cached copy")),
                (Err(e), Some(b)) => {
                    bevy::log::warn!(
                        "world: {e}; using the cached {rel}: the world may be out of date"
                    );
                    self.state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .out_of_date = true;
                    self.used(rel, file);
                    Ok(b)
                }
                (Err(e), None) => Err(e),
            }
        }

        /// Download and check, with the tries; one of `DOWNLOADS` slots held per try.
        fn download(
            &self,
            base: &str,
            rel: &str,
            name: &Name,
            tag: Option<&str>,
        ) -> Result<Got, String> {
            let url = format!("{base}/{GENERATION}/{rel}");
            let mut last = String::new();
            for k in 0..=self.waits.len() {
                if k > 0 {
                    std::thread::sleep(self.waits[k - 1]);
                }
                let got = {
                    let _slot = self.slot();
                    self.ask(&url, tag)
                };
                match got {
                    Ok(Got::Body(b, t)) => match verify(name, &b) {
                        Ok(()) => return Ok(Got::Body(b, t)),
                        Err(e) => last = e,
                    },
                    Ok(Got::NotModified) => return Ok(Got::NotModified),
                    Err(Fail::Final(e)) => return Err(format!("{rel}: {e}")),
                    Err(Fail::Again(e)) => last = e,
                }
            }
            Err(format!("{rel}: {last} ({} tries)", self.waits.len() + 1))
        }

        fn ask(&self, url: &str, tag: Option<&str>) -> Result<Got, Fail> {
            let mut req = self.agent.get(url);
            if let Some(t) = tag {
                req = req.header("If-None-Match", t);
            }
            let mut resp = req.call().map_err(|e| Fail::Again(e.to_string()))?;
            match resp.status().as_u16() {
                200 => {
                    let tag = resp
                        .headers()
                        .get("etag")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string);
                    let b = resp
                        .body_mut()
                        .with_config()
                        .limit(MAX_OBJECT)
                        .read_to_vec()
                        .map_err(|e| Fail::Again(e.to_string()))?;
                    Ok(Got::Body(b, tag))
                }
                304 => Ok(Got::NotModified),
                s @ (408 | 429 | 500..) => Err(Fail::Again(format!("HTTP {s}"))),
                s => Err(Fail::Final(format!("HTTP {s}"))),
            }
        }

        fn slot(&self) -> Slot<'_> {
            let (n, cv) = &self.busy;
            let mut n = n.lock().unwrap_or_else(|e| e.into_inner());
            while *n >= DOWNLOADS {
                n = cv.wait(n).unwrap_or_else(|e| e.into_inner());
            }
            *n += 1;
            Slot(&self.busy)
        }

        /// Into the cache: written as `.part` beside its place, then renamed (two writers of
        /// one object each have their own `.part`; the second rename puts the same bytes).
        fn store(&self, rel: &str, file: &Path, b: &[u8]) -> Result<(), String> {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0);
            let err = |e: std::io::Error| format!("{}: {e}", file.display());
            // Used before it is in place: a trim in another thread must not take it.
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .used
                .insert(rel.to_string());
            std::fs::create_dir_all(file.parent().unwrap()).map_err(err)?;
            let part = PathBuf::from(format!(
                "{}.{}-{}.part",
                file.display(),
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let put = std::fs::write(&part, b).and_then(|_| std::fs::rename(&part, file));
            if let Err(e) = put {
                let _ = std::fs::remove_file(&part);
                return Err(err(e));
            }
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let total = match s.total {
                Some(t) => t + b.len() as u64,
                None => self.count(),
            };
            s.total = Some(total);
            // Trimmed to 95 % of the limit, so that not every object stored scans the cache.
            let slack = self.limit / 20;
            if total > s.trim_at.unwrap_or(self.limit) {
                let after = self.trim(&s.used, self.limit - slack);
                s.total = Some(after);
                s.trim_at = Some(if after > self.limit {
                    after + slack
                } else {
                    self.limit
                });
            }
            Ok(())
        }

        /// Used in this run: spared, and marked as used now.
        fn used(&self, rel: &str, file: &Path) {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .used
                .insert(rel.to_string());
            if let Ok(f) = std::fs::File::options().append(true).open(file) {
                let _ = f.set_modified(SystemTime::now());
            }
        }

        /// The cache's objects: (name under `f1/`, path, size, last used). `.part` files
        /// an hour old are left over from a run that stopped and are deleted.
        fn files(&self) -> Vec<(String, PathBuf, u64, SystemTime)> {
            let root = self.cache.join(GENERATION);
            let mut out = Vec::new();
            for level in std::fs::read_dir(&root).into_iter().flatten().flatten() {
                for e in std::fs::read_dir(level.path())
                    .into_iter()
                    .flatten()
                    .flatten()
                {
                    let (p, Ok(m)) = (e.path(), e.metadata()) else {
                        continue;
                    };
                    let t = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    let n = p.to_string_lossy();
                    if n.ends_with(".part") {
                        if t.elapsed().is_ok_and(|a| a > Duration::from_secs(3600)) {
                            let _ = std::fs::remove_file(&p);
                        }
                        continue;
                    }
                    if n.ends_with(".etag") {
                        continue;
                    }
                    let rel = format!(
                        "{}/{}",
                        level.file_name().to_string_lossy(),
                        e.file_name().to_string_lossy()
                    );
                    out.push((rel, p, m.len(), t));
                }
            }
            out
        }

        fn count(&self) -> u64 {
            self.files().iter().map(|f| f.2).sum()
        }

        /// Delete the files used longest ago, not used in this run, until the cache holds at
        /// most `to` bytes; its size after.
        fn trim(&self, used: &HashSet<String>, to: u64) -> u64 {
            let mut files = self.files();
            let mut total: u64 = files.iter().map(|f| f.2).sum();
            files.sort_by_key(|f| f.3);
            for (rel, p, len, _) in files {
                if total <= to {
                    break;
                }
                if used.contains(&rel) {
                    continue;
                }
                if std::fs::remove_file(&p).is_ok() {
                    let _ = std::fs::remove_file(tag_path(&p));
                    total -= len;
                }
            }
            total
        }
    }

    /// A directory's last ETag, beside it.
    fn tag_path(file: &Path) -> PathBuf {
        PathBuf::from(format!("{}.etag", file.display()))
    }

    struct Slot<'a>(&'a (Mutex<usize>, Condvar));

    impl Drop for Slot<'_> {
        fn drop(&mut self) {
            *self.0 .0.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
            self.0 .1.notify_one();
        }
    }
}

/// The web build: `get` never blocks. It hands over an object that has arrived; otherwise it
/// asks the browser for it (`fetch`, the browser's HTTP cache honouring the bucket's
/// Cache-Control) and answers an error `is_pending` says is only a wait: ask again on a
/// later frame. *Compiled, not run: the world store does not run in the browser yet.*
#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    const PENDING: &str = "on its way";

    enum Slot {
        Pending,
        Ready(Vec<u8>),
        Failed(String),
    }

    thread_local! {
        static OBJECTS: RefCell<HashMap<String, Slot>> = RefCell::new(HashMap::new());
    }

    /// Whether `get`'s error only means the object has not arrived yet.
    pub fn is_pending(e: &str) -> bool {
        e.ends_with(PENDING)
    }

    pub fn get(rel: &str) -> Result<Vec<u8>, String> {
        let name = Name::parse(rel)?;
        let Some(Source::Http(base)) = choose_source(None, None, LIST) else {
            return Err("no world source: packaging/world.txt names no bucket".into());
        };
        OBJECTS.with(|o| {
            let mut o = o.borrow_mut();
            match o.remove(rel) {
                Some(Slot::Ready(b)) => return Ok(b),
                Some(Slot::Failed(e)) => return Err(e),
                Some(Slot::Pending) => {}
                None => {
                    let (rel, url) = (rel.to_string(), format!("{base}/{GENERATION}/{rel}"));
                    wasm_bindgen_futures::spawn_local(async move {
                        let got = fetch(&url).await.and_then(|b| verify(&name, &b).map(|_| b));
                        let slot = match got {
                            Ok(b) => Slot::Ready(b),
                            Err(e) => Slot::Failed(format!("{rel}: {e}")),
                        };
                        OBJECTS.with(|o| o.borrow_mut().insert(rel, slot));
                    });
                }
            }
            o.insert(rel.to_string(), Slot::Pending);
            Err(format!("{rel}: {PENDING}"))
        })
    }

    async fn fetch(url: &str) -> Result<Vec<u8>, String> {
        let err = |v: wasm_bindgen::JsValue| v.as_string().unwrap_or_else(|| format!("{v:?}"));
        let window = web_sys::window().ok_or("no window")?;
        let resp: web_sys::Response = JsFuture::from(window.fetch_with_str(url))
            .await
            .map_err(err)?
            .dyn_into()
            .map_err(err)?;
        if !resp.ok() {
            return Err(format!("HTTP {}", resp.status()));
        }
        let buf = JsFuture::from(resp.array_buffer().map_err(err)?)
            .await
            .map_err(err)?;
        Ok(js_sys::Uint8Array::new(&buf).to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_scene::format::fnv1a;
    use std::collections::{HashMap, VecDeque};
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    /// What the test server answers for a path, in turn (the last one repeats).
    #[derive(Clone)]
    enum Reply {
        /// 200 with these bytes and this ETag (304 when the request's If-None-Match is it).
        Body(Vec<u8>, Option<String>),
        /// 200 announcing the whole length, then half the bytes and the connection closed.
        Cut(Vec<u8>),
        Status(u16),
    }

    #[derive(Default)]
    struct Log {
        hits: HashMap<String, usize>,
        if_none_match: Vec<(String, Option<String>)>,
        open: usize,
        most_open: usize,
    }

    /// A plain HTTP/1.1 server on 127.0.0.1 for the tests.
    struct Server {
        base: String,
        routes: Arc<Mutex<HashMap<String, VecDeque<Reply>>>>,
        log: Arc<Mutex<Log>>,
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Server {
        fn start() -> Server {
            Server::serving(None)
        }
        /// Also serving the files of `root` (a folder holding `f1/`) where no route is set.
        fn serving(root: Option<PathBuf>) -> Server {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let routes: Arc<Mutex<HashMap<String, VecDeque<Reply>>>> = Arc::default();
            let log: Arc<Mutex<Log>> = Arc::default();
            let stop = Arc::new(AtomicBool::new(false));
            let (r, l, s) = (routes.clone(), log.clone(), stop.clone());
            let thread = std::thread::spawn(move || {
                for conn in listener.incoming() {
                    if s.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(conn) = conn else { continue };
                    let (r, l, root) = (r.clone(), l.clone(), root.clone());
                    std::thread::spawn(move || serve(conn, &r, &l, root.as_deref()));
                }
            });
            Server {
                base,
                routes,
                log,
                stop,
                thread: Some(thread),
            }
        }
        fn put(&self, rel: &str, replies: &[Reply]) {
            self.routes
                .lock()
                .unwrap()
                .insert(format!("/f1/{rel}"), replies.iter().cloned().collect());
        }
        fn hits(&self, rel: &str) -> usize {
            self.log
                .lock()
                .unwrap()
                .hits
                .get(&format!("/f1/{rel}"))
                .copied()
                .unwrap_or(0)
        }
        /// Off: nothing listens on its port any more.
        fn stop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            let _ = std::net::TcpStream::connect(self.base.trim_start_matches("http://"));
            self.thread.take().unwrap().join().unwrap();
        }
    }

    fn serve(
        mut conn: std::net::TcpStream,
        routes: &Mutex<HashMap<String, VecDeque<Reply>>>,
        log: &Mutex<Log>,
        root: Option<&std::path::Path>,
    ) {
        {
            let mut l = log.lock().unwrap();
            l.open += 1;
            l.most_open = l.most_open.max(l.open);
        }
        let mut req = Vec::new();
        let mut b = [0u8; 1024];
        while !req.windows(4).any(|w| w == b"\r\n\r\n") {
            match conn.read(&mut b) {
                Ok(0) | Err(_) => break,
                Ok(n) => req.extend_from_slice(&b[..n]),
            }
        }
        let req = String::from_utf8_lossy(&req).to_string();
        let path = req.split(' ').nth(1).unwrap_or("").to_string();
        let inm = req.lines().find_map(|l| {
            l.to_ascii_lowercase()
                .starts_with("if-none-match:")
                .then(|| l[14..].trim().to_string())
        });
        // `Range: bytes=-N`: the last N bytes, as a bucket answers (206).
        let range: Option<usize> = req.lines().find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("range: bytes=-")
                .and_then(|n| n.trim().parse().ok())
        });
        let reply = {
            let mut r = routes.lock().unwrap();
            match r.get_mut(&path) {
                Some(q) if q.len() > 1 => q.pop_front(),
                Some(q) => q.front().cloned(),
                None => root
                    .and_then(|r| std::fs::read(r.join(path.trim_start_matches('/'))).ok())
                    .map(|b| Reply::Body(b, None)),
            }
        };
        {
            let mut l = log.lock().unwrap();
            *l.hits.entry(path.clone()).or_default() += 1;
            l.if_none_match.push((path, inm.clone()));
        }
        // (long enough for several downloads to overlap)
        if root.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        let head = |status: &str, len: usize, etag: &Option<String>| {
            let e = etag
                .as_ref()
                .map(|e| format!("ETag: {e}\r\n"))
                .unwrap_or_default();
            format!("HTTP/1.1 {status}\r\nContent-Length: {len}\r\n{e}Connection: close\r\n\r\n")
        };
        let _ = match reply {
            Some(Reply::Body(_, etag)) if etag.is_some() && inm == etag => {
                conn.write_all(head("304 Not Modified", 0, &etag).as_bytes())
            }
            Some(Reply::Body(body, etag)) => match range {
                Some(n) => {
                    let end = &body[body.len().saturating_sub(n)..];
                    conn.write_all(head("206 Partial Content", end.len(), &etag).as_bytes())
                        .and_then(|_| conn.write_all(end))
                }
                None => conn
                    .write_all(head("200 OK", body.len(), &etag).as_bytes())
                    .and_then(|_| conn.write_all(&body)),
            },
            Some(Reply::Cut(body)) => conn
                .write_all(head("200 OK", body.len(), &None).as_bytes())
                .and_then(|_| conn.write_all(&body[..body.len() / 2])),
            Some(Reply::Status(s)) => conn.write_all(head(&format!("{s} X"), 0, &None).as_bytes()),
            None => conn.write_all(head("404 Not Found", 0, &None).as_bytes()),
        };
        let _ = conn.flush();
        drop(conn);
        log.lock().unwrap().open -= 1;
    }

    /// A fresh folder for one test (under the system's temporary folder).
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-world-fetch-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn fetcher(server: &Server, cache: &std::path::Path, limit: u64) -> Fetcher {
        let mut f = Fetcher::new(
            Source::Http(server.base.clone()),
            cache.to_path_buf(),
            limit,
        );
        // (the tries without the pauses)
        f.waits = vec![std::time::Duration::ZERO; f.waits.len()];
        f
    }
    const BIG: u64 = 1 << 30;
    /// Every file under `dir`, relative, sorted.
    fn files(dir: &std::path::Path) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    stack.push(e.path());
                } else {
                    out.push(
                        e.path()
                            .strip_prefix(dir)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        out.sort();
        out
    }

    /// A body followed by its FNV-1a 64 (a scene file's or a picture object's trailer).
    fn sealed(body: &[u8]) -> Vec<u8> {
        let mut b = body.to_vec();
        b.extend_from_slice(&fnv1a(body).to_le_bytes());
        b
    }
    fn trailer(b: &[u8]) -> u64 {
        u64::from_le_bytes(b[b.len() - 8..].try_into().unwrap())
    }
    /// A picture object's bytes (only its trailer is read here) and its name.
    fn mesh(tag: &str, kind: &str, level: u8) -> (String, Vec<u8>) {
        let b = sealed(format!("M7MESH\0\0 {tag}").as_bytes());
        (
            format!("{level}/1234abc.{:016x}.{kind}.m7m", trailer(&b)),
            b,
        )
    }
    /// A felt tile object (a deflated scene file) and its name.
    fn tile(tag: &str) -> (String, Vec<u8>) {
        let scene = sealed(format!("M7SCENE\0 tile {tag}").as_bytes());
        (
            format!("13/1234ab.{:016x}.m7t", trailer(&scene)),
            m7_scene::world::object_bytes(&scene),
        )
    }
    fn directory(tag: &str) -> (String, Vec<u8>) {
        let scene = sealed(format!("M7SCENE\0 directory {tag}").as_bytes());
        (
            "5/1234.m7t".to_string(),
            m7_scene::world::object_bytes(&scene),
        )
    }

    #[test]
    fn names_of_the_five_kinds_are_read() {
        let n = Name::parse("15/478f0b54.00112233445566ff.low.m7m").unwrap();
        assert_eq!(
            (n.level, n.token.as_str(), n.sum, n.kind),
            (15, "478f0b54", Some(0x00112233445566ff), ObjKind::ChunkLow)
        );
        assert_eq!(
            Name::parse("15/478f0b54.00112233445566ff.full.m7m")
                .unwrap()
                .kind,
            ObjKind::ChunkFull
        );
        assert_eq!(
            Name::parse("13/478f0b.00112233445566ff.m7t").unwrap().kind,
            ObjKind::Tile
        );
        assert_eq!(
            Name::parse("11/478f.00112233445566ff.mid.m7m")
                .unwrap()
                .kind,
            ObjKind::Mid
        );
        assert_eq!(
            Name::parse("9/479.00112233445566ff.far.m7m").unwrap().kind,
            ObjKind::Far
        );
        let d = Name::parse("5/47c.m7t").unwrap();
        assert_eq!((d.kind, d.sum), (ObjKind::Directory, None));
    }

    #[test]
    fn names_that_are_not_objects_are_refused() {
        for bad in [
            "",
            "15/478f0b54.00112233445566ff.mid.m7m", // a mid's kind at a chunk's level
            "13/478f0b.00112233445566ff.low.m7m",
            "11/478f.0011223344556.mid.m7m", // a short checksum
            "11/478f.00112233445566fg.mid.m7m",
            "5/47c.00112233445566ff.m7t", // a directory has no checksum in its name
            "13/478f0b.m7t",              // a tile has
            "7/478f.00112233445566ff.mid.m7m",
            "../13/478f0b.00112233445566ff.m7t",
            "/13/478f0b.00112233445566ff.m7t",
            "13/../478f0b.00112233445566ff.m7t",
            "13/478F0B.00112233445566ff.m7t", // tokens are lower case
            "13/.00112233445566ff.m7t",
            "f1/13/478f0b.00112233445566ff.m7t",
        ] {
            assert!(Name::parse(bad).is_err(), "{bad:?} was taken");
        }
    }

    #[test]
    fn whole_objects_pass_and_damaged_ones_do_not() {
        let (rel, b) = mesh("a", "low", 15);
        let n = Name::parse(&rel).unwrap();
        verify(&n, &b).unwrap();
        // Another object's bytes under this name.
        let (_, other) = mesh("b", "low", 15);
        assert!(verify(&n, &other).is_err());
        // Damaged inside, trailer intact.
        let mut d = b.clone();
        d[9] ^= 1;
        assert!(verify(&n, &d).is_err());
        // Truncated.
        assert!(verify(&n, &b[..b.len() - 3]).is_err());
        assert!(verify(&n, &[]).is_err());

        let (rel, b) = tile("a");
        let n = Name::parse(&rel).unwrap();
        verify(&n, &b).unwrap();
        let (_, other) = tile("b");
        assert!(verify(&n, &other).is_err());
        assert!(verify(&n, &b[..b.len() - 1]).is_err());

        let (rel, b) = directory("a");
        let n = Name::parse(&rel).unwrap();
        verify(&n, &b).unwrap();
        let mut d = b.clone();
        let k = d.len() - 2;
        d[k] ^= 0x40;
        assert!(verify(&n, &d).is_err());
    }

    /// A picture from above and a directory's list of them, as `m7_scene::topview` writes
    /// them, with their names.
    fn top(tile: Cell) -> ((String, Vec<u8>), (String, Vec<u8>)) {
        use m7_scene::topview::{TopList, TopPicture};
        let picture = TopPicture {
            cell: tile,
            size: 2,
            rgba: vec![9; 16],
        }
        .to_bytes();
        let sum = TopPicture::checksum(&picture);
        let list = TopList {
            cell: tile.parent(5),
            pictures: vec![(tile, sum)],
        };
        (
            (TopPicture::path(tile, sum), picture),
            (TopList::path(tile.parent(5)), list.to_bytes()),
        )
    }

    #[test]
    fn pictures_from_above_and_their_lists_are_objects_too() {
        let tile = Cell::of_latlon(45.885, 10.842, 13);
        let ((p, pb), (l, lb)) = top(tile);
        // Their names: a picture beside the objects of its level, under its checksum; a
        // list beside its directory, under a fixed name.
        let name = Name::parse(&p).unwrap();
        assert_eq!((name.level, name.kind), (13, ObjKind::Top));
        assert_eq!(name.sum, Some(trailer(&pb)));
        let list = Name::parse(&l).unwrap();
        assert_eq!(
            (list.level, list.kind, list.sum),
            (5, ObjKind::TopList, None)
        );
        for bad in [
            "15/47821724.0000000000000001.top.m7p",
            "13/47821724.top.m7p",
            "13/477c.top.m7l",
        ] {
            assert!(Name::parse(bad).is_err(), "{bad}");
        }
        // Whole ones pass; a picture under another checksum, a damaged one and one kind
        // under the other's name do not.
        assert_eq!(verify(&name, &pb), Ok(()));
        assert_eq!(verify(&list, &lb), Ok(()));
        let other =
            Name::parse(&p.replace(&format!("{:016x}", trailer(&pb)), "0000000000000001")).unwrap();
        assert!(verify(&other, &pb).is_err());
        let mut cut = pb.clone();
        cut.pop();
        assert!(verify(&name, &cut).is_err());
        assert!(verify(&name, &lb).is_err() && verify(&list, &pb).is_err());
        // A list is fetched as a directory is: once a run, and kept.
        let server = Server::start();
        server.put(&l, &[Reply::Body(lb.clone(), Some("\"v1\"".into()))]);
        server.put(&p, &[Reply::Body(pb.clone(), None)]);
        let cache = scratch("top");
        let f = fetcher(&server, &cache, BIG);
        assert_eq!(f.get(&l).unwrap(), lb);
        assert_eq!(f.get(&l).unwrap(), lb);
        assert_eq!(f.get(&p).unwrap(), pb);
        assert_eq!(f.get(&p).unwrap(), pb);
        assert_eq!((server.hits(&l), server.hits(&p)), (1, 1));
        assert!(f.has(&p) && f.has(&l) && !f.has("13/47821724.0000000000000001.top.m7p"));
    }

    #[test]
    fn the_end_of_an_object_is_had_without_the_rest() {
        let (m, mb) = mesh("with children at its end", "mid", 11);
        let server = Server::start();
        server.put(&m, &[Reply::Body(mb.clone(), None)]);
        let cache = scratch("tail");
        let f = fetcher(&server, &cache, BIG);
        // Asked of the server alone: the last bytes, nothing cached.
        assert_eq!(f.tail(&m, 12).unwrap(), mb[mb.len() - 12..]);
        assert!(files(&cache).is_empty() && !f.has(&m));
        assert_eq!(server.hits(&m), 1);
        // More than there is: all of it. Once the object is in the cache, its file's end,
        // with no request. One that is not there: an error at once.
        assert_eq!(f.tail(&m, 1 << 20).unwrap(), mb);
        f.get(&m).unwrap();
        let before = server.hits(&m);
        assert_eq!(f.tail(&m, 12).unwrap(), mb[mb.len() - 12..]);
        assert_eq!(server.hits(&m), before);
        let (gone, _) = mesh("not there", "mid", 11);
        assert!(f.tail(&gone, 12).unwrap_err().contains("HTTP 404"));
        assert_eq!(server.hits(&gone), 1);
        assert!(f.tail("11/../x", 12).is_err(), "only objects' names");
        // A folder: its files' ends.
        let root = scratch("tail-folder");
        std::fs::create_dir_all(root.join("f1/11")).unwrap();
        std::fs::write(root.join("f1").join(&m), &mb).unwrap();
        let folder = Fetcher::new(Source::Folder(root.clone()), scratch("tail-none"), BIG);
        assert_eq!(folder.tail(&m, 12).unwrap(), mb[mb.len() - 12..]);
        assert!(folder.tail(&gone, 12).is_err());
        assert!(folder.has(&m) && !folder.has(&gone));
        assert_eq!(folder.home(), root);
        assert_eq!(f.home(), cache);
    }

    /// A directory's object for a cell, and its name.
    fn directory_of(c: Cell) -> (String, Vec<u8>) {
        let scene = sealed(format!("M7SCENE\0 directory of {c}").as_bytes());
        (directory_name(c), m7_scene::world::object_bytes(&scene))
    }

    #[test]
    fn directories_are_found_by_name_from_a_known_place() {
        // Three directories in a row east of the Busa's, and one far away that nothing
        // leads to. A bucket does not list: they are found from the place's own cell, each
        // neighbour asked by name.
        let seed = [45.885, 10.842];
        let a = Cell::of_latlon(seed[0], seed[1], 5);
        let b = Cell { i: a.i + 1, ..a };
        let c = Cell { i: a.i + 2, ..a };
        let far = Cell {
            i: a.i + 9,
            j: a.j + 9,
            ..a
        };
        let server = Server::start();
        for d in [a, b, c, far] {
            let (name, bytes) = directory_of(d);
            server.put(&name, &[Reply::Body(bytes, Some("\"v1\"".into()))]);
        }
        let cache = scratch("dirs");
        let f = fetcher(&server, &cache, BIG);
        let found = f.directories(&[seed, seed]).unwrap();
        assert_eq!(found.iter().map(|d| d.0).collect::<Vec<_>>(), [a, b, c]);
        assert_eq!(found[1].1, directory_of(b).1);
        // Each asked once: the three, and their neighbours that are not there (404).
        assert_eq!(
            (
                server.hits(&directory_name(a)),
                server.hits(&directory_name(far))
            ),
            (1, 0)
        );
        // (the Busa's directory is on its cube face's edge, i = 0: no neighbours beyond it,
        // `Cell::neighbours`; so the three in a row have nine others, not twelve)
        assert_eq!(a.i, 0);
        let asked: usize = server.log.lock().unwrap().hits.values().sum();
        assert_eq!(
            asked,
            3 + 9,
            "the three, and their nine neighbours that are not there"
        );
        // A second run with the network gone: the same three, from the cache, with no
        // neighbour waited for.
        let mut server = server;
        server.stop();
        let again = fetcher(&server, &cache, BIG);
        let t0 = std::time::Instant::now();
        let found = again.directories(&[seed]).unwrap();
        assert_eq!(found.iter().map(|d| d.0).collect::<Vec<_>>(), [a, b, c]);
        assert!(again.out_of_date());
        assert!(t0.elapsed().as_secs_f64() < 5.0);
        // With nothing cached and no network: an error. No place known: an error.
        let empty = fetcher(&server, &scratch("dirs-empty"), BIG);
        assert!(empty.directories(&[seed]).is_err());
        assert!(again.directories(&[]).is_err());
        // A folder: the directories in it.
        let root = scratch("dirs-folder");
        std::fs::create_dir_all(root.join("f1/5")).unwrap();
        for d in [a, far] {
            let (name, bytes) = directory_of(d);
            std::fs::write(root.join("f1").join(name), bytes).unwrap();
        }
        std::fs::write(
            root.join("f1/5").join(format!("{}.top.m7l", a.token())),
            b"a list, not a directory",
        )
        .unwrap();
        let folder = Fetcher::new(Source::Folder(root), scratch("dirs-none"), BIG);
        let found = folder.directories(&[]).unwrap();
        assert_eq!(found.iter().map(|d| d.0).collect::<Vec<_>>(), [a, far]);
    }

    #[test]
    fn the_source_is_m7_world_then_the_list() {
        let list = "# comment\nbase = https://bucket.example/world/\n";
        // A baked world beside the game comes before the bucket, after `M7_WORLD`.
        let local = Some(PathBuf::from("assets/world"));
        assert_eq!(
            choose_source(None, local.clone(), list),
            Some(Source::Folder(PathBuf::from("assets/world")))
        );
        assert_eq!(
            choose_source(Some("http://127.0.0.1:8000"), local, list),
            Some(Source::Http("http://127.0.0.1:8000".into()))
        );
        assert_eq!(
            choose_source(None, None, list),
            Some(Source::Http("https://bucket.example/world".into()))
        );
        assert_eq!(
            choose_source(Some("http://127.0.0.1:8000"), None, list),
            Some(Source::Http("http://127.0.0.1:8000".into()))
        );
        assert_eq!(
            choose_source(Some("/some/folder"), None, list),
            Some(Source::Folder(PathBuf::from("/some/folder")))
        );
        assert_eq!(
            choose_source(Some(""), None, list),
            Some(Source::Http("https://bucket.example/world".into()))
        );
        assert_eq!(
            choose_source(None, None, "# no base yet\n# base = https://x\n"),
            None
        );
    }

    #[test]
    fn a_clean_start_downloads_checks_and_caches() {
        let s = Server::start();
        let cache = scratch("clean");
        let (t, tb) = tile("a");
        let (m, mb) = mesh("a", "full", 15);
        s.put(&t, &[Reply::Body(tb.clone(), None)]);
        s.put(&m, &[Reply::Body(mb.clone(), None)]);
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(f.get(&m).unwrap(), mb);
        assert_eq!(std::fs::read(cache.join("f1").join(&t)).unwrap(), tb);
        assert_eq!(
            files(&cache),
            vec![format!("f1/{t}"), format!("f1/{m}")],
            "nothing but the objects (no .part left)"
        );
        // Asked again, in this run and the next: from the cache, the network not asked.
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(fetcher(&s, &cache, BIG).get(&m).unwrap(), mb);
        assert_eq!((s.hits(&t), s.hits(&m)), (1, 1));
    }

    #[test]
    fn with_the_server_off_the_cache_serves() {
        let mut s = Server::start();
        let cache = scratch("off");
        let (t, tb) = tile("a");
        let (d, db) = directory("a");
        let (m, mb) = mesh("a", "mid", 11);
        s.put(&t, &[Reply::Body(tb.clone(), None)]);
        s.put(&d, &[Reply::Body(db.clone(), Some("\"d1\"".into()))]);
        s.put(&m, &[Reply::Body(mb, None)]);
        let f = fetcher(&s, &cache, BIG);
        f.get(&t).unwrap();
        f.get(&d).unwrap();
        assert!(!f.out_of_date());
        s.stop();
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(f.get(&d).unwrap(), db, "the directory from the cache");
        assert!(f.out_of_date(), "and said to be maybe out of date");
        assert!(f.get(&m).is_err(), "not cached and no network");
        // No cache at all and no network: an error, nothing written.
        let empty = scratch("off-empty");
        assert!(fetcher(&s, &empty, BIG).get(&d).is_err());
        assert!(files(&empty).is_empty());
    }

    #[test]
    fn a_cut_transfer_is_tried_again_and_never_cached() {
        let s = Server::start();
        let cache = scratch("cut");
        let (t, tb) = tile("a");
        let (m, mb) = mesh("b", "low", 15);
        s.put(&t, &[Reply::Cut(tb.clone()), Reply::Body(tb.clone(), None)]);
        s.put(&m, &[Reply::Cut(mb)]);
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(s.hits(&t), 2);
        let e = f.get(&m).unwrap_err();
        assert_eq!(s.hits(&m), 3, "three tries: {e}");
        assert_eq!(files(&cache), vec![format!("f1/{t}")]);
        // Failed, then asked again: tried again.
        assert!(f.get(&m).is_err());
        assert_eq!(s.hits(&m), 6);
    }

    #[test]
    fn a_wrong_checksum_is_refused_and_not_cached() {
        let s = Server::start();
        let cache = scratch("sum");
        let (m, _) = mesh("a", "low", 15);
        let (_, other) = mesh("b", "low", 15);
        s.put(&m, &[Reply::Body(other, None)]);
        let e = fetcher(&s, &cache, BIG).get(&m).unwrap_err();
        assert!(e.contains("checksum"), "{e}");
        assert!(files(&cache).is_empty());
    }

    #[test]
    fn a_missing_object_fails_at_once() {
        let s = Server::start();
        let cache = scratch("404");
        let (t, _) = tile("a");
        let (m, _) = mesh("a", "far", 9);
        s.put(&m, &[Reply::Status(403)]);
        let f = fetcher(&s, &cache, BIG);
        let e = f.get(&t).unwrap_err();
        assert!(e.contains("404"), "{e}");
        assert_eq!(
            s.hits(&t),
            1,
            "a listed child that is not there is not tried again"
        );
        assert!(f.get(&m).unwrap_err().contains("403"));
        assert_eq!(s.hits(&m), 1);
        // A name that is not an object's is not asked for.
        assert!(f.get("13/../../secret").is_err());
        assert!(files(&cache).is_empty());
    }

    #[test]
    fn a_directory_is_asked_once_a_run_and_revalidated() {
        let s = Server::start();
        let cache = scratch("dir");
        let (d, db) = directory("a");
        s.put(&d, &[Reply::Body(db.clone(), Some("\"v1\"".into()))]);
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&d).unwrap(), db);
        assert_eq!(f.get(&d).unwrap(), db);
        assert_eq!(s.hits(&d), 1, "once a run");
        // The next run asks with the ETag it has and is told nothing changed.
        assert_eq!(fetcher(&s, &cache, BIG).get(&d).unwrap(), db);
        assert_eq!(s.hits(&d), 2);
        let inm = s.log.lock().unwrap().if_none_match.clone();
        assert_eq!(inm.last().unwrap().1.as_deref(), Some("\"v1\""));
        // Published again: the next run gets the new one and keeps it.
        let (_, db2) = directory("b");
        s.put(&d, &[Reply::Body(db2.clone(), Some("\"v2\"".into()))]);
        assert_eq!(fetcher(&s, &cache, BIG).get(&d).unwrap(), db2);
        assert_eq!(std::fs::read(cache.join("f1").join(&d)).unwrap(), db2);
        // A damaged directory is refused and the cached one kept.
        let mut bad = db2.clone();
        let k = bad.len() - 2;
        bad[k] ^= 0x40;
        s.put(&d, &[Reply::Body(bad, Some("\"v3\"".into()))]);
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&d).unwrap(), db2);
        assert!(f.out_of_date());
    }

    #[test]
    fn the_cache_keeps_under_its_limit_and_spares_what_is_in_use() {
        let s = Server::start();
        let cache = scratch("limit");
        let objs: Vec<(String, Vec<u8>)> = (0..6)
            .map(|k| mesh(&format!("{k}{}", "x".repeat(1000)), "low", 15))
            .collect();
        for (rel, b) in &objs {
            s.put(rel, &[Reply::Body(b.clone(), None)]);
        }
        let size = objs[0].1.len() as u64;
        // A first run fetches 0..4; then they are made old, 0 the oldest.
        let f = fetcher(&s, &cache, BIG);
        for (rel, _) in &objs[..4] {
            f.get(rel).unwrap();
        }
        let day = std::time::Duration::from_secs(86_400);
        for (k, (rel, _)) in objs[..4].iter().enumerate() {
            let file = std::fs::File::options()
                .append(true)
                .open(cache.join("f1").join(rel))
                .unwrap();
            file.set_modified(std::time::SystemTime::now() - day * (10 - k as u32))
                .unwrap();
        }
        // The next run, with room for three: it uses 0 from the cache, then fetches 4 and 5.
        let f = fetcher(&s, &cache, 3 * size + size / 2);
        f.get(&objs[0].0).unwrap();
        f.get(&objs[4].0).unwrap();
        f.get(&objs[5].0).unwrap();
        let have = files(&cache);
        let kept = |k: usize| have.contains(&format!("f1/{}", objs[k].0));
        assert!(kept(0), "used in this run: spared although the oldest");
        assert!(!kept(1) && !kept(2), "the oldest unused ones went");
        assert!(kept(4) && kept(5));
        assert_eq!(have.len(), 3, "{have:?}");
    }

    #[test]
    fn what_other_threads_just_fetched_is_never_trimmed() {
        // A cache too small for anything: every object stored makes room, while other
        // threads are storing theirs. None of them may go: all are used in this run.
        let root = scratch("race-src");
        let objs: Vec<(String, Vec<u8>)> = (0..400)
            .map(|k| mesh(&format!("{k}{}", "y".repeat(2000)), "low", 15))
            .collect();
        for (rel, b) in &objs {
            let p = root.join("f1").join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        }
        let s = Server::serving(Some(root));
        let cache = scratch("race");
        let f = fetcher(&s, &cache, 1);
        std::thread::scope(|sc| {
            for part in objs.chunks(25) {
                let f = &f;
                sc.spawn(move || part.iter().for_each(|(rel, _)| drop(f.get(rel).unwrap())));
            }
        });
        assert_eq!(files(&cache).len(), objs.len());
    }

    #[test]
    fn downloads_at_once_are_at_most_four() {
        let s = Server::start();
        let cache = scratch("many");
        let objs: Vec<(String, Vec<u8>)> =
            (0..12).map(|k| mesh(&k.to_string(), "full", 15)).collect();
        for (rel, b) in &objs {
            s.put(rel, &[Reply::Body(b.clone(), None)]);
        }
        let f = fetcher(&s, &cache, BIG);
        std::thread::scope(|sc| {
            for (rel, b) in &objs {
                let f = &f;
                sc.spawn(move || assert_eq!(&f.get(rel).unwrap(), b));
            }
        });
        let most = s.log.lock().unwrap().most_open;
        assert!((2..=4).contains(&most), "{most} at once");
        assert_eq!(files(&cache).len(), 12);
    }

    #[test]
    fn a_folder_source_reads_its_f1_as_it_is() {
        let root = scratch("folder");
        let (t, tb) = tile("a");
        let (m, mb) = mesh("a", "low", 15);
        for (rel, b) in [(&t, &tb), (&m, &mb)] {
            let p = root.join("f1").join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        }
        let cache = scratch("folder-cache");
        let f = Fetcher::new(Source::Folder(root.clone()), cache.clone(), BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(f.get(&m).unwrap(), mb);
        assert!(
            files(&cache).is_empty(),
            "a folder is not copied into the cache"
        );
        let (missing, _) = tile("b");
        assert!(f.get(&missing).is_err());
        assert!(f.get("13/../secret").is_err(), "only objects' names");
        // A folder is the bake's, checked when it was written (`7m --bake-world`): it is read
        // as it is, not inflated and checked again on every read.
        let mut bad = mb.clone();
        bad[10] ^= 1;
        std::fs::write(root.join("f1").join(&m), &bad).unwrap();
        assert_eq!(f.get(&m).unwrap(), bad);
    }

    /// Every object of a baked world (`7m --bake-world ... --bake-out DIR`), fetched over HTTP
    /// from a local server into an empty cache, then again with the server off. Reports the
    /// times. Slow (the Busa: 3,121 objects, 1.6 GB):
    /// `M7_WORLD_BAKED=DIR cargo test --release -p m7-app world_fetch::tests::a_baked_world -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_baked_world_comes_through_whole() {
        let Some(dir) = std::env::var_os("M7_WORLD_BAKED").map(PathBuf::from) else {
            eprintln!("M7_WORLD_BAKED not set: skipped");
            return;
        };
        let objects: Vec<String> = files(&dir.join(GENERATION));
        assert!(!objects.is_empty());
        let mut s = Server::serving(Some(dir.clone()));
        let cache = scratch("baked");
        let f = fetcher(&s, &cache, BIG);
        let t0 = std::time::Instant::now();
        let bytes: u64 = std::thread::scope(|sc| {
            let chunks: Vec<&[String]> = objects.chunks(objects.len().div_ceil(8)).collect();
            let hs: Vec<_> = chunks
                .into_iter()
                .map(|part| {
                    sc.spawn(|| {
                        part.iter()
                            .map(|rel| f.get(rel).unwrap_or_else(|e| panic!("{e}")).len() as u64)
                            .sum::<u64>()
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).sum()
        });
        let t_get = t0.elapsed().as_secs_f64();
        assert_eq!(
            files(&cache.join(GENERATION)),
            objects,
            "every object cached, nothing else"
        );
        for rel in &objects {
            assert!(
                std::fs::read(cache.join(GENERATION).join(rel)).unwrap()
                    == std::fs::read(dir.join(GENERATION).join(rel)).unwrap(),
                "{rel}"
            );
        }
        // The checking alone, by kind.
        let mut by: HashMap<&str, (usize, f64)> = HashMap::new();
        for rel in &objects {
            let b = std::fs::read(dir.join(GENERATION).join(rel)).unwrap();
            let n = Name::parse(rel).unwrap();
            let t = std::time::Instant::now();
            verify(&n, &b).unwrap();
            let e = by.entry(rel.split('/').next().unwrap()).or_default();
            e.0 += 1;
            e.1 = e.1.max(t.elapsed().as_secs_f64());
        }
        s.stop();
        let t1 = std::time::Instant::now();
        let f = fetcher(&s, &cache, BIG);
        for rel in &objects {
            f.get(rel).unwrap();
        }
        let t_cached = t1.elapsed().as_secs_f64();
        assert!(
            f.out_of_date(),
            "the directories from the cache, the server off"
        );
        eprintln!("{} objects, {:.1} MB: fetched and checked in {t_get:.1} s over a local server (8 callers, {DOWNLOADS} at once); read again from the cache with the server off in {t_cached:.1} s", objects.len(), bytes as f64 / 1e6);
        let mut levels: Vec<_> = by.into_iter().collect();
        levels.sort_by_key(|(l, _)| l.parse::<u32>().unwrap());
        for (level, (n, worst)) in levels {
            eprintln!(
                "  level {level}: {n} objects, checking took at most {:.1} ms",
                worst * 1e3
            );
        }
    }
}

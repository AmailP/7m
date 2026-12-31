//! The scene bricks' objects, fetched and kept in a cache on disk (design:
//! `docs/world-publishing.md`). One entry point, `Fetcher::get`: an object's bytes by its
//! name under the folder of the scene bricks (`v12/`, `m7_scene::bricks::FOLDER`), checked.
//!
//! - The source is `--baked-url`, else `M7_WORLD` (a folder, or an `http(s)://` address),
//!   else the scene bricks in `assets/world` (here, or beside the program: a package's). The
//!   `base = URL` line of `packaging/world.txt`, compiled in, is the online side's: read once
//!   the player chooses it on the globe, never on its own (`side`). A bucket's base or a folder
//!   holding `v12/` is read in its `v12/`; an address ending in `/v12`, or a folder holding
//!   the bricks' two folders itself, is read as given (`version_url`, `version_root`). Another
//!   version is refused (`wrong_version`). Every area is in that one folder.
//! - What it holds is in two folders, `osm/` and `open/`, each with an index (`index.m7i`): the
//!   level-5 cells with bricks, each with its list; in `metadata/`, what we chose for the game; and in
//!   `overrides/`, what is put over the bricks (`m7_scene::overrides`), each part with its `files.txt`.
//! - From a folder: read as it is (the bake checked it), nothing copied.
//! - From a zip of scene bricks (a scene pack as one file, `m7_scene::brick_zip`): each
//!   object read from it when asked for, nothing unpacked (`zip`).
//! - Over HTTP (native: ureq, rustls): a cached object is used without asking the network
//!   (its name carries its checksum). Otherwise it is downloaded (10 s to connect, 30 s for
//!   the object, at most `DOWNLOADS` at once, three tries 1 and 2 s apart; a 4xx answer is
//!   not tried again), checked (`Fetcher::get`), written beside its place as `.part` and renamed into place:
//!   a file in the cache is always whole and checked.
//! - The index and the lists (fixed names) are asked for once a run. Without an answer the
//!   cached copy is used and `out_of_date` says so.
//! - One run may read two sources (`Side`, the globe's switch): the one above, and beside it
//!   this machine's folder or the online bricks. A folder read is told by its root, so each
//!   open world goes on reading from its own (`fetched_at`).
//! - The cache is kept under `CACHE_LIMIT` by deleting the files used longest ago (their
//!   modification time is set when they are used), never one used in this run.
//! - The browser build runs all of this too: no folder is found there, and its download
//!   (`net`) is not written yet, so each source says so as on any machine without bricks.

use std::path::PathBuf;

use m7_scene::brick_zip::{both_in, OLDER};
use m7_scene::bricks::FOLDER;
use m7_scene::object::{Named, INDEX};
use m7_scene::overrides;
use m7_scene::world::is_version_folder;

/// What is said of an object whose bytes are not its own.
pub const DAMAGED: &str = "damaged or not the object named";

/// `packaging/world.txt`: the bucket's base, when there is one.
const LIST: &str = include_str!("../../../packaging/world.txt");

/// The cache's size limit [bytes]: 4 GB, the owner's choice. The whole set of bricks of
/// December 2026, with the pictures from above it had then, is 138 MB.
pub const CACHE_LIMIT: u64 = 4_000_000_000;

/// Downloads at once (the design's four download threads).
pub const DOWNLOADS: usize = 4;

/// A file of the two folders of scene bricks, by its name under the folder that holds them.
#[derive(Clone, Copy)]
enum OfTwo {
    Osm(Named<m7_osm_format::Kind>),
    Open(Named<m7_open_format::Kind>),
}

impl OfTwo {
    fn of(rel: &str) -> Option<OfTwo> {
        Named::of(rel).map(OfTwo::Osm).or_else(|| Named::of(rel).map(OfTwo::Open))
    }
    /// Whether its name carries no checksum: an index or a list.
    fn fixed(&self) -> bool {
        !matches!(self, OfTwo::Osm(Named::Object(..)) | OfTwo::Open(Named::Object(..)))
    }
    fn is_whole(&self, b: &[u8]) -> bool {
        match self {
            OfTwo::Osm(n) => n.check(b).is_ok(),
            OfTwo::Open(n) => n.check(b).is_ok(),
        }
    }
}

type Zip = m7_scene::brick_zip::BrickZip<std::fs::File>;

/// The zip of scene bricks at `root`, opened once per run; None when `root` is no file (a
/// folder, or nothing there).
pub fn zip(root: &std::path::Path) -> Option<Result<std::sync::Arc<Zip>, String>> {
    static OPEN: std::sync::Mutex<Vec<(PathBuf, std::sync::Arc<Zip>)>> = std::sync::Mutex::new(Vec::new());
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, z)) = open.iter().find(|(p, _)| p == root) {
        return Some(Ok(z.clone()));
    }
    if !root.is_file() {
        return None;
    }
    let z = std::fs::File::open(root).map_err(|e| e.to_string()).and_then(Zip::open);
    Some(match z {
        Ok(z) => {
            let z = std::sync::Arc::new(z);
            open.push((root.to_path_buf(), z.clone()));
            Ok(z)
        }
        Err(e) => Err(format!("{}: {e}", root.display())),
    })
}

/// The source of this run: `--baked-url`, else `M7_WORLD`, else a baked world in
/// `assets/world`. The online bricks are not among them unless their address was given: they
/// are read once the player chooses them on the globe (`side`).
pub fn source() -> Option<Source> {
    own_source(given().as_deref(), local_world())
}

fn own_source(given: Option<&str>, local: Option<PathBuf>) -> Option<Source> {
    choose_source(given, local, "")
}

/// The source given for this run: `--baked-url`, else `M7_WORLD`.
fn given() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    crate::cli::value(&args, "--baked-url").or_else(|| std::env::var("M7_WORLD").ok())
}

/// Why a source given (`--baked-url`, `M7_WORLD`) is not one this build reads: an address
/// or a folder naming another version's folder (`.../v9`), or a folder holding another
/// version's bricks and none of this build's. None when it may be read.
pub fn wrong_version(given: &str) -> Option<String> {
    let g = given.trim();
    let web = g.starts_with("http://") || g.starts_with("https://");
    // (the last part of the address, or of the folder's path by this system's rules: a
    // Windows path's `\`)
    let p = std::path::Path::new(g);
    // (the two folders are read whatever the folder that holds them is called)
    if !web && both_in(p) {
        return None;
    }
    let last = match web {
        true => g.trim_end_matches('/').rsplit('/').next().map(str::to_string),
        false => p.components().next_back().map(|c| c.as_os_str().to_string_lossy().to_string()),
    };
    if let Some(n) = last.filter(|n| is_version_folder(n) && n != FOLDER) {
        return Some(format!("{given} is the world's {n}/: this build reads {FOLDER}/"));
    }
    if web || both_in(&version_root(p)) {
        return None;
    }
    let mut others: Vec<String> = std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| is_version_folder(n) && older_in(&p.join(n)))
        .collect();
    others.sort();
    if others.is_empty() {
        // (an older version's, in a folder of another name)
        return older_in(p).then(|| format!("{given}: {OLDER}: it reads {FOLDER}/"));
    }
    Some(format!("{given} holds the world's {}/ and no {FOLDER}/: this build reads {FOLDER}/", others.join("/, ")))
}

/// Whether a folder holds the bricks of an older version: one index over both folders, or, before
/// that, its lists beside no index.
fn older_in(p: &std::path::Path) -> bool {
    p.join(INDEX).is_file() || p.join("5").is_dir()
}

/// Where a folder of the game's own data (`world`, `cars`) lies: `assets/<name>` here, or next to
/// (or above) the program, or a package's (`Contents/Resources/<name>` of the app,
/// `usr/share/7m/<name>`).
pub(crate) fn beside_the_game(name: &str) -> Vec<PathBuf> {
    let assets = PathBuf::from("assets").join(name);
    let mut c = vec![assets.clone()];
    if let Ok(exe) = std::env::current_exe() {
        c.extend(exe.ancestors().skip(1).take(5).map(|d| d.join(&assets)));
        c.extend(exe.ancestors().nth(2).map(|d| d.join("Resources").join(name)));
        c.extend(exe.ancestors().nth(2).map(|d| d.join("share/7m").join(name)));
    }
    c
}

/// The baked world beside the game: its version folder.
fn local_world() -> Option<PathBuf> {
    baked_in(beside_the_game("world"))
}

/// The scene bricks of the first of `folders` that holds them (in its `v12`).
fn baked_in(folders: Vec<PathBuf>) -> Option<PathBuf> {
    folders.iter().map(|p| p.join(FOLDER)).find(|p| both_in(p))
}

/// What is said where none of `folders` holds bricks of this version: that one holds an older
/// version's, or `none`.
fn no_bricks(folders: Vec<PathBuf>, none: &str) -> String {
    folders.iter().find_map(|p| wrong_version(&p.to_string_lossy())).unwrap_or(none.into())
}

/// The folder of scene bricks a local folder names: itself when it holds them or its
/// name is a version's (`v12`), else the one in it (`DIR/v12`).
pub fn version_root(p: &std::path::Path) -> PathBuf {
    let named = p
        .file_name()
        .is_some_and(|n| is_version_folder(&n.to_string_lossy()));
    match named || both_in(p) {
        true => p.to_path_buf(),
        false => p.join(FOLDER),
    }
}

/// The version folder an address names: itself when its last part is a version's folder
/// (`.../v12`), else its folder of scene bricks (a bucket's base: `BASE/v12`).
pub fn version_url(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    match b.rsplit('/').next().is_some_and(is_version_folder) {
        true => b.to_string(),
        false => format!("{b}/{FOLDER}"),
    }
}

/// The two sources the globe switches between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The folder or zip given to the run, else a baked world in `assets/world`.
    Local,
    /// The address given to the run, else the bucket `packaging/world.txt` names.
    Online,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Local => Side::Online,
            Side::Online => Side::Local,
        }
    }
}

/// Which side this run's own source is (`source`).
pub fn own_side() -> Side {
    side_of(source().as_ref())
}

fn side_of(source: Option<&Source>) -> Side {
    match source {
        Some(Source::Http(_)) => Side::Online,
        _ => Side::Local,
    }
}

/// The source of `side`, given this run's own: that one when it is of the side, else the
/// baked world beside the game (`local`) or the bucket of `list`.
fn source_of_side(side: Side, own: Option<Source>, local: Option<PathBuf>, list: &str) -> Option<Source> {
    match side {
        _ if own.is_some() && side_of(own.as_ref()) == side => own,
        Side::Local => local.map(Source::Folder),
        Side::Online => choose_source(None, None, list),
    }
}

/// The sources read beside this run's own: made when first asked for, kept for the run.
static BESIDE: std::sync::Mutex<Vec<std::sync::Arc<Fetcher>>> = std::sync::Mutex::new(Vec::new());

/// What reads `side`; making it asks nothing of the network. The online side's is made when
/// the player chooses it: before that, a run with no address given has no reader of an
/// address at all, and so asks no host.
pub fn side(side: Side) -> Result<std::sync::Arc<Fetcher>, String> {
    if source().is_some_and(|s| side_of(Some(&s)) == side) {
        return fetcher();
    }
    let source = source_of_side(side, source(), local_world(), LIST).ok_or_else(|| match side {
        Side::Local => no_bricks(beside_the_game("world"), "no bricks on this machine"),
        Side::Online => "no address of online bricks".into(),
    })?;
    let mut beside = BESIDE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(f) = beside.iter().find(|f| *f.source() == source) {
        return Ok(f.clone());
    }
    let f = std::sync::Arc::new(Fetcher::new(source, cache_folder(), CACHE_LIMIT));
    beside.push(f.clone());
    Ok(f)
}

/// The folder of the caches' version folders.
fn cache_folder() -> PathBuf {
    crate::paths::dirs().data.join("scenes").join("world")
}

/// The download whose cache `folder` is, if it is one's: what is read from it is to be
/// fetched (`Fetcher::get`), not only read.
pub fn fetched_at(folder: &std::path::Path) -> Option<std::sync::Arc<Fetcher>> {
    let is = |f: &std::sync::Arc<Fetcher>| matches!(f.source(), Source::Http(_)) && f.home() == folder;
    if let Some(f) = fetcher().ok().filter(is) {
        return Some(f);
    }
    BESIDE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|f| is(f)).cloned()
}

/// A source read beside the run's own (the tests' own).
#[cfg(test)]
pub fn beside(f: Fetcher) {
    BESIDE.lock().unwrap().push(std::sync::Arc::new(f));
}

/// The version folder this run reads: the source's when it is a folder, the cache's when
/// it is a download.
pub fn home() -> Option<PathBuf> {
    fetcher().ok().map(|f| f.home())
}

/// Whether `folder` is the cache of a download (`fetched_at`).
pub fn is_fetched(folder: &std::path::Path) -> bool {
    fetched_at(folder).is_some()
}

/// Of a download's cache, whether a directory was taken from it because the network did not
/// answer (the world may be out of date); None: `folder` is no download's.
pub fn download_at(folder: &std::path::Path) -> Option<bool> {
    fetched_at(folder).map(|f| f.out_of_date())
}

/// Whether this run's own source has a world to open: a folder with its index, a zip that
/// opens, or an address given for the run.
pub fn ready() -> bool {
    fetcher().is_ok_and(|f| match f.source() {
        Source::Zip(file) => zip(file).is_some_and(|z| z.is_ok()),
        Source::Http(_) => true,
        Source::Folder(root) => both_in(root),
    })
}

/// Why there is no world to open: the source given is refused, or none is known.
pub fn no_world() -> String {
    fetcher().err().unwrap_or_else(|| "no world".into())
}

fn fetcher() -> Result<std::sync::Arc<Fetcher>, String> {
    static F: std::sync::OnceLock<Result<std::sync::Arc<Fetcher>, String>> = std::sync::OnceLock::new();
    F.get_or_init(|| {
        if let Some(e) = given().as_deref().and_then(wrong_version) {
            return Err(e);
        }
        let source = source().ok_or_else(|| no_bricks(beside_the_game("world"), "no bricks on this machine: put a baked world in assets/world, or give a folder or a zip of scene bricks with --baked-url; or choose the online ones on the globe (Cmd-G or Ctrl-G, then Space)"))?;
        Ok(std::sync::Arc::new(Fetcher::new(source, cache_folder(), CACHE_LIMIT)))
    })
    .clone()
}

/// Where the objects come from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A folder of scene bricks on this disk (holding `osm/`, `open/`, ...).
    Folder(PathBuf),
    /// A zip of scene bricks on this disk.
    Zip(PathBuf),
    /// The `http(s)://` address of a version folder.
    Http(String),
}

/// The source: `given` when set (`--baked-url`, else `M7_WORLD`: a folder, a zip of scene
/// bricks or an `http(s)://` address), else `local` (a baked world beside the game: its version folder),
/// else the `base = URL` line of `packaging/world.txt`; an address or a folder in its
/// version folder (`version_url`, `version_root`).
pub fn choose_source(given: Option<&str>, local: Option<PathBuf>, list: &str) -> Option<Source> {
    let http = |s: &str| Source::Http(version_url(s));
    match given.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) if s.starts_with("http://") || s.starts_with("https://") => Some(http(s)),
        Some(s) if std::path::Path::new(s).is_file() => Some(Source::Zip(s.into())),
        Some(s) => Some(Source::Folder(version_root(std::path::Path::new(s)))),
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

pub use reading::Fetcher;

/// The tests' own guard on the one place a host is asked: every address is noted, and one
/// outside this machine is refused, so that no test reaches a host.
#[cfg(test)]
pub mod asked {
    use std::sync::Mutex;

    static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    pub(super) fn allow(url: &str) -> Result<(), String> {
        if url.starts_with("http://127.0.0.1:") {
            return Ok(());
        }
        ASKED.lock().unwrap().push(url.into());
        Err(format!("{url}: no test asks a host"))
    }

    /// The addresses of other machines asked for so far, in order.
    pub fn hosts() -> Vec<String> {
        ASKED.lock().unwrap().clone()
    }
}

/// The request itself: the one part of the reading that is a platform's own.
#[cfg(not(target_arch = "wasm32"))]
mod net {
    use super::reading::Fail;
    use std::time::Duration;

    /// The largest object accepted [bytes]. The largest brick of December
    /// 2026 is 9.7 MB; this only stops a wrong answer from filling memory.
    const MAX_OBJECT: u64 = 64 << 20;

    /// What a host answered; its body for a 200 only.
    pub struct Answer {
        pub status: u16,
        pub body: Vec<u8>,
    }

    pub struct Agent(ureq::Agent);

    impl Agent {
        pub fn new() -> Agent {
            let tls = ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(ureq::tls::RootCerts::WebPki)
                .build();
            let config = ureq::Agent::config_builder()
                .tls_config(tls)
                .timeout_connect(Some(Duration::from_secs(10)))
                .timeout_global(Some(Duration::from_secs(30)))
                .http_status_as_error(false)
                .user_agent(format!("7m/{}", env!("CARGO_PKG_VERSION")));
            Agent(config.build().new_agent())
        }

        pub fn get(&self, url: &str) -> Result<Answer, Fail> {
            let again = |e: ureq::Error| Fail::Again(e.to_string());
            let mut resp = self.0.get(url).call().map_err(again)?;
            let status = resp.status().as_u16();
            let body = match status {
                200 => resp.body_mut().with_config().limit(MAX_OBJECT).read_to_vec().map_err(again)?,
                _ => Vec::new(),
            };
            Ok(Answer { status, body })
        }
    }
}

/// The browser's: *not written yet*. Its requests answer in a later frame, which the reading
/// here does not wait for.
#[cfg(target_arch = "wasm32")]
mod net {
    use super::reading::Fail;

    #[allow(dead_code)] // (nothing answers yet)
    pub struct Answer {
        pub status: u16,
        pub body: Vec<u8>,
    }

    pub struct Agent;

    impl Agent {
        pub fn new() -> Agent {
            Agent
        }
        pub fn get(&self, _: &str) -> Result<Answer, Fail> {
            Err(Fail::Final("no download in the browser yet".into()))
        }
    }
}

mod reading {
    use super::*;
    use std::collections::HashSet;
    use std::path::Path;
    use std::sync::{Condvar, Mutex};
    use std::time::{Duration, SystemTime};

    /// Downloads and the cache. One per run (`get`); the tests make their own.
    pub struct Fetcher {
        source: Source,
        /// The cache's version folder (`<user data>/scenes/world/v12`): one folder per
        /// format, so a game of another format keeps its own.
        cache: PathBuf,
        /// Bytes the cache is kept under.
        limit: u64,
        /// The pauses between tries of one object (three tries).
        pub(super) waits: Vec<Duration>,
        agent: net::Agent,
        state: Mutex<State>,
        /// Downloads under way (at most `DOWNLOADS`).
        busy: (Mutex<usize>, Condvar),
    }

    #[derive(Default)]
    struct State {
        /// Objects asked for in this run: never deleted to make room.
        used: HashSet<String>,
        /// Fixed names (the lists, the index) already asked of the network in this run.
        dirs: HashSet<String>,
        /// The cache's size, once counted [bytes].
        total: Option<u64>,
        /// The size at which the cache is trimmed next: the limit, or more when the last trim
        /// could not get under it (everything left was used in this run).
        trim_at: Option<u64>,
        out_of_date: bool,
    }

    pub(super) enum Fail {
        /// Worth another try (no connection, a cut transfer, a server error, damaged bytes).
        Again(String),
        /// Not (the server says the object is not there, or not to be had).
        Final(String),
    }

    impl Fetcher {
        /// `cache`: the folder holding the cache's version folders.
        pub fn new(source: Source, cache: PathBuf, limit: u64) -> Fetcher {
            // (one folder a version, named by the address: another version's stays as it is)
            let cache = cache.join(match &source {
                Source::Http(b) => b.trim_end_matches('/').rsplit('/').next().filter(|n| is_version_folder(n)).unwrap_or(FOLDER).to_string(),
                Source::Folder(p) => p.file_name().map(|n| n.to_string_lossy().to_string()).filter(|n| is_version_folder(n)).unwrap_or(FOLDER.into()),
                Source::Zip(_) => FOLDER.to_string(),
            });
            Fetcher {
                source,
                cache,
                limit,
                waits: vec![Duration::from_secs(1), Duration::from_secs(2)],
                agent: net::Agent::new(),
                state: Mutex::default(),
                busy: (Mutex::new(0), Condvar::new()),
            }
        }

        /// A scene brick's object, list or index, a file of `metadata/` or a folder's licence
        /// text, by its name: read
        /// from the zip or the folder as it is, and from an address as follows. An object
        /// (its checksum in its name) from the cache when it is there,
        /// else downloaded and checked; the lists and the index (fixed names) asked once a
        /// run, the cache's copy used when the address does not answer. A file of `overrides/`,
        /// which has a fixed name too, is held to the size and the checksum its part's list
        /// gives it: from the cache when that has these bytes, else downloaded; a name the list
        /// does not have is asked of no one.
        pub fn get(&self, rel: &str) -> Result<Vec<u8>, String> {
            if let Source::Zip(file) = &self.source {
                return zip(file).ok_or_else(|| format!("{}: not there any more", file.display()))??.read(rel);
            }
            let of_two = OfTwo::of(rel);
            let list = overrides::Part::ALL.into_iter().any(|p| overrides::list_rel(p) == rel);
            let chosen = list || m7_scene::metadata::cell_of(rel).is_some();
            let licence = crate::about::LICENCES.contains(&rel);
            let fixed = chosen || licence || of_two.is_some_and(|t| t.fixed());
            let over = overrides::known(rel);
            if of_two.is_none() && !chosen && !licence && over.is_none() {
                return Err(format!("{rel:?} is not a scene brick's name"));
            }
            let base = match &self.source {
                Source::Folder(root) => return std::fs::read(root.join(rel)).map_err(|e| format!("{rel}: {e}")),
                Source::Zip(_) => unreachable!("read above"),
                Source::Http(base) => base,
            };
            let over = over.map(|(part, path)| self.listed(part, &path)).transpose()?;
            let file = self.cache.join(rel);
            // (asked once a run; and once the address has not answered, the cache's lists are
            // taken at once: each would wait out its tries)
            let asked = fixed && {
                let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
                s.dirs.contains(rel) || s.out_of_date
            };
            let good = |b: &[u8]| match (&of_two, &over) {
                (Some(t), _) => t.is_whole(b),
                (_, Some(l)) => b.len() as u64 == l.bytes && overrides::checksum(b) == l.sum,
                // (a page of the host's in its place names nobody)
                _ if licence => std::str::from_utf8(b).is_ok_and(|t| !crate::about::credits_of(t).is_empty()),
                _ if list => overrides::list_of(b).is_ok(),
                _ => m7_scene::metadata::check(rel, b).is_ok(),
            };
            if !fixed || asked {
                if let Ok(b) = std::fs::read(&file) {
                    // (an object kept damaged is deleted and fetched again)
                    if fixed || good(&b) {
                        self.used(rel, &file);
                        return Ok(b);
                    }
                    let _ = std::fs::remove_file(&file);
                }
            }
            // (a licence text holds up no world: not asked of an address that does not answer)
            if licence && self.out_of_date() {
                return Err(format!("{rel}: the address does not answer, and no copy is kept"));
            }
            let url = format!("{base}/{rel}");
            let mut last = String::new();
            // (what we chose is asked for once: without it a car starts on the road nearest the place; and a
            // licence text, whose credits the game knows but for a new source's; and a list of overrides,
            // which most sets need not have)
            let waits = if chosen || licence { &[][..] } else { &self.waits[..] };
            for k in 0..=waits.len() {
                if k > 0 {
                    std::thread::sleep(waits[k - 1]);
                }
                let got = {
                    let _slot = self.slot();
                    self.ask(&url)
                };
                match got {
                    Ok(b) if good(&b) => {
                        self.store(rel, &file, &b)?;
                        if fixed {
                            self.state.lock().unwrap_or_else(|e| e.into_inner()).dirs.insert(rel.to_string());
                        }
                        return Ok(b);
                    }
                    Ok(_) => last = DAMAGED.into(),
                    Err(Fail::Final(e)) => {
                        last = e;
                        break;
                    }
                    Err(Fail::Again(e)) => last = e,
                }
            }
            // (a list or the index the address does not give: the cache's, if any; an address
            // that says it has none has none, whatever another left in the cache)
            if (chosen || licence) && last == "HTTP 404" {
                let _ = std::fs::remove_file(&file);
            } else if fixed {
                if let Some(b) = std::fs::read(&file).ok().filter(|b| good(b)) {
                    bevy::log::warn!("world: {rel}: {last}; using the cached copy: it may be out of date");
                    // (tried once: one miss does not say the address is gone; and no text dates the bricks)
                    self.state.lock().unwrap_or_else(|e| e.into_inner()).out_of_date |= !chosen && !licence;
                    return Ok(b);
                }
            }
            Err(format!("{rel}: {last}"))
        }

        /// What the list of `part` says of its file `path`.
        fn listed(&self, part: overrides::Part, path: &str) -> Result<overrides::Listed, String> {
            let rel = overrides::list_rel(part);
            let all = overrides::list_of(&self.get(&rel)?).map_err(|e| format!("{rel}: {e}"))?;
            all.into_iter().find(|l| l.path == path).ok_or_else(|| format!("{}: not in {rel}", overrides::rel(part, path)))
        }

        /// Whether the address has given its lists in this run: else the cache's are read, and what is not in it
        /// is not to be had.
        pub fn answers(&self) -> bool {
            !self.state.lock().unwrap_or_else(|e| e.into_inner()).out_of_date
        }

        pub fn source(&self) -> &Source {
            &self.source
        }

        /// The version folder this reads: the source's, or the cache's.
        pub fn home(&self) -> PathBuf {
            match &self.source {
                Source::Folder(root) | Source::Zip(root) => root.clone(),
                Source::Http(_) => self.cache.clone(),
            }
        }

        /// Whether an object is at hand without the network.
        #[cfg(test)]
        pub fn has(&self, rel: &str) -> bool {
            match &self.source {
                Source::Zip(file) => zip(file).is_some_and(|z| z.is_ok_and(|z| z.has(rel))),
                _ => self.home().join(rel).is_file(),
            }
        }

        /// Whether the index or a list came from the cache because the network did not answer.
        pub fn out_of_date(&self) -> bool {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .out_of_date
        }

        /// The one place the game asks a host for anything.
        fn call(&self, url: &str) -> Result<net::Answer, Fail> {
            #[cfg(test)]
            asked::allow(url).map_err(Fail::Final)?;
            self.agent.get(url)
        }

        fn ask(&self, url: &str) -> Result<Vec<u8>, Fail> {
            let got = self.call(url)?;
            match got.status {
                200 => Ok(got.body),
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

        /// The cache's objects: (name under the bricks' folder, path, size, last used), at
        /// any depth (`osm/11/...`). `.part` files an hour old are left over from a run that
        /// stopped and are deleted. Only the objects named by checksum count: the index,
        /// the lists and the licences stay.
        fn files(&self) -> Vec<(String, PathBuf, u64, SystemTime)> {
            let mut out = Vec::new();
            let mut dirs = vec![(self.cache.clone(), String::new())];
            while let Some((dir, under)) = dirs.pop() {
                for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let (p, Ok(m)) = (e.path(), e.metadata()) else {
                        continue;
                    };
                    let rel = format!("{under}{}", e.file_name().to_string_lossy());
                    if m.is_dir() {
                        dirs.push((p, format!("{rel}/")));
                        continue;
                    }
                    let t = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    if rel.ends_with(".part") {
                        if t.elapsed().is_ok_and(|a| a > Duration::from_secs(3600)) {
                            let _ = std::fs::remove_file(&p);
                        }
                        continue;
                    }
                    let by_sum = OfTwo::of(&rel).is_some_and(|t| !t.fixed());
                    if !by_sum {
                        continue;
                    }
                    out.push((rel, p, m.len(), t));
                }
            }
            out
        }

        pub(super) fn count(&self) -> u64 {
            self.files().iter().map(|f| f.2).sum()
        }

        /// Delete the files used longest ago, not used in this run, until the cache holds at
        /// most `to` bytes; its size after.
        pub(super) fn trim(&self, used: &HashSet<String>, to: u64) -> u64 {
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
                    total -= len;
                }
            }
            total
        }
    }

    struct Slot<'a>(&'a (Mutex<usize>, Condvar));

    impl Drop for Slot<'_> {
        fn drop(&mut self) {
            *self.0 .0.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
            self.0 .1.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_scene::s2cell::Cell;
    use std::collections::{HashMap, VecDeque};
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    /// The map's index, as an address and a folder name it.
    const INDEX: &str = "osm/index.m7i";

    /// An index of one level-5 cell.
    fn index() -> Vec<u8> {
        m7_scene::object::index_bytes(&[Cell::of_latlon(45.885, 10.842, 5)])
    }

    /// The two indexes a folder of bricks is known by, in `root`.
    fn indexes_in(root: &std::path::Path) {
        for set in ["osm", "open"] {
            std::fs::create_dir_all(root.join(set)).unwrap();
            std::fs::write(root.join(set).join("index.m7i"), index()).unwrap();
        }
    }

    /// What the test server answers for a path, in turn (the last one repeats).
    #[derive(Clone)]
    enum Reply {
        /// 200 with these bytes.
        Body(Vec<u8>),
        /// 200 announcing the whole length, then half the bytes and the connection closed.
        Cut(Vec<u8>),
        Status(u16),
    }

    #[derive(Default)]
    struct Log {
        hits: HashMap<String, usize>,
        /// Requests taken whose answer still lacks its last byte: each of them has its
        /// client waiting. And the most of them at once.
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
        /// Also serving the files of `root` (a base: a folder holding the bricks' folder) where no route is set.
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
                .insert(format!("/{FOLDER}/{rel}"), replies.iter().cloned().collect());
        }
        fn hits(&self, rel: &str) -> usize {
            self.log
                .lock()
                .unwrap()
                .hits
                .get(&format!("/{FOLDER}/{rel}"))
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
        let reply = {
            let mut r = routes.lock().unwrap();
            match r.get_mut(&path) {
                Some(q) if q.len() > 1 => q.pop_front(),
                Some(q) => q.front().cloned(),
                None => root
                    .and_then(|r| std::fs::read(r.join(path.trim_start_matches('/'))).ok())
                    .map(Reply::Body),
            }
        };
        {
            let mut l = log.lock().unwrap();
            *l.hits.entry(path).or_default() += 1;
        }
        let head = |status: &str, len: usize| format!("HTTP/1.1 {status}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n");
        let mut answer = |status: &str, len: usize, body: &[u8]| {
            let mut all = head(status, len).into_bytes();
            all.extend_from_slice(body);
            let (most, last) = all.split_at(all.len() - 1);
            let _ = conn.write_all(most);
            // (long enough for several downloads to overlap, within the answer's body)
            if root.is_none() {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            // (counted out before the last byte goes: with it the client can be done, and
            // the next one here, before this thread runs again)
            log.lock().unwrap().open -= 1;
            let _ = conn.write_all(last);
            let _ = conn.flush();
        };
        match reply {
            Some(Reply::Body(body)) => answer("200 OK", body.len(), &body),
            Some(Reply::Cut(body)) => answer("200 OK", body.len(), &body[..body.len() / 2]),
            Some(Reply::Status(s)) => answer(&format!("{s} X"), 0, &[]),
            None => answer("404 Not Found", 0, &[]),
        }
    }

    /// A fresh folder for one test (under the system's temporary folder).
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-world-fetch-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// The bricks' index published again: the next run gets the new one and keeps it. One
    /// that comes damaged is refused, and the kept one read, said to be out of date.
    #[test]
    fn a_changed_index_is_taken_at_the_next_run_and_a_damaged_one_refused() {
        use m7_scene::object::index_bytes;
        let of = |p: [f64; 2]| index_bytes(&[Cell::of_latlon(p[0], p[1], 5)]);
        let (first, second) = (of([45.885, 10.842]), of([37.98, 14.23]));
        assert_ne!(first, second);
        let server = Server::start();
        let cache = scratch("index-changed");
        let next_run = || {
            let mut f = Fetcher::new(Source::Http(format!("{}/{FOLDER}", server.base)), cache.clone(), BIG);
            f.waits = vec![std::time::Duration::ZERO; 2];
            f
        };
        server.put(INDEX, &[Reply::Body(first.clone())]);
        assert_eq!(next_run().get(INDEX).unwrap(), first);
        server.put(INDEX, &[Reply::Body(second.clone())]);
        let f = next_run();
        assert_eq!(f.get(INDEX).unwrap(), second);
        assert!(!f.out_of_date());
        assert_eq!(std::fs::read(cache.join(FOLDER).join(INDEX)).unwrap(), second, "kept");
        let mut bad = first.clone();
        bad[0] ^= 0x40;
        server.put(INDEX, &[Reply::Body(bad)]);
        let f = next_run();
        assert_eq!(f.get(INDEX).unwrap(), second);
        assert!(f.out_of_date());
        assert_eq!(std::fs::read(cache.join(FOLDER).join(INDEX)).unwrap(), second, "still kept");
        let _ = std::fs::remove_dir_all(cache);
    }

    /// A zip of scene bricks as the source: chosen for a file, its objects those of the
    /// folder it was made from, nothing kept in the cache; another file, and a zip cut
    /// short, refused by name.
    #[test]
    fn scene_bricks_come_from_a_zip() {
        let base = scratch("bricks-zip");
        let root = base.join(FOLDER);
        let objects = crate::world_folders::made_up(&root);
        let file = base.join("pack.zip");
        m7_scene::brick_zip::pack(&root, &file).unwrap();
        let source = choose_source(file.to_str(), None, "").unwrap();
        assert_eq!(source, Source::Zip(file.clone()));
        let cache = base.join("cache");
        let f = Fetcher::new(source, cache.clone(), 1 << 30);
        assert_eq!(f.home(), file);
        for (r, b) in &objects {
            assert!(f.has(r));
            assert_eq!(&f.get(r).unwrap(), b, "{r}");
        }
        assert!(!f.has("osm/11/none.m7z") && f.get("osm/11/none.m7z").is_err());
        assert!(!cache.exists());
        let bytes = std::fs::read(&file).unwrap();
        for (name, b, why) in [("short.zip", &bytes[..bytes.len() - 9], "cut short"), ("other.bin", &b"another file"[..], "not a zip")] {
            std::fs::write(base.join(name), b).unwrap();
            let e = zip(&base.join(name)).unwrap().err().unwrap();
            assert!(e.contains(name) && e.contains(why), "{e}");
        }
        assert!(zip(&root).is_none() && zip(&base.join("gone.zip")).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The two folders from an address: each folder's index and list, and an
    /// object, taken and kept; a damaged one and another file's bytes refused; the cache
    /// serves once the address is gone, and trimming deletes the objects alone. What we chose
    /// for the game comes with them, where there is any. And the same two folders on this disk
    /// are taken by any name.
    #[test]
    fn the_two_folders_come_from_an_address() {
        let base = scratch("two-base");
        let root = base.join("any name");
        let objects = crate::world_folders::made_up(&root);
        assert_eq!(wrong_version(root.to_str().unwrap()), None);
        assert_eq!(version_root(&root), root);
        std::fs::rename(&root, base.join(FOLDER)).unwrap();
        let root = base.join(FOLDER);
        assert_eq!(version_root(&base), root);
        let mut server = Server::serving(Some(base.clone()));
        let cache = scratch("two-cache");
        let mut f = Fetcher::new(Source::Http(format!("{}/{FOLDER}", server.base)), cache.clone(), 1 << 30);
        f.waits = vec![std::time::Duration::ZERO; f.waits.len()];
        // (what we chose for the game: a cell that has none, whatever another address left in the
        // cache, or a file that is not right, is an error the reader goes on without)
        let starts = "metadata/starts/1314.json";
        let left = cache.join(FOLDER).join(starts);
        std::fs::create_dir_all(left.parent().unwrap()).unwrap();
        std::fs::write(&left, "{\"starts\": []}").unwrap();
        assert!(f.get(starts).unwrap_err().ends_with("HTTP 404") && !left.is_file());
        std::fs::create_dir_all(root.join("metadata/starts")).unwrap();
        std::fs::write(root.join(starts), "{").unwrap();
        assert!(f.get(starts).unwrap_err().contains("damaged"));
        std::fs::write(root.join(starts), "{\"starts\": []}").unwrap();
        let fixed = ["osm/index.m7i", "open/index.m7i", "osm/5/1314.list", "open/5/1314.list", "metadata/starts/1314.json", "osm/LICENCE.txt", "open/LICENCE.txt"];
        let whole = |f: &Fetcher| {
            for rel in fixed.into_iter().chain(objects.iter().map(|o| o.0.as_str())) {
                assert_eq!(f.get(rel).unwrap(), std::fs::read(root.join(rel)).unwrap(), "{rel}");
                assert!(cache.join(FOLDER).join(rel).is_file(), "{rel}: not kept");
            }
        };
        whole(&f);
        // (a licence text no text of ours: a host's own page)
        let text = std::fs::read(root.join("osm/LICENCE.txt")).unwrap();
        std::fs::remove_file(cache.join(FOLDER).join("osm/LICENCE.txt")).unwrap();
        std::fs::write(root.join("osm/LICENCE.txt"), "<html>Welcome</html>").unwrap();
        assert!(fetcher(&server, &cache, u64::MAX).get("osm/LICENCE.txt").unwrap_err().contains("damaged"));
        std::fs::write(root.join("osm/LICENCE.txt"), text).unwrap();
        whole(&f);
        // (and an address that has none does not credit whom another did)
        std::fs::rename(root.join("osm/LICENCE.txt"), root.join("kept")).unwrap();
        assert!(fetcher(&server, &cache, u64::MAX).get("osm/LICENCE.txt").unwrap_err().ends_with("HTTP 404"));
        assert!(!cache.join(FOLDER).join("osm/LICENCE.txt").is_file());
        std::fs::rename(root.join("kept"), root.join("osm/LICENCE.txt")).unwrap();
        std::fs::copy(root.join("osm/LICENCE.txt"), cache.join(FOLDER).join("osm/LICENCE.txt")).unwrap();
        for no in ["LICENCE.txt", "osm/../open/index.m7i", "other/index.m7i", "index.m7i", "osm/5/1314.places", "metadata/LICENCE.txt", "metadata/starts/1317274.json"] {
            assert!(f.get(no).unwrap_err().contains("not a scene brick's name"), "{no}");
        }
        // (the map's bytes under the ground's name)
        let [(map, bytes), (ground, _)] = &objects;
        let _ = std::fs::remove_file(cache.join(FOLDER).join(ground));
        let right = std::fs::read(root.join(ground)).unwrap();
        std::fs::write(root.join(ground), bytes).unwrap();
        assert!(f.get(ground).is_err());
        std::fs::write(root.join(ground), right).unwrap();
        // (a copy damaged in the cache is fetched again)
        std::fs::write(cache.join(FOLDER).join(map), &bytes[1..]).unwrap();
        whole(&f);
        server.stop();
        whole(&f);
        assert_eq!(f.count(), objects.iter().map(|o| o.1.len() as u64).sum::<u64>());
        assert_eq!(f.trim(&std::collections::HashSet::new(), 0), 0);
        assert!(fixed.iter().all(|rel| cache.join(FOLDER).join(rel).is_file()));
        let _ = (std::fs::remove_dir_all(&base), std::fs::remove_dir_all(&cache));
    }

    /// The overrides from an address: a part's list is asked for once a run, and without it the part has
    /// nothing; a file it names is taken when its bytes are the list's, kept, and taken from the cache
    /// from then on; no other name is asked for.
    #[test]
    fn the_overrides_come_from_an_address() {
        use crate::world_store::{overrides_files, read_override};
        use m7_scene::overrides::{self, Part};
        let base = scratch("over-base");
        let root = base.join(FOLDER);
        crate::world_folders::made_up(&root);
        let mut server = Server::serving(Some(base.clone()));
        let hits = |rel: &str| server.hits(rel);
        let lists = Part::ALL.map(overrides::list_rel);
        // (a set without them: a part each asked for once, and nothing else)
        let bare = scratch("over-bare");
        let f = fetcher(&server, &bare, BIG);
        let home = f.home();
        beside(f);
        assert_eq!(overrides_files(&home).unwrap(), []);
        assert_eq!(lists.each_ref().map(|l| hits(l)), [1, 1, 1]);
        // A part of two files.
        let (tree, rule) = ("overrides/ours/models/tree.glb", "overrides/ours/trees.ron");
        let ours = root.join("overrides/ours");
        std::fs::create_dir_all(ours.join("models")).unwrap();
        std::fs::write(root.join(tree), "a tree").unwrap();
        std::fs::write(root.join(rule), "()").unwrap();
        overrides::write_lists(&root.join("overrides")).unwrap();
        let cache = scratch("over-cache");
        let f = fetcher(&server, &cache, BIG);
        let home = f.home();
        beside(f);
        let files = overrides_files(&home).unwrap();
        assert_eq!(files.iter().map(|f| (f.0, f.1.path.as_str())).collect::<Vec<_>>(), [(Part::Ours, "models/tree.glb"), (Part::Ours, "trees.ron")]);
        for _ in 0..2 {
            assert_eq!(read_override(&home, Part::Ours, &files[0].1).unwrap(), b"a tree");
        }
        assert_eq!((hits(tree), hits(rule), hits(&lists[2])), (1, 0, 2), "asked again");
        assert_eq!(std::fs::read(home.join(tree)).unwrap(), b"a tree", "kept");
        // Names that no list has are asked of no one.
        let f = fetcher(&server, &cache, BIG);
        for no in ["overrides/ours/../x.ron", "overrides/ours/other.ron", "overrides/x.ron", "overrides/theirs/files.txt"] {
            assert!(f.get(no).is_err(), "{no}");
            assert_eq!(hits(no), 0, "{no}");
        }
        assert_eq!(hits("overrides/x.ron") + hits("x.ron"), 0);
        // Published again: the new list's file takes the older one's place in the cache.
        std::fs::write(root.join(tree), "a larger tree").unwrap();
        overrides::write_lists(&root.join("overrides")).unwrap();
        let f = fetcher(&server, &cache, BIG);
        assert_eq!(f.get(tree).unwrap(), b"a larger tree");
        assert_eq!(std::fs::read(home.join(tree)).unwrap(), b"a larger tree");
        // Bytes that are not the list's, as long as they and not: refused, and not kept.
        for wrong in ["a larger tref", "a tree"] {
            std::fs::write(root.join(tree), wrong).unwrap();
            let other = scratch("over-wrong");
            let f = fetcher(&server, &other, BIG);
            assert!(f.get(tree).unwrap_err().contains("damaged"), "{wrong}");
            assert!(!f.home().join(tree).exists() && f.get(rule).is_ok(), "{wrong}");
        }
        // The address gone: the cache serves.
        server.stop();
        let f = fetcher(&server, &cache, BIG);
        assert_eq!(f.get(tree).unwrap(), b"a larger tree");
        // A list that names a file outside its part is refused whole.
        let server = Server::start();
        let sum = overrides::checksum(b"()");
        let bad = format!("{}../x.ron\t2\t{sum:016x}\n", overrides::list_text(&[]));
        server.put(&lists[2], &[Reply::Body(bad.into_bytes())]);
        let (f, home) = {
            let f = fetcher(&server, &scratch("over-out"), BIG);
            let home = f.home();
            (f, home)
        };
        beside(f);
        assert!(overrides_files(&home).unwrap_err().contains("overrides/ours/files.txt"));
        assert!(!home.join(&lists[2]).exists());
        assert_eq!(server.log.lock().unwrap().hits.values().sum::<usize>(), 3, "the three lists and nothing else");
        for d in [base, bare, cache] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The made-up country with the mill, seated as `seat` says, and beside it a grove of one listed palm: a folder to be served.
    fn mill_and_grove(name: &str, seat: &str) -> PathBuf {
        use crate::landmarks::tests::{country_with_mill, latlon};
        let set = country_with_mill(name, [150.0, 90.0], seat, &[]);
        let at = |x: f64, z: f64| latlon([x, z]).map(|v| format!("{v:.9}"));
        let corner = |x: f64, z: f64| format!("({})", at(x, z).join(", "));
        let ring = [corner(-90.0, -90.0), corner(90.0, -90.0), corner(90.0, 60.0), corner(-90.0, 60.0)].join(", ");
        let place = format!("(drawn_from: \"a test\", trees: [(label: \"a grove\", list: \"grove.tsv\", outline: [{ring}])])");
        let list = format!("lat\tlon\theight\tkind\n{}\t7\tpalm\n", at(20.0, 40.0).join("\t"));
        crate::region_trees::tests::put(&set, &[("open/grove.ron", place), ("open/grove.tsv", list)]);
        let base = scratch(&format!("{name}-base"));
        std::fs::rename(&set, base.join(FOLDER)).unwrap();
        base
    }

    /// A brick waits for the list of trees that reaches it, and asks for it and for its landmark's model at once: both
    /// clocks run from the first time (`overrides::PATIENCE`), not one after the other.
    #[test]
    fn a_brick_asks_for_its_list_and_its_model_together() {
        use crate::world_folders::Folders;
        let base = mill_and_grove("grove-served", "Ground");
        let (c, five) = (crate::made::cell(), crate::made::cell().parent(5));
        let server = Server::serving(Some(base.clone()));
        let late = ["overrides/open/grove.tsv", "overrides/open/models/mill.glb"];
        late.iter().for_each(|l| server.put(l, &[Reply::Status(503)]));
        let f = fetcher(&server, &scratch("grove-cache"), BIG);
        let home = f.home();
        beside(f);
        let two = Folders::read(&home, five).unwrap();
        for _ in 0..2 {
            let e = two.brick(c).err().expect("joined without them");
            assert!(late.iter().all(|l| e.contains(l)), "{e}");
        }
        server.routes.lock().unwrap().clear();
        let s = two.brick(c).unwrap().unwrap();
        assert_eq!(s.trees.iter().filter(|t| t.kind == 8).count(), 1);
        let _ = std::fs::remove_dir_all(base);
    }

    /// The same with the mill seen from far. The ground from far waits for the model alone, and not for the list, which says
    /// nothing of it; the brick waits for what is still out. Then the listed tree and the mill stand, near and from far.
    #[test]
    fn what_is_seen_from_far_does_not_wait_for_a_list_of_trees() {
        let base = mill_and_grove("grove-far", "Ground, shown: Always");
        let c = crate::made::cell();
        let server = Server::serving(Some(base.clone()));
        let late = ["overrides/open/grove.tsv", "overrides/open/models/mill.glb"];
        late.iter().for_each(|l| server.put(l, &[Reply::Status(503)]));
        let f = fetcher(&server, &scratch("grove-far-cache"), BIG);
        let home = f.home();
        beside(f);
        let b = crate::brick_pictures::Pictures::open_uncached(&home).unwrap();
        assert!(b.distant_in(c, &None, None).is_ok());
        let e = b.carries(c).unwrap_err();
        assert!(e.contains(late[1]) && !e.contains(late[0]), "{e}");
        let e = b.full(c).err().expect("joined without them");
        assert!(late.iter().all(|l| e.contains(l)), "{e}");
        // (the model comes, the list does not yet)
        server.routes.lock().unwrap().remove(&format!("/{FOLDER}/{}", late[1])).expect("its route");
        assert!(b.carries(c).unwrap() != 0 && b.carried(c).unwrap().unwrap().parts.len() == 1);
        let e = b.full(c).err().expect("joined without its list");
        assert!(e.contains(late[0]) && !e.contains(late[1]), "{e}");
        server.routes.lock().unwrap().clear();
        let full = b.full(c).unwrap();
        assert_eq!((full.scene.trees.iter().filter(|t| t.kind == 8).count(), full.landmarks.len()), (1, 1));
        assert_eq!(b.carried(c).unwrap().unwrap().parts.len(), 1);
        let _ = std::fs::remove_dir_all(base);
    }

    /// A brick waits for what stands in it as for a part of its own: while the address does not give a place's file, or
    /// its model, it is not joined, and what the landmark stands for is not drawn in the meantime. With an address
    /// that is not there at all the set is read from its cache, and the brick is there without the landmark.
    #[test]
    fn a_brick_waits_for_its_landmark() {
        use crate::landmarks::tests::{building, country_with_mill};
        use crate::world_folders::Folders;
        let set = country_with_mill("mill-served", [150.0, 90.0], "Ground", &[building([150.0, 90.0])]);
        let base = scratch("mill-base");
        std::fs::rename(&set, base.join(FOLDER)).unwrap();
        let (c, five) = (crate::made::cell(), crate::made::cell().parent(5));
        for late in ["overrides/open/mill.ron", "overrides/open/models/mill.glb"] {
            let server = Server::serving(Some(base.clone()));
            server.put(late, &[Reply::Status(503)]);
            let f = fetcher(&server, &scratch(&format!("mill-{}", late.len())), BIG);
            let home = f.home();
            beside(f);
            let two = Folders::read(&home, five).unwrap();
            for _ in 0..2 {
                let e = two.brick(c).err().expect("joined without it");
                assert!(e.contains(late) && e.contains("503"), "{e}");
            }
            server.routes.lock().unwrap().clear();
            assert!(two.brick(c).unwrap().is_some());
            assert_eq!(two.landmarks().unwrap().near(c).unwrap().len(), 1, "{late}");
        }
        // The ground from far does not wait: it is there without what is to be seen in it, which comes with the model.
        let far = country_with_mill("mill-served-far", [150.0, 90.0], "Ground, shown: Always", &[]);
        let late = scratch("mill-far-base");
        std::fs::rename(&far, late.join(FOLDER)).unwrap();
        let server = Server::serving(Some(late.clone()));
        server.put("overrides/open/models/mill.glb", &[Reply::Status(503)]);
        let f = fetcher(&server, &scratch("mill-far"), BIG);
        let home = f.home();
        beside(f);
        let b = crate::brick_pictures::Pictures::open_uncached(&home).unwrap();
        assert!(b.distant_in(c, &None, None).is_ok());
        assert!(b.carries(c).unwrap_err().contains("503") && b.carried(c).is_err());
        server.routes.lock().unwrap().clear();
        assert!(b.carries(c).unwrap() != 0 && b.carried(c).unwrap().unwrap().parts.len() == 1);
        let _ = std::fs::remove_dir_all(late);
        // The bricks in the cache, the overrides not, and nobody answers.
        let mut server = Server::serving(Some(base.clone()));
        let cache = scratch("mill-cache");
        let bare = fetcher(&server, &cache, BIG);
        let home = bare.home();
        beside(bare);
        for rel in files(&base.join(FOLDER)).iter().filter(|f| !f.starts_with("overrides/")) {
            crate::world_store::read_object(&home, rel).unwrap();
        }
        server.stop();
        // (another folder, as a set's overrides are read once a run)
        let other = scratch("mill-offline");
        copy(&cache, &other);
        let gone = fetcher(&server, &other, BIG);
        let home = gone.home();
        beside(gone);
        let two = Folders::read(&home, five).unwrap();
        assert!(two.brick(c).unwrap().is_some() && two.landmarks().unwrap().told.is_empty());
        let _ = std::fs::remove_dir_all(base);
    }

    /// A places' file that an address gives late: its look comes with it, and what was drawn meanwhile is drawn anew.
    #[test]
    fn a_late_answer_moves_the_look() {
        use crate::area_look::tests::{entry, square, text};
        use crate::overrides;
        let set = crate::landmarks::tests::country_with_mill("look-served", [150.0, 90.0], "Ground", &[]);
        let hill = text(&[entry("a hill", "\"rock\": \"B9B4A8\"", 40.0, &square([0.0; 2], 100.0))]);
        std::fs::create_dir_all(set.join("overrides/ours")).unwrap();
        std::fs::write(set.join("overrides/ours/hill.ron"), hill).unwrap();
        m7_scene::overrides::write_lists(&set.join("overrides")).unwrap();
        let base = scratch("look-base");
        std::fs::rename(&set, base.join(FOLDER)).unwrap();
        let server = Server::serving(Some(base.clone()));
        server.put("overrides/ours/hill.ron", &[Reply::Status(503)]);
        let f = fetcher(&server, &scratch("look-late"), BIG);
        let home = f.home();
        beside(f);
        assert_eq!(overrides::of(&home).look.stamp(), 0);
        let before = overrides::generation();
        assert!(overrides::places(&home).is_err());
        assert_eq!(overrides::of(&home).look.stamp(), 0);
        server.routes.lock().unwrap().clear();
        assert_eq!(overrides::places(&home).unwrap().files.len(), 2);
        assert!(overrides::of(&home).look.stamp() != 0 && overrides::generation() > before);
        let _ = std::fs::remove_dir_all(base);
    }

    fn copy(from: &std::path::Path, to: &std::path::Path) {
        for f in files(from) {
            std::fs::create_dir_all(to.join(&f).parent().unwrap()).unwrap();
            std::fs::copy(from.join(&f), to.join(&f)).unwrap();
        }
    }

    /// The repository's own folder (models, places' files, lists of trees, sheets) goes into a set, passes
    /// its check, and comes out of a zip and of an address with every file as it is.
    #[test]
    fn our_own_overrides_come_through_every_way() {
        use crate::world_store::{overrides_files, read_override};
        let base = scratch("over-ours");
        let root = base.join(FOLDER);
        crate::world_folders::made_up(&root);
        let ours = crate::overrides::tests::assets().join("overrides");
        m7_scene::overrides::put(&ours, &root).unwrap();
        crate::world_folders::check_whole(&root).unwrap();
        let pack = base.join("pack.zip");
        m7_scene::brick_zip::pack(&root, &pack).unwrap();
        let server = Server::serving(Some(base.clone()));
        let cache = scratch("over-ours-cache");
        let f = fetcher(&server, &cache, BIG);
        let home = f.home();
        beside(f);
        let names = |set: &std::path::Path| overrides_files(set).unwrap().into_iter().map(|f| (f.0, f.1.path)).collect::<Vec<_>>();
        let all = names(ours.parent().unwrap());
        for ending in [".glb", ".ron", ".tsv", ".json"] {
            assert!(all.iter().any(|f| f.1.ends_with(ending)), "no {ending} among {all:?}");
        }
        for set in [&root, &pack, &home] {
            assert_eq!(names(set), all, "{}", set.display());
            for (part, file) in overrides_files(set).unwrap() {
                let want = std::fs::read(ours.join(part.name()).join(&file.path)).unwrap();
                assert!(read_override(set, part, &file).unwrap() == want, "{}: {}", set.display(), file.path);
            }
        }
        for d in [base, cache] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    fn fetcher(server: &Server, cache: &std::path::Path, limit: u64) -> Fetcher {
        let mut f = Fetcher::new(
            Source::Http(format!("{}/{FOLDER}", server.base)),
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

    /// A scene brick's object (only its name and its checksum are read here) and its name.
    fn brick(tag: &str) -> (String, Vec<u8>) {
        let mut o = m7_osm_format::Object::new(m7_osm_format::Kind::Map, Cell::from_token("1317274").unwrap());
        o.put(b"TEST", tag.as_bytes().to_vec());
        let b = o.to_bytes();
        (o.path(&b), b)
    }

    #[test]
    fn another_version_is_refused_up_front() {
        let v = FOLDER.to_string();
        for g in [
            "https://b.example/v9",
            "https://b.example/v11",
            "https://b.example/v9/",
            "/some/folder/v9",
            "/some/folder/v9/",
            #[cfg(windows)]
            "C:\\some\\folder\\v9",
        ] {
            let e = wrong_version(g).unwrap_or_else(|| panic!("{g} taken"));
            assert!(
                (e.contains("v9/") || e.contains("v11/")) && e.contains(&format!("this build reads {v}/")),
                "{e}"
            );
        }
        for g in [
            format!("https://b.example/{v}"),
            "https://b.example".into(),
            "https://b.example/world/".into(),
        ] {
            assert_eq!(wrong_version(&g), None, "{g}");
        }
        let old = scratch("version-old");
        std::fs::create_dir_all(old.join("v9").join("5")).unwrap();
        let e = wrong_version(old.to_str().unwrap()).expect("a folder of v9 only");
        assert!(e.contains("v9/") && e.contains(&format!("no {v}/")), "{e}");
        // (as beside the game: a pack from before the two folders had an index each)
        std::fs::create_dir_all(old.join("v11")).unwrap();
        std::fs::write(old.join("v11").join("index.m7i"), index()).unwrap();
        let e = no_bricks(vec![old.join("none"), old.clone()], "no bricks");
        assert!(e.contains("v11/, v9/") && e.contains(&format!("no {v}/")), "{e}");
        assert_eq!(no_bricks(vec![old.join("none")], "no bricks"), "no bricks");
        indexes_in(&old.join(&v));
        assert_eq!(
            wrong_version(old.to_str().unwrap()),
            None,
            "both versions: ours is read"
        );
        let bricks = scratch("version-bricks");
        std::fs::create_dir_all(bricks.join("5")).unwrap();
        let e = wrong_version(bricks.to_str().unwrap()).expect("an older version's folder of another name");
        assert!(e.contains("older format"), "{e}");
        std::fs::remove_dir(bricks.join("5")).unwrap();
        std::fs::write(bricks.join("index.m7i"), index()).unwrap();
        assert!(wrong_version(bricks.to_str().unwrap()).is_some_and(|e| e.contains("older format")));
        indexes_in(&bricks);
        assert_eq!(wrong_version(bricks.to_str().unwrap()), None);
        let _ = std::fs::remove_dir_all(old);
        let _ = std::fs::remove_dir_all(bricks);
    }

    /// The bricks' own way over the network: a cut index is tried again; index and list are
    /// asked once a run; with the server off the cache answers, says it may be out of date,
    /// and the lists after the index do not wait; the index alone is not a world at hand.
    #[test]
    fn the_bricks_index_and_lists_offline() {
        type List = m7_scene::object::List<m7_osm_format::Kind>;
        let five = Cell::of_latlon(45.885, 10.842, 5);
        let (index, list, rel) = (index(), List::default().to_bytes(), List::path(five));
        let mut server = Server::start();
        let route = |rel: &str, r: &[Reply]| server.routes.lock().unwrap().insert(format!("/{FOLDER}/{rel}"), r.iter().cloned().collect());
        route(INDEX, &[Reply::Cut(index.clone()), Reply::Body(index.clone())]);
        route(&rel, &[Reply::Body(list.clone())]);
        let cache = scratch("bricks-offline");
        let open = |server: &Server, wait: u64| {
            let mut f = Fetcher::new(Source::Http(format!("{}/{FOLDER}", server.base)), cache.clone(), BIG);
            f.waits = vec![std::time::Duration::from_millis(wait); 2];
            f
        };
        let f = open(&server, 0);
        assert_eq!(f.get(INDEX).unwrap(), index);
        assert_eq!(f.get(&rel).unwrap(), list);
        assert!(!f.out_of_date());
        let asked = || server.log.lock().unwrap().hits.values().sum::<usize>();
        let n = asked();
        assert!(f.get(INDEX).is_ok() && f.get(&rel).is_ok() && asked() == n, "asked once a run");
        server.stop();
        let f = open(&server, 200);
        assert_eq!(f.get(INDEX).unwrap(), index);
        assert!(f.out_of_date());
        let t0 = std::time::Instant::now();
        assert_eq!(f.get(&rel).unwrap(), list);
        assert!(t0.elapsed().as_millis() < 200, "the list waited out its tries");
        let _ = std::fs::remove_dir_all(cache);
    }

    /// What a player's game reads with nothing given: the bucket compiled in, in the scene
    /// bricks' folder, cached beside an older version's folder, which stays as it is; an older
    /// version is refused, by address and by folder.
    #[test]
    fn the_default_source_is_the_bucket_s_scene_bricks() {
        let source = choose_source(None, None, LIST).expect("the bucket of packaging/world.txt");
        let Source::Http(address) = &source else { panic!("{source:?}") };
        assert!(address.starts_with("https://") && address.ends_with("/v12"), "{address}");
        let cache = scratch("default-cache");
        let old = cache.join("v11");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("index.m7i"), b"kept").unwrap();
        let f = Fetcher::new(source.clone(), cache.clone(), 1);
        assert_eq!(f.home(), cache.join("v12"));
        assert_eq!(std::fs::read(old.join("index.m7i")).unwrap(), b"kept");
        let base = address.trim_end_matches("/v12");
        for g in [format!("{base}/v11"), old.to_string_lossy().to_string(), cache.to_string_lossy().to_string()] {
            assert!(wrong_version(&g).is_some_and(|e| e.contains("v11/") && e.contains("this build reads v12/")), "{g}");
        }
        let _ = std::fs::remove_dir_all(cache);
    }

    #[test]
    fn the_source_is_m7_world_then_the_list() {
        let v = FOLDER.to_string();
        let list = "# comment\nbase = https://bucket.example/world/\n";
        // A baked world beside the game (its version folder) comes before the bucket, after
        // `--baked-url` and `M7_WORLD`.
        let local = Some(PathBuf::from("assets/world").join(&v));
        assert_eq!(
            choose_source(None, local.clone(), list),
            Some(Source::Folder(PathBuf::from("assets/world").join(&v)))
        );
        // A bucket's base: read in its version folder; a version folder: as given.
        assert_eq!(
            choose_source(Some("http://127.0.0.1:8000"), local, list),
            Some(Source::Http(format!("http://127.0.0.1:8000/{v}")))
        );
        assert_eq!(
            choose_source(None, None, list),
            Some(Source::Http(format!("https://bucket.example/world/{v}")))
        );
        assert_eq!(
            choose_source(Some("https://b.example/v9/"), None, list),
            Some(Source::Http("https://b.example/v9".into()))
        );
        assert_eq!(
            choose_source(Some(&format!("https://b.example/{v}")), None, list),
            Some(Source::Http(format!("https://b.example/{v}")))
        );
        // A folder: as given when it holds the bricks or is named as a version
        // folder, else its version folder.
        assert_eq!(
            choose_source(Some("/some/folder"), None, list),
            Some(Source::Folder(PathBuf::from("/some/folder").join(&v)))
        );
        assert_eq!(
            choose_source(Some("/some/folder/v9"), None, list),
            Some(Source::Folder(PathBuf::from("/some/folder/v9")))
        );
        let holds = scratch("source-holds-index");
        indexes_in(&holds);
        assert_eq!(
            choose_source(Some(holds.to_str().unwrap()), None, list),
            Some(Source::Folder(holds.clone()))
        );
        assert_eq!(
            choose_source(Some(""), None, list),
            Some(Source::Http(format!("https://bucket.example/world/{v}")))
        );
        assert_eq!(
            choose_source(None, None, "# no base yet\n# base = https://x\n"),
            None
        );
        let _ = std::fs::remove_dir_all(holds);
    }

    /// The scene bricks in `assets/world`: found by their indexes in `v12`; an older format's
    /// folder beside them, or one without the two, is passed over.
    #[test]
    fn the_bricks_beside_the_game_are_found() {
        let dir = std::env::temp_dir().join(format!("m7-beside-{}", std::process::id()));
        let (none, bricks, both) = (dir.join("none"), dir.join("bricks"), dir.join("both"));
        for d in [none.join(FOLDER), bricks.join("v11"), both.join("v11"), both.join("v9").join("5")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(both.join("v11").join("index.m7i"), index()).unwrap();
        for d in [&bricks, &both] {
            indexes_in(&d.join(FOLDER));
        }
        assert_eq!(baked_in(vec![none.clone()]), None, "a folder with no index");
        assert_eq!(baked_in(vec![none, bricks.clone()]), Some(bricks.join(FOLDER)));
        assert_eq!(baked_in(vec![both.clone()]), Some(both.join(FOLDER)));
        std::fs::remove_dir_all(dir).ok();
    }

    /// The globe's two sides: the run's own source is the one of its side; the other is the
    /// baked world beside the game, if there is one, or the bucket.
    #[test]
    fn the_two_sides() {
        let list = "base = https://bucket.example/world/\n";
        let bucket = Source::Http(format!("https://bucket.example/world/{FOLDER}"));
        let (mine, zip) = (Source::Folder("/mine/v12".into()), Source::Zip("/mine/bricks.zip".into()));
        let address = Source::Http("https://b.example/v12".into());
        let beside = Some(PathBuf::from("assets/world/v12"));
        for own in [mine, zip] {
            assert_eq!(side_of(Some(&own)), Side::Local);
            assert_eq!(source_of_side(Side::Local, Some(own.clone()), beside.clone(), list), Some(own.clone()));
            assert_eq!(source_of_side(Side::Online, Some(own), beside.clone(), list), Some(bucket.clone()));
        }
        assert_eq!(side_of(Some(&address)), Side::Online);
        assert_eq!(source_of_side(Side::Online, Some(address.clone()), beside.clone(), list), Some(address.clone()));
        assert_eq!(source_of_side(Side::Local, Some(address.clone()), beside.clone(), list), beside.map(Source::Folder));
        assert_eq!(source_of_side(Side::Local, Some(address), None, list), None, "no bricks on this machine");
    }

    /// With no address given, the run's own source is this machine's bricks or none, never
    /// the online ones.
    #[test]
    fn a_run_s_own_source_is_this_machine() {
        assert_eq!(own_source(None, None), None);
        assert_eq!(side_of(None), Side::Local);
        assert_eq!(own_source(None, Some("/x/v12".into())), Some(Source::Folder("/x/v12".into())));
        assert_eq!(own_source(Some("http://b.example"), None), Some(Source::Http("http://b.example/v12".into())));
    }

    /// A download read beside the run's own source is known by its cache's folder: a world
    /// open there is fetched from its own address, and no other folder is.
    #[test]
    fn a_download_beside_the_run_s_own_is_known_by_its_folder() {
        let server = Server::start();
        let cache = scratch("beside");
        let f = fetcher(&server, &cache, u64::MAX);
        let home = f.home();
        assert!(fetched_at(&home).is_none() && !is_fetched(&home));
        let (name, bytes) = brick("beside");
        server.put(&name, &[Reply::Body(bytes.clone())]);
        super::beside(f);
        assert_eq!(download_at(&home), Some(false));
        assert_eq!(crate::world_store::read_object(&home, &name).unwrap(), bytes);
        assert_eq!(server.hits(&name), 1);
        assert!(!is_fetched(&cache.join("another")));
        let _ = std::fs::remove_dir_all(cache);
    }

    #[test]
    fn a_clean_start_downloads_checks_and_caches() {
        let s = Server::start();
        let cache = scratch("clean");
        let (t, tb) = brick("a");
        let (m, mb) = brick("b");
        s.put(&t, &[Reply::Body(tb.clone())]);
        s.put(&m, &[Reply::Body(mb.clone())]);
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(f.get(&m).unwrap(), mb);
        assert_eq!(std::fs::read(cache.join(FOLDER).join(&t)).unwrap(), tb);
        let mut both = vec![format!("{FOLDER}/{t}"), format!("{FOLDER}/{m}")];
        both.sort();
        assert_eq!(files(&cache), both, "nothing but the objects (no .part left)");
        // Asked again, in this run and the next: from the cache, the network not asked.
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(fetcher(&s, &cache, BIG).get(&m).unwrap(), mb);
        assert_eq!((s.hits(&t), s.hits(&m)), (1, 1));
    }

    #[test]
    fn with_the_server_off_the_cache_serves() {
        let mut s = Server::start();
        let cache = scratch("off");
        let (t, tb) = brick("a");
        let (m, mb) = brick("b");
        let db = index();
        s.put(&t, &[Reply::Body(tb.clone())]);
        s.put(INDEX, &[Reply::Body(db.clone())]);
        s.put(&m, &[Reply::Body(mb)]);
        let f = fetcher(&s, &cache, BIG);
        f.get(&t).unwrap();
        f.get(INDEX).unwrap();
        assert!(!f.out_of_date());
        s.stop();
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(f.get(INDEX).unwrap(), db, "the index from the cache");
        assert!(f.out_of_date(), "and said to be maybe out of date");
        assert!(f.get(&m).is_err(), "not cached and no network");
        // No cache at all and no network: an error, nothing written.
        let empty = scratch("off-empty");
        assert!(fetcher(&s, &empty, BIG).get(INDEX).is_err());
        assert!(files(&empty).is_empty());
    }

    #[test]
    fn a_cut_transfer_is_tried_again_and_never_cached() {
        let s = Server::start();
        let cache = scratch("cut");
        let (t, tb) = brick("a");
        let (m, mb) = brick("b");
        s.put(&t, &[Reply::Cut(tb.clone()), Reply::Body(tb.clone())]);
        s.put(&m, &[Reply::Cut(mb)]);
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(s.hits(&t), 2);
        let e = f.get(&m).unwrap_err();
        assert_eq!(s.hits(&m), 3, "three tries: {e}");
        assert_eq!(files(&cache), vec![format!("{FOLDER}/{t}")]);
        // Failed, then asked again: tried again.
        assert!(f.get(&m).is_err());
        assert_eq!(s.hits(&m), 6);
    }

    #[test]
    fn another_object_s_bytes_are_refused_and_not_cached() {
        let s = Server::start();
        let cache = scratch("sum");
        let (m, _) = brick("a");
        let (_, other) = brick("b");
        s.put(&m, &[Reply::Body(other)]);
        let e = fetcher(&s, &cache, BIG).get(&m).unwrap_err();
        assert!(e.contains("not the object named"), "{e}");
        assert!(files(&cache).is_empty());
    }

    #[test]
    fn a_missing_object_fails_at_once() {
        let s = Server::start();
        let cache = scratch("404");
        let (t, _) = brick("a");
        let (m, _) = brick("b");
        s.put(&m, &[Reply::Status(403)]);
        let f = fetcher(&s, &cache, BIG);
        let e = f.get(&t).unwrap_err();
        assert!(e.contains("404"), "{e}");
        assert_eq!(s.hits(&t), 1, "a listed object that is not there is not tried again");
        assert!(f.get(&m).unwrap_err().contains("403"));
        assert_eq!(s.hits(&m), 1);
        // A name that is not an object's is not asked for.
        assert!(f.get("osm/11/../../secret").is_err());
        assert!(files(&cache).is_empty());
    }

    #[test]
    fn the_cache_keeps_under_its_limit_and_spares_what_is_in_use() {
        let s = Server::start();
        let cache = scratch("limit");
        let objs: Vec<(String, Vec<u8>)> = (0..6).map(|k| brick(&format!("{k}{}", "x".repeat(1000)))).collect();
        for (rel, b) in &objs {
            s.put(rel, &[Reply::Body(b.clone())]);
        }
        let size = objs.iter().map(|o| o.1.len()).max().unwrap() as u64;
        // A first run fetches 0..4; then they are made old, 0 the oldest.
        let f = fetcher(&s, &cache, BIG);
        for (rel, _) in &objs[..4] {
            f.get(rel).unwrap();
        }
        let day = std::time::Duration::from_secs(86_400);
        for (k, (rel, _)) in objs[..4].iter().enumerate() {
            let file = std::fs::File::options().append(true).open(cache.join(FOLDER).join(rel)).unwrap();
            file.set_modified(std::time::SystemTime::now() - day * (10 - k as u32)).unwrap();
        }
        // The next run, with room for three: it uses 0 from the cache, then fetches 4 and 5.
        let f = fetcher(&s, &cache, 3 * size + size / 2);
        f.get(&objs[0].0).unwrap();
        f.get(&objs[4].0).unwrap();
        f.get(&objs[5].0).unwrap();
        let have = files(&cache);
        let kept = |k: usize| have.contains(&format!("{FOLDER}/{}", objs[k].0));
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
        let objs: Vec<(String, Vec<u8>)> = (0..400).map(|k| brick(&format!("{k}{}", "y".repeat(2000)))).collect();
        for (rel, b) in &objs {
            let p = root.join(FOLDER).join(rel);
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

    /// Of twelve objects asked for at once, at most four are being downloaded at any time,
    /// each from its request to the last byte of its body.
    #[test]
    fn downloads_at_once_are_at_most_four() {
        let s = Server::start();
        let cache = scratch("many");
        let objs: Vec<(String, Vec<u8>)> = (0..12).map(|k| brick(&k.to_string())).collect();
        for (rel, b) in &objs {
            s.put(rel, &[Reply::Body(b.clone())]);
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
    fn a_folder_source_reads_its_folder_as_it_is() {
        let root = scratch("folder");
        let (t, tb) = brick("a");
        let (m, mb) = brick("b");
        for (rel, b) in [(&t, &tb), (&m, &mb)] {
            let p = root.join(FOLDER).join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        }
        let cache = scratch("folder-cache");
        let f = Fetcher::new(Source::Folder(root.join(FOLDER)), cache.clone(), BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(f.get(&m).unwrap(), mb);
        assert!(files(&cache).is_empty(), "a folder is not copied into the cache");
        let (missing, _) = brick("c");
        assert!(f.get(&missing).is_err());
        assert!(f.get("osm/11/../secret").is_err(), "only objects' names");
        // A folder is the bake's, checked when it was written (`world_bricks`): it is read
        // as it is, not checked again on every read.
        let mut bad = mb.clone();
        bad[10] ^= 1;
        std::fs::write(root.join(FOLDER).join(&m), &bad).unwrap();
        assert_eq!(f.get(&m).unwrap(), bad);
    }

    /// Every object of a folder of baked bricks,
    /// fetched over HTTP from a local server into an empty cache, then again with the server
    /// off. Reports the times. Slow:
    /// `M7_WORLD_BAKED=DIR cargo test --release -p m7-app world_fetch::tests::a_baked_world -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_baked_world_comes_through_whole() {
        let Some(dir) = std::env::var_os("M7_WORLD_BAKED").map(PathBuf::from) else {
            eprintln!("M7_WORLD_BAKED not set: skipped");
            return;
        };
        // (the folder's objects, lists and index: its licence files are not asked for)
        let objects: Vec<String> = files(&dir.join(FOLDER)).into_iter().filter(|rel| OfTwo::of(rel).is_some() || m7_scene::metadata::cell_of(rel).is_some()).collect();
        assert!(!objects.is_empty());
        let mut s = Server::serving(Some(dir.clone()));
        let cache = scratch("baked");
        let f = fetcher(&s, &cache, BIG);
        let t0 = std::time::Instant::now();
        let bytes: u64 = std::thread::scope(|sc| {
            let chunks: Vec<&[String]> = objects.chunks(objects.len().div_ceil(8)).collect();
            let hs: Vec<_> = chunks
                .into_iter()
                .map(|part| sc.spawn(|| part.iter().map(|rel| f.get(rel).unwrap_or_else(|e| panic!("{e}")).len() as u64).sum::<u64>()))
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).sum()
        });
        let t_get = t0.elapsed().as_secs_f64();
        assert_eq!(files(&cache.join(FOLDER)), objects, "every object cached, nothing else");
        for rel in &objects {
            assert!(std::fs::read(cache.join(FOLDER).join(rel)).unwrap() == std::fs::read(dir.join(FOLDER).join(rel)).unwrap(), "{rel}");
        }
        s.stop();
        let t1 = std::time::Instant::now();
        let f = fetcher(&s, &cache, BIG);
        for rel in &objects {
            f.get(rel).unwrap();
        }
        let t_cached = t1.elapsed().as_secs_f64();
        assert!(f.out_of_date(), "the index and the lists from the cache, the server off");
        eprintln!("{} objects, {:.1} MB: fetched and checked in {t_get:.1} s over a local server (8 callers, {DOWNLOADS} at once); read again from the cache with the server off in {t_cached:.1} s", objects.len(), bytes as f64 / 1e6);
    }
}

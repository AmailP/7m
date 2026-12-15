//! The orthophoto measurements of a bake, and their cache (`measurements/<scene>.txt` in this
//! crate, kept in the repository).
//!
//! The bake reads the regional orthophoto (`data/<scene>/ortho`, never shipped: no stated
//! licence, and the map service may change or go) only through [`Ortho`]'s measurements:
//! the asphalt extent across a road at a cross-section, a cover cell's colour class, the
//! bare-or-green test of a river-bed cell, the road-colour test at a terrace riser, the
//! vegetation test of a grove cell, and the painted-or-kerbed test of a junction island.
//! With the tiles, each is measured on them and recorded; `--write-ortho-cache` writes what
//! was recorded to the cache, and a plain bake checks it against the cache (reporting how
//! many values differ, so a change of the service's imagery is noticed). Without the tiles
//! (or with `--no-ortho`) each is read from the cache, and the bake is the same to the byte.
//!
//! The cache holds measurements only, never pixels: per road cross-section two integers
//! (the asphalt's last 0.2 m step left and right of the centre line), per cover cell of 4 m
//! one of 21 colour classes of its mean colour, and per probe point or island one yes / no.
//! None of it can be turned back into the imagery.
//!
//! Keys are the measurement's place in the scene frame in millimetres (and, for a
//! cross-section, the normal's direction in 1/100 degree), so the bake that wrote the cache
//! finds every value again exactly. A region bake (`region`) measures partly elsewhere (its
//! links and streets start at the box's edge, its cover cells may sit 2 m off the full
//! scene's) and on fewer tiles, so `--write-ortho-cache` with `--region` writes a section of
//! its own holding what differs from the full scene's section. `--ortho-cache-nearest` lets
//! a bake without the tiles take a value missing from the cache (after the roads or the
//! terrain grid moved, or for a region box without its own section) from the nearest cached
//! measurement of its kind within 3 m, else as if the photo did not cover the place (the
//! report says how many); without it a missing value fails the bake, naming it.

use super::input::{Manifest, OrthoTiles};
use super::line::P2;
use super::measure;
use crate::geo::LocalFrame;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Format version of the cache file.
pub const FORMAT: u32 = 1;
/// The imagery the measurements were taken on.
pub const IMAGERY: &str = "Ortofoto AGEA 2019, 20 cm, via the Sicilian regional map service";

/// Where a bake's orthophoto measurements come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// From the tiles if they are there (checked against the cache if there is one), else
    /// from the cache.
    #[default]
    Auto,
    /// From the tiles (required), then written to the cache.
    Write,
    /// From the cache, tiles or not (`--no-ortho`).
    CacheOnly,
}

/// The cache's options for a bake.
#[derive(Clone, Debug, Default)]
pub struct CacheOptions {
    pub mode: Mode,
    /// Without the tiles, a value missing from the cache is taken from the nearest cached
    /// measurement of its kind within 3 m, or with none there as if the photo did not cover
    /// the place (else the bake fails, naming it).
    pub nearest: bool,
    /// This cache file instead of [`default_path`].
    pub path: Option<PathBuf>,
}

/// The scene's cache file in this crate's source folder.
pub fn default_path(scene: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("measurements").join(format!("{scene}.txt"))
}

// ---------------------------------------------------------------------------------------
// Keys and values
// ---------------------------------------------------------------------------------------

/// Kinds of point measurement (their letter in the file).
const WIDTH: u8 = b'w';
const BED: u8 = b'b';
const RISER: u8 = b'r';
const GROVE: u8 = b'v';
const ISLAND: u8 = b'i';

/// A point measurement's key: kind, place [mm], and `a`: the normal's direction [1/100
/// degree] of a cross-section, the number of probe points of a riser or an island.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    kind: u8,
    x: i64,
    z: i64,
    a: i64,
}

fn mm(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}

impl Key {
    fn at(kind: u8, p: P2, a: i64) -> Key {
        Key { kind, x: mm(p[0]), z: mm(p[1]), a }
    }

    fn describe(&self) -> String {
        let (x, z) = (self.x as f64 / 1000.0, self.z as f64 / 1000.0);
        match self.kind {
            WIDTH => format!("asphalt width at x {x:.3}, z {z:.3} (normal {:.2} deg)", self.a as f64 / 100.0),
            BED => format!("river-bed test at x {x:.3}, z {z:.3}"),
            RISER => format!("terrace riser test at x {x:.3}, z {z:.3}"),
            GROVE => format!("grove vegetation test at x {x:.3}, z {z:.3}"),
            _ => format!("junction island at x {x:.3}, z {z:.3} ({} probe points)", self.a),
        }
    }

    fn kind_name(&self) -> &'static str {
        match self.kind {
            WIDTH => "asphalt widths",
            BED => "river-bed tests",
            RISER => "terrace riser tests",
            GROVE => "grove tests",
            _ => "junction islands",
        }
    }
}

/// A measured value: a cross-section's last road steps (`measure::edge_steps`) or none,
/// or a yes / no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Val {
    Steps(i32, i32),
    NoWidth,
    Flag(bool),
}

/// Cover codes are `measure::cover_code` (0..=19, or `COVER_NO_PHOTO`); this one marks a
/// cell not measured (sea, or not this run's).
const UNMEASURED: u8 = 255;

fn code_char(c: u8) -> char {
    match c {
        UNMEASURED => '.',
        measure::COVER_NO_PHOTO => 'z',
        c => (b'a' + c) as char,
    }
}

fn char_code(ch: char) -> Option<u8> {
    match ch {
        '.' => Some(UNMEASURED),
        'z' => Some(measure::COVER_NO_PHOTO),
        'a'..='t' => Some(ch as u8 - b'a'),
        _ => None,
    }
}

/// The cover cells' codes on one lattice: origin (corner) and cell [mm], size, row-major
/// from (x0, z0).
#[derive(Clone, Debug, PartialEq)]
struct CoverCodes {
    x0: i64,
    z0: i64,
    cell: i64,
    nx: usize,
    nz: usize,
    c: Vec<u8>,
}

impl CoverCodes {
    fn new(lat: [f64; 3], n: [usize; 2]) -> CoverCodes {
        CoverCodes { x0: mm(lat[0]), z0: mm(lat[1]), cell: mm(lat[2]), nx: n[0], nz: n[1], c: vec![UNMEASURED; n[0] * n[1]] }
    }

    fn same_lattice(&self, lat: [f64; 3], n: [usize; 2]) -> bool {
        self.x0 == mm(lat[0]) && self.z0 == mm(lat[1]) && self.cell == mm(lat[2]) && self.nx == n[0] && self.nz == n[1]
    }

    /// The code of the cell (i, k) of the lattice `lat` if this grid has that cell (the
    /// same cell size, its cells on the same places) and measured it.
    fn get(&self, lat: [f64; 3], i: usize, k: usize) -> Option<u8> {
        let (x0, z0) = (mm(lat[0]), mm(lat[1]));
        if mm(lat[2]) != self.cell || (x0 - self.x0) % self.cell != 0 || (z0 - self.z0) % self.cell != 0 {
            return None;
        }
        let gi = (x0 - self.x0) / self.cell + i as i64;
        let gk = (z0 - self.z0) / self.cell + k as i64;
        if gi < 0 || gk < 0 || gi >= self.nx as i64 || gk >= self.nz as i64 {
            return None;
        }
        Some(self.c[gk as usize * self.nx + gi as usize]).filter(|&c| c != UNMEASURED)
    }

    /// The nearest measured cell's code to the point (x, z) [m] (within half a cell and
    /// one cell's search around it), for `--ortho-cache-nearest`.
    fn nearest(&self, x: f64, z: f64) -> Option<u8> {
        let c = self.cell as f64 / 1000.0;
        let fi = (x - self.x0 as f64 / 1000.0) / c - 0.5;
        let fk = (z - self.z0 as f64 / 1000.0) / c - 0.5;
        let mut best: Option<(f64, u8)> = None;
        for dk in -1..=2i64 {
            for di in -1..=2i64 {
                let (i, k) = (fi.floor() as i64 + di, fk.floor() as i64 + dk);
                if i < 0 || k < 0 || i >= self.nx as i64 || k >= self.nz as i64 {
                    continue;
                }
                let v = self.c[k as usize * self.nx + i as usize];
                let d = (i as f64 - fi).powi(2) + (k as f64 - fk).powi(2);
                if v != UNMEASURED && d <= 2.25 && best.is_none_or(|b| d < b.0) {
                    best = Some((d, v));
                }
            }
        }
        best.map(|b| b.1)
    }
}

/// One section of the cache: the full scene's (`scene`) or a region bake's (`region X0,Z0,X1,Z1`).
#[derive(Clone, Debug, Default, PartialEq)]
struct Section {
    vals: BTreeMap<Key, Val>,
    cover: Option<CoverCodes>,
}

impl Section {
    /// The nearest cached value of the kind within 3 m of the key's place (a cross-section's
    /// normal within 15 degrees): the measurements lie 2 m apart along the roads, on 2 m
    /// and 4 m lattices that a region bake may shift by half a cell.
    fn nearest(&self, key: Key) -> Option<Val> {
        let r = 3000;
        let lo = Key { kind: key.kind, x: key.x - r, z: i64::MIN, a: i64::MIN };
        let hi = Key { kind: key.kind, x: key.x + r, z: i64::MAX, a: i64::MAX };
        let mut best: Option<(i64, Val)> = None;
        for (k, v) in self.vals.range(lo..=hi) {
            if (k.z - key.z).abs() > r {
                continue;
            }
            if key.kind == WIDTH {
                let da = (k.a - key.a).rem_euclid(36000);
                if da.min(36000 - da) > 1500 {
                    continue;
                }
            }
            let d = (k.x - key.x).pow(2) + (k.z - key.z).pow(2);
            if d <= r * r && best.is_none_or(|b| d < b.0) {
                best = Some((d, *v));
            }
        }
        best.map(|b| b.1)
    }
}

/// The cache file: its sections by name.
#[derive(Clone, Debug, Default, PartialEq)]
struct CacheFile {
    sections: BTreeMap<String, Section>,
}

const SCENE: &str = "scene";

fn region_section(b: [f64; 4]) -> String {
    format!("region {},{},{},{}", b[0], b[1], b[2], b[3])
}

impl CacheFile {
    fn parse(text: &str, what: &str) -> Result<CacheFile, String> {
        let mut out = CacheFile::default();
        let mut format = None;
        let mut cur: Option<String> = None;
        let mut lines = text.lines().enumerate().peekable();
        while let Some((ln, line)) = lines.next() {
            let err = |m: &str| format!("{what}:{}: {m}", ln + 1);
            let line = line.trim_end();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(v) = line.strip_prefix("format ") {
                let v: u32 = v.trim().parse().map_err(|_| err("bad format line"))?;
                if v != FORMAT {
                    return Err(err(&format!("format {v}, this baker reads format {FORMAT}")));
                }
                format = Some(v);
                continue;
            }
            if format.is_none() {
                return Err(err("no 'format' line before the data"));
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                out.sections.entry(name.to_string()).or_default();
                cur = Some(name.to_string());
                continue;
            }
            let sec = out.sections.get_mut(cur.as_deref().ok_or_else(|| err("data before a [section]"))?).unwrap();
            let f: Vec<&str> = line.split(' ').collect();
            let int = |s: &str| s.parse::<i64>().map_err(|_| err(&format!("bad number '{s}'")));
            let flag = |s: &str| match s {
                "0" => Ok(Val::Flag(false)),
                "1" => Ok(Val::Flag(true)),
                _ => Err(err(&format!("bad flag '{s}'"))),
            };
            match f[0] {
                "w" if f.len() == 5 || f.len() == 6 => {
                    let key = Key { kind: WIDTH, x: int(f[1])?, z: int(f[2])?, a: int(f[3])? };
                    let v = if f.len() == 5 && f[4] == "-" { Val::NoWidth } else if f.len() == 6 { Val::Steps(int(f[4])? as i32, int(f[5])? as i32) } else { return Err(err("bad width")) };
                    sec.vals.insert(key, v);
                }
                "b" | "v" if f.len() == 4 => {
                    let kind = f[0].as_bytes()[0];
                    sec.vals.insert(Key { kind, x: int(f[1])?, z: int(f[2])?, a: 0 }, flag(f[3])?);
                }
                "r" | "i" if f.len() == 5 => {
                    let kind = f[0].as_bytes()[0];
                    sec.vals.insert(Key { kind, x: int(f[1])?, z: int(f[2])?, a: int(f[3])? }, flag(f[4])?);
                }
                "cover" if f.len() == 6 => {
                    let (nx, nz) = (int(f[4])? as usize, int(f[5])? as usize);
                    let mut g = CoverCodes { x0: int(f[1])?, z0: int(f[2])?, cell: int(f[3])?, nx, nz, c: Vec::with_capacity(nx * nz) };
                    if g.cell <= 0 {
                        return Err(err("bad cover cell"));
                    }
                    for _ in 0..nz {
                        let Some((rl, row)) = lines.next() else { return Err(err("cover rows missing")) };
                        let rerr = |m: &str| format!("{what}:{}: {m}", rl + 1);
                        let before = g.c.len();
                        let mut n = 0usize;
                        for ch in row.trim_end().chars() {
                            if let Some(d) = ch.to_digit(10) {
                                n = n * 10 + d as usize;
                            } else {
                                let code = char_code(ch).ok_or_else(|| rerr(&format!("bad cover code '{ch}'")))?;
                                g.c.extend(std::iter::repeat_n(code, n.max(1)));
                                n = 0;
                            }
                        }
                        if g.c.len() - before != nx || n != 0 {
                            return Err(rerr(&format!("cover row of {} cells, want {nx}", g.c.len() - before)));
                        }
                    }
                    sec.cover = Some(g);
                }
                _ => return Err(err(&format!("unreadable line '{}'", line.chars().take(40).collect::<String>()))),
            }
        }
        if format.is_none() {
            return Err(format!("{what}: no 'format' line"));
        }
        Ok(out)
    }

    /// The file's text: a header, then the sections (the scene's first) with their values in
    /// key order and the cover grid as run-length rows. Same values, same bytes (but for
    /// the date in the header: `write` keeps the old file when only that would change).
    fn text(&self, scene: &str, date: &str) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        let _ = writeln!(s, "# 7m orthophoto measurement cache: scene {scene}, format {FORMAT}, written {date} (m7-bake --write-ortho-cache).");
        let _ = writeln!(s, "# Imagery measured: {IMAGERY} (ortofoto/ortofoto_2019_20cm_sicilia, 0.4 m tiles).");
        s += "# Measurements only, no pixels (see crates/m7-scene/src/bake/ocache.rs). Places in mm in the scene frame.\n";
        s += "# w X Z A KL KR: asphalt across the road at (X, Z), normal at A/100 deg: last road step (0.2 m) left, right; '-': unreadable.\n";
        s += "# b X Z F: river-bed cell bare (1); r X Z N F: road colour at a terrace riser's N probes; v X Z F: grove vegetation;\n";
        s += "# i X Z N F: junction island (centroid, N probes) painted (1) or kerbed (0).\n";
        s += "# cover X0 Z0 CELL NX NZ, then NZ rows run-length coded: a..t colour class of a 4 m cell (measure::cover_code),\n";
        s += "# z no photo, . not measured (sea). [scene]: the full bake's; [region X0,Z0,X1,Z1]: what that region bake\n";
        s += "# measures differently (often nothing: its places and cells are the full bake's).\n";
        let _ = writeln!(s, "format {FORMAT}");
        let mut names: Vec<&String> = self.sections.keys().collect();
        names.sort_by_key(|n| (n.as_str() != SCENE, n.to_string()));
        for name in names {
            let sec = &self.sections[name];
            let _ = writeln!(s, "[{name}]");
            for (k, v) in &sec.vals {
                let kind = k.kind as char;
                let _ = match (k.kind, v) {
                    (WIDTH, Val::Steps(l, r)) => writeln!(s, "{kind} {} {} {} {l} {r}", k.x, k.z, k.a),
                    (WIDTH, _) => writeln!(s, "{kind} {} {} {} -", k.x, k.z, k.a),
                    (BED | GROVE, Val::Flag(f)) => writeln!(s, "{kind} {} {} {}", k.x, k.z, *f as u8),
                    (_, Val::Flag(f)) => writeln!(s, "{kind} {} {} {} {}", k.x, k.z, k.a, *f as u8),
                    _ => Ok(()),
                };
            }
            if let Some(g) = &sec.cover {
                let _ = writeln!(s, "cover {} {} {} {} {}", g.x0, g.z0, g.cell, g.nx, g.nz);
                for row in g.c.chunks(g.nx.max(1)) {
                    let mut i = 0;
                    while i < row.len() {
                        let j = (i..row.len()).find(|&j| row[j] != row[i]).unwrap_or(row.len());
                        if j - i > 1 {
                            let _ = write!(s, "{}", j - i);
                        }
                        s.push(code_char(row[i]));
                        i = j;
                    }
                    s.push('\n');
                }
            }
        }
        s
    }
}

/// Today's date (UTC) as YYYY-MM-DD.
fn today() -> String {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86400) as i64;
    // (civil from days, H. Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02}")
}

// ---------------------------------------------------------------------------------------
// The measurements
// ---------------------------------------------------------------------------------------

/// What this bake measured and how its values compared with the cache.
#[derive(Default)]
struct State {
    rec: BTreeMap<Key, Val>,
    cover: Option<CoverCodes>,
    /// Keys measured twice with different values (their places within a millimetre).
    conflicts: usize,
    checked: usize,
    differ: usize,
    first_differ: Vec<String>,
    /// With the tiles: values the cache does not have. Without: values missing.
    absent: usize,
    first_absent: Vec<String>,
    /// The values missing by kind.
    absent_by: BTreeMap<&'static str, usize>,
    /// Without the tiles: values taken from the nearest cached measurement, and (none near)
    /// taken as no photo.
    nearest: usize,
    defaulted: usize,
    lattice_error: Option<String>,
}

/// The orthophoto measurements of a bake: on the tiles (recorded, checked against the
/// cache), or from the cache without them.
pub struct Ortho {
    tiles: Option<OrthoTiles>,
    cache: Option<CacheFile>,
    path: PathBuf,
    scene: String,
    /// This bake's section (`scene`, or the region's).
    section: String,
    write: bool,
    nearest: bool,
    st: Mutex<State>,
}

impl Ortho {
    /// The tiles alone (debug views): no cache.
    pub fn load(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<Ortho, String> {
        let tiles = OrthoTiles::load(dir, frame, m)?;
        Ok(Ortho { tiles: Some(tiles), cache: None, path: PathBuf::new(), scene: String::new(), section: SCENE.into(), write: false, nearest: false, st: Mutex::default() })
    }

    /// A bake's measurements: from the manifest's tiles in `dir` if they are there (and not
    /// `CacheOnly`), else from the cache. `region`: a region bake's box. Returns a line
    /// saying where they come from.
    pub fn open(dir: &Path, frame: &LocalFrame, m: &Manifest, scene: &str, region: Option<[f64; 4]>, o: &CacheOptions) -> Result<(Ortho, String), String> {
        let path = o.path.clone().unwrap_or_else(|| default_path(scene));
        let section = region.map_or(SCENE.to_string(), region_section);
        let present = m.tiles.iter().filter(|(f, _)| dir.join(f).is_file()).count();
        let use_tiles = match o.mode {
            Mode::CacheOnly => false,
            _ => m.tiles.is_empty() || present > 0,
        };
        if o.mode == Mode::Write && !use_tiles {
            return Err(format!("--write-ortho-cache needs the orthophoto tiles ({} listed in the manifest, none in {})", m.tiles.len(), dir.display()));
        }
        let cache = if path.is_file() {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            Some(CacheFile::parse(&text, &path.display().to_string())?)
        } else {
            None
        };
        let (tiles, note) = if use_tiles {
            let t = OrthoTiles::load(dir, frame, m)?;
            let note = match (&cache, o.mode == Mode::Write) {
                (_, true) => format!("orthophoto: {} tiles; measurements written to {}", m.tiles.len(), path.display()),
                (Some(_), _) => format!("orthophoto: {} tiles; measurements checked against {}", m.tiles.len(), path.display()),
                (None, _) => format!("orthophoto: {} tiles; no measurement cache at {} (write one with --write-ortho-cache)", m.tiles.len(), path.display()),
            };
            (Some(t), note)
        } else {
            let Some(c) = &cache else {
                return Err(format!(
                    "no orthophoto tiles ({}) and no measurement cache {}: bake once with the tiles and --write-ortho-cache",
                    if o.mode == Mode::CacheOnly { "--no-ortho".to_string() } else { format!("none of the {} in {}", m.tiles.len(), dir.display()) },
                    path.display()
                ));
            };
            if !c.sections.contains_key(SCENE) && !c.sections.contains_key(&section) {
                return Err(format!("{}: no [{SCENE}] or [{section}] section", path.display()));
            }
            let why = if o.mode == Mode::CacheOnly { "--no-ortho" } else { "no orthophoto tiles" };
            (None, format!("orthophoto: {why}; measurements from {} [{}]{}", path.display(), if c.sections.contains_key(&section) { section.as_str() } else { SCENE }, if o.nearest { ", nearest cached value where one is missing" } else { "" }))
        };
        Ok((Ortho { tiles, cache, path, scene: scene.to_string(), section, write: o.mode == Mode::Write, nearest: o.nearest, st: Mutex::default() }, note))
    }

    /// Whether the measurements are taken on the tiles.
    pub fn has_tiles(&self) -> bool {
        self.tiles.is_some()
    }

    /// Bilinear RGB at local (x, z) on the tiles (debug views only), None outside them or
    /// without them.
    pub fn rgb(&self, x: f64, z: f64) -> Option<[f64; 3]> {
        self.tiles.as_ref()?.rgb(x, z)
    }

    /// The cached value: this bake's section, else the full scene's.
    fn cached(&self, key: Key) -> Option<Val> {
        let c = self.cache.as_ref()?;
        c.sections.get(&self.section).and_then(|s| s.vals.get(&key)).or_else(|| c.sections.get(SCENE).and_then(|s| s.vals.get(&key))).copied()
    }

    fn measure(&self, key: Key, on_tiles: impl FnOnce(&OrthoTiles) -> Val, missing: Val) -> Val {
        if let Some(t) = &self.tiles {
            let v = on_tiles(t);
            let c = self.cached(key);
            let mut st = self.st.lock().unwrap();
            if let Some(old) = st.rec.insert(key, v) {
                if old != v {
                    st.conflicts += 1;
                }
            }
            if self.cache.is_some() {
                st.checked += 1;
                match c {
                    Some(c) if c == v => {}
                    Some(c) => {
                        st.differ += 1;
                        if st.first_differ.len() < 5 {
                            st.first_differ.push(format!("{}: {:?} on the tiles, {:?} cached", key.describe(), v, c));
                        }
                    }
                    None => {
                        st.absent += 1;
                        *st.absent_by.entry(key.kind_name()).or_default() += 1;
                        if st.first_absent.len() < 5 {
                            st.first_absent.push(key.describe());
                        }
                    }
                }
            }
            return v;
        }
        if let Some(v) = self.cached(key) {
            return v;
        }
        let near = if self.nearest {
            let c = self.cache.as_ref().unwrap();
            c.sections.get(&self.section).and_then(|s| s.nearest(key)).or_else(|| c.sections.get(SCENE).and_then(|s| s.nearest(key)))
        } else {
            None
        };
        let mut st = self.st.lock().unwrap();
        match near {
            Some(v) => {
                st.nearest += 1;
                v
            }
            None => {
                *st.absent_by.entry(key.kind_name()).or_default() += 1;
                if self.nearest {
                    st.defaulted += 1;
                } else {
                    st.absent += 1;
                    if st.first_absent.len() < 5 {
                        st.first_absent.push(key.describe());
                    }
                }
                missing
            }
        }
    }

    /// Asphalt extent left / right of the centre line at `p` (unit normal `n`) [m], NaN where
    /// it cannot be read (`measure::edge_steps`).
    pub fn asphalt_edges(&self, p: P2, n: P2) -> (f64, f64) {
        let a = (n[1].atan2(n[0]).to_degrees() * 100.0).round() as i64;
        let key = Key::at(WIDTH, p, a.rem_euclid(36000));
        match self.measure(key, |t| measure::edge_steps(t, p, n).map_or(Val::NoWidth, |(l, r)| Val::Steps(l, r)), Val::NoWidth) {
            Val::Steps(l, r) => measure::edges_from_steps(l, r),
            _ => (f64::NAN, f64::NAN),
        }
    }

    fn flag(&self, key: Key, on_tiles: impl FnOnce(&OrthoTiles) -> bool, missing: bool) -> bool {
        matches!(self.measure(key, |t| Val::Flag(on_tiles(t)), Val::Flag(missing)), Val::Flag(true))
    }

    /// Bare ground at a river-bed cell's centre, or no photo (`measure::bare_bed`).
    pub fn bare_bed(&self, q: P2) -> bool {
        self.flag(Key::at(BED, q, 0), |t| measure::bare_bed(t, q), true)
    }

    /// Road colour at any of a terrace riser's probe points (`measure::any_road`).
    pub fn any_road(&self, pts: &[P2]) -> bool {
        let Some(&p0) = pts.first() else { return false };
        self.flag(Key::at(RISER, p0, pts.len() as i64), |t| measure::any_road(t, pts), false)
    }

    /// Vegetation (or no photo) at a grove cell (`measure::vegetation`).
    pub fn vegetation(&self, p: P2) -> bool {
        self.flag(Key::at(GROVE, p, 0), |t| measure::vegetation(t, p), true)
    }

    /// Road colour at half or more of a junction island's probe points the photo covers
    /// (`measure::mostly_road`); keyed by their centroid and number.
    pub fn mostly_road(&self, pts: &[P2]) -> bool {
        if pts.is_empty() {
            return false;
        }
        let c = pts.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0], a[1] + p[1]]);
        let n = pts.len() as f64;
        self.flag(Key::at(ISLAND, [c[0] / n, c[1] / n], pts.len() as i64), |t| measure::mostly_road(t, pts), false)
    }

    /// The colour code (`measure::cover_code`) of the cover cell (i, k) of the lattice
    /// `lat` = [x0, z0, cell] of `n` cells, its centre at `p`.
    pub fn cover_code(&self, lat: [f64; 3], n: [usize; 2], ik: [usize; 2], p: P2) -> u8 {
        let [i, k] = ik;
        let cached = || {
            let c = self.cache.as_ref()?;
            c.sections.get(&self.section).and_then(|s| s.cover.as_ref()?.get(lat, i, k)).or_else(|| c.sections.get(SCENE).and_then(|s| s.cover.as_ref()?.get(lat, i, k)))
        };
        if let Some(t) = &self.tiles {
            let v = measure::cover_code(t, p[0], p[1], lat[2]);
            let c = cached();
            let mut st = self.st.lock().unwrap();
            let g = st.cover.get_or_insert_with(|| CoverCodes::new(lat, n));
            if !g.same_lattice(lat, n) {
                st.lattice_error = Some("land cover measured on two lattices".into());
            } else {
                g.c[k * n[0] + i] = v;
            }
            if self.cache.is_some() {
                st.checked += 1;
                match c {
                    Some(c) if c == v => {}
                    Some(c) => {
                        st.differ += 1;
                        if st.first_differ.len() < 5 {
                            st.first_differ.push(format!("cover cell at x {:.1}, z {:.1}: {} on the tiles, {} cached", p[0], p[1], code_char(v), code_char(c)));
                        }
                    }
                    None => {
                        st.absent += 1;
                        *st.absent_by.entry("cover cells").or_default() += 1;
                        if st.first_absent.len() < 5 {
                            st.first_absent.push(format!("cover cell at x {:.1}, z {:.1}", p[0], p[1]));
                        }
                    }
                }
            }
            return v;
        }
        if let Some(v) = cached() {
            return v;
        }
        let near = if self.nearest {
            let c = self.cache.as_ref().unwrap();
            c.sections.get(&self.section).and_then(|s| s.cover.as_ref()?.nearest(p[0], p[1])).or_else(|| c.sections.get(SCENE).and_then(|s| s.cover.as_ref()?.nearest(p[0], p[1])))
        } else {
            None
        };
        let mut st = self.st.lock().unwrap();
        match near {
            Some(v) => {
                st.nearest += 1;
                v
            }
            None => {
                *st.absent_by.entry("cover cells").or_default() += 1;
                if self.nearest {
                    st.defaulted += 1;
                } else {
                    st.absent += 1;
                    if st.first_absent.len() < 5 {
                        st.first_absent.push(format!("cover cell at x {:.1}, z {:.1}", p[0], p[1]));
                    }
                }
                measure::COVER_NO_PHOTO
            }
        }
    }

    /// After the bake: with the tiles, how the measurements compared with the cache, and
    /// with `--write-ortho-cache` the cache written (a region's section: what differs from
    /// the full scene's); without them, an error naming the values the cache lacked.
    /// Returns report lines (not part of the scene's notes: they differ by mode).
    pub fn finish(&self) -> Result<Vec<String>, String> {
        let st = self.st.lock().unwrap();
        let mut out = Vec::new();
        if let Some(e) = &st.lattice_error {
            return Err(format!("orthophoto measurements: {e}"));
        }
        let by_kind = st.absent_by.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", ");
        let cover_cells = st.cover.as_ref().map_or(0, |g| g.c.iter().filter(|&&c| c != UNMEASURED).count());
        if self.tiles.is_none() {
            if st.absent > 0 {
                return Err(format!(
                    "orthophoto measurement cache {}: {} needed values are not in it ({by_kind}; first: {}); bake with the tiles and --write-ortho-cache{}, or allow the nearest cached value with --ortho-cache-nearest",
                    self.path.display(),
                    st.absent,
                    st.first_absent.join("; "),
                    if self.section == SCENE { String::new() } else { format!(" (and --region, for its [{}] section)", self.section) }
                ));
            }
            out.push(format!(
                "orthophoto: all measurements from the cache {}{}",
                self.path.display(),
                if st.nearest + st.defaulted > 0 {
                    format!("; NOT the same bake as with the tiles: {} values not in it, {} of them the nearest cached value, {} with none within 3 m taken as no photo ({by_kind})", st.nearest + st.defaulted, st.nearest, st.defaulted)
                } else {
                    String::new()
                }
            ));
            return Ok(out);
        }
        out.push(format!("orthophoto: {} point measurements and {} cover cells taken on the tiles{}", st.rec.len(), cover_cells, if st.conflicts > 0 { format!(" ({} places measured twice with different values: the cache cannot hold both)", st.conflicts) } else { String::new() }));
        if self.cache.is_some() {
            out.push(format!(
                "orthophoto: checked against {}: {} values, {} differ, {} not in it{}{}{}",
                self.path.display(),
                st.checked,
                st.differ,
                st.absent,
                if by_kind.is_empty() { String::new() } else { format!(" ({by_kind})") },
                if st.first_differ.is_empty() { String::new() } else { format!("; differ: {}", st.first_differ.join("; ")) },
                if st.first_absent.is_empty() { String::new() } else { format!("; not in it: {}", st.first_absent.join("; ")) }
            ));
        }
        if self.write {
            if st.conflicts > 0 {
                return Err(format!("orthophoto: {} places measured twice with different values; the cache would not reproduce the bake", st.conflicts));
            }
            let mut file = self.cache.clone().unwrap_or_default();
            let mut sec = Section { vals: st.rec.clone(), cover: st.cover.clone() };
            if self.section != SCENE {
                // (a region: only what the full scene's section does not hold the same)
                let base = file.sections.get(SCENE).cloned().unwrap_or_default();
                sec.vals.retain(|k, v| base.vals.get(k) != Some(v));
                if let Some(g) = sec.cover.as_mut() {
                    let lat = [g.x0 as f64 / 1000.0, g.z0 as f64 / 1000.0, g.cell as f64 / 1000.0];
                    for k in 0..g.nz {
                        for i in 0..g.nx {
                            let c = g.c[k * g.nx + i];
                            if c != UNMEASURED && base.cover.as_ref().and_then(|b| b.get(lat, i, k)) == Some(c) {
                                g.c[k * g.nx + i] = UNMEASURED;
                            }
                        }
                    }
                    if g.c.iter().all(|&c| c == UNMEASURED) {
                        sec.cover = None;
                    }
                }
            }
            let (nv, nc) = (sec.vals.len(), sec.cover.as_ref().map_or(0, |g| g.c.iter().filter(|&&c| c != UNMEASURED).count()));
            file.sections.insert(self.section.clone(), sec);
            let old = std::fs::read_to_string(&self.path).ok();
            let undated = |t: &str| t.lines().skip(1).collect::<Vec<_>>().join("\n");
            let text = file.text(&self.scene, &today());
            if old.as_deref().is_some_and(|o| undated(o) == undated(&text)) {
                out.push(format!("orthophoto: cache {} unchanged ([{}]: {nv} values, {nc} cover cells)", self.path.display(), self.section));
            } else {
                if let Some(p) = self.path.parent() {
                    std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
                }
                std::fs::write(&self.path, &text).map_err(|e| format!("{}: {e}", self.path.display()))?;
                out.push(format!("orthophoto: wrote {} ({:.2} MB; [{}]: {nv} values, {nc} cover cells)", self.path.display(), text.len() as f64 / 1e6, self.section));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_round_trips() {
        let mut f = CacheFile::default();
        let mut s = Section::default();
        s.vals.insert(Key { kind: WIDTH, x: 1234567, z: -89, a: 9000 }, Val::Steps(-17, 21));
        s.vals.insert(Key { kind: WIDTH, x: 1234568, z: -89, a: 35999 }, Val::NoWidth);
        s.vals.insert(Key { kind: BED, x: -5, z: 6, a: 0 }, Val::Flag(true));
        s.vals.insert(Key { kind: RISER, x: 7, z: 8, a: 3 }, Val::Flag(false));
        s.vals.insert(Key { kind: GROVE, x: 9, z: 10, a: 0 }, Val::Flag(false));
        s.vals.insert(Key { kind: ISLAND, x: 11, z: 12, a: 40 }, Val::Flag(true));
        let mut g = CoverCodes::new([-100.0, 50.0, 4.0], [5, 2]);
        g.c = vec![0, 0, 0, 19, measure::COVER_NO_PHOTO, UNMEASURED, UNMEASURED, 3, 3, 3];
        s.cover = Some(g);
        f.sections.insert(SCENE.into(), s.clone());
        f.sections.insert(region_section([9450.0, 950.0, 11000.0, 1750.0]), s);
        let t = f.text("test", "2026-12-14");
        assert!(t.contains("[region 9450,950,11000,1750]") && t.contains("3atz\n"), "{t}");
        let back = CacheFile::parse(&t, "test").unwrap();
        assert_eq!(back, f);
        assert_eq!(back.text("test", "2026-12-14"), t);
    }

    #[test]
    fn cover_lattices_align_by_whole_cells() {
        let mut g = CoverCodes::new([0.0, 0.0, 4.0], [4, 4]);
        g.c[2 * 4 + 1] = 7;
        // A lattice 4 m (one cell) east and 8 m south: its cell (0, 0) is (1, 2) here.
        assert_eq!(g.get([4.0, 8.0, 4.0], 0, 0), Some(7));
        // 2 m off: no cell in common.
        assert_eq!(g.get([2.0, 8.0, 4.0], 0, 0), None);
        assert_eq!(g.nearest(6.1, 10.1), Some(7));
    }

    #[test]
    fn date_is_civil() {
        let d = today();
        assert_eq!(d.len(), 10);
        assert!(d.starts_with("20"));
    }

    #[test]
    fn steps_give_the_walk_widths() {
        // (last step left -12, right 15: edges 2.5 m and 3.1 m)
        let (l, r) = measure::edges_from_steps(-12, 15);
        assert!((l - 2.5).abs() < 1e-12 && (r - 3.1).abs() < 1e-12, "{l} {r}");
    }
}

//! A scene pack as one file: a zip of the scene bricks a folder of them (`v11/`,
//! [`crate::bricks`]) holds, each under its name in that folder (`index.m7i`,
//! `osm/5/<token>.list`, `osm/11/<token>.<sum>.brick.m7z`, ...).
//!
//! - **Stored, not deflated**: the bricks are deflated already. Any zip program opens the
//!   file; a zip made by one is read too, if its files are stored.
//! - **The same bytes for the same folder** ([`pack`]): the names in order, one fixed time,
//!   no attributes. The objects no list names (an earlier bake's) are left out, the globe's
//!   pictures (`topview`) among them.
//! - **Read on demand** ([`BrickZip`]): opening reads the directory at the file's end, then
//!   each file is read when asked for and checked against its CRC-32.
//! - **Limits**: the plain zip format, so under 4 GB and 65,535 files (the coast road's
//!   scene file is about 50 MB deflated); a larger one is refused when it is written.
//!
//! The bricks are bytes here: what is in one is its reader's business.
//!
//! A pack of format v12 holds the folders `osm/` and `open/`, each with its own index
//! ([`both_in`]), with `metadata/`, what we chose for the game ([`metadata`]), where the set has
//! it, and nothing beside them.

use crate::{bricks, metadata};
use crate::object::{self, Kind as _};
use crate::topview::{TopList, TopPicture};
use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Mutex;

const LOCAL: &[u8; 4] = b"PK\x03\x04";
const DIRECTORY: &[u8; 4] = b"PK\x01\x02";
const END: &[u8; 4] = b"PK\x05\x06";
/// The lengths of a file's local header, its directory record and the end record, without
/// their names and comments (the zip format).
const LOCAL_LEN: usize = 30;
const RECORD_LEN: usize = 46;
const END_LEN: usize = 22;

/// The zip format's CRC-32 (reflected polynomial 0xEDB88320) of `b`.
fn crc32(b: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut n = 0;
        while n < 256 {
            let (mut c, mut k) = (n as u32, 0);
            while k < 8 {
                c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            t[n] = c;
            n += 1;
        }
        t
    };
    !b.iter().fold(!0, |c, &x| TABLE[((c ^ x as u32) & 0xff) as usize] ^ (c >> 8))
}

fn u16_at(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap()) as usize
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

// ---- Writing -----------------------------------------------------------------------------

/// The files under `dir` (a folder of `root`), by their names from `root` with `/`.
fn walk(root: &Path, dir: &str, names: &mut BTreeSet<String>) -> Result<(), String> {
    let at = root.join(dir);
    for e in std::fs::read_dir(&at).map_err(|e| format!("{}: {e}", at.display()))? {
        let e = e.map_err(|e| format!("{}: {e}", at.display()))?;
        let name = e.file_name().into_string().ok().filter(|n| n.is_ascii()).ok_or(format!("{}: not a name of the bricks' folder", e.path().display()))?;
        let rel = format!("{dir}/{name}");
        if e.path().is_dir() {
            walk(root, &rel, names)?;
        } else if !name.starts_with('.') && !name.ends_with(".part") {
            names.insert(rel);
        }
    }
    Ok(())
}

/// The indexes of the two folders of format v12.
fn indexes() -> [String; 2] {
    [m7_osm_format::Kind::HOME, m7_open_format::Kind::HOME].map(|set| format!("{set}/{}", object::INDEX))
}

/// Whether the folder `root` holds the two folders of format v12, each with its index.
pub fn both_in(root: &Path) -> bool {
    indexes().iter().all(|i| std::fs::read(root.join(i)).is_ok_and(|b| object::index_of(&b).is_ok()))
}

/// The names a pack holds of one of the two folders under `root` (all but the objects no list
/// names), put into `names`; how many were left out.
fn names_of_set<K: object::Kind>(root: &Path, names: &mut BTreeSet<String>) -> Result<usize, String> {
    let read = |rel: &str| std::fs::read(root.join(rel)).map_err(|e| format!("{}: {e}", root.join(rel).display()));
    let listed: BTreeSet<String> = object::listed::<K>(&read)?.into_iter().collect();
    let mut there = BTreeSet::new();
    walk(root, K::HOME, &mut there)?;
    if let Some(gone) = listed.iter().find(|l| !there.contains(*l)) {
        return Err(format!("{}: {gone} is listed and missing from the folder", root.display()));
    }
    let all = there.len();
    there.retain(|n| object::parse_path::<K>(n).is_none() || listed.contains(n));
    let left = all - there.len();
    names.append(&mut there);
    Ok(left)
}

/// The names of the files a pack of the folder of bricks `root` holds: its index and what
/// is in its two sets, without the objects no list names; and how many those are.
fn names_of(root: &Path) -> Result<(BTreeSet<String>, usize), String> {
    if both_in(root) {
        let mut names = BTreeSet::new();
        let left = names_of_set::<m7_osm_format::Kind>(root, &mut names)? + names_of_set::<m7_open_format::Kind>(root, &mut names)?;
        if root.join(metadata::FOLDER).is_dir() {
            walk(root, metadata::FOLDER, &mut names)?;
        }
        return Ok((names, left));
    }
    let read = |rel: &str| std::fs::read(root.join(rel)).map_err(|e| format!("{}: {e}", root.join(rel).display()));
    let mut listed = BTreeSet::new();
    for c in bricks::index_of(&read(bricks::INDEX)?).map_err(|e| format!("{}: {e}", root.join(bricks::INDEX).display()))? {
        let rel = bricks::List::path(c);
        let bytes = read(&rel)?;
        let list = bricks::List::from_bytes(&bytes).map_err(|e| format!("{rel}: {e}"))?;
        listed.extend(list.rows.iter().map(|r| r.path()));
        // (the globe's pictures, where they are baked)
        let tops = format!("{}/{}", bricks::OSM, TopList::path(c));
        if root.join(&tops).is_file() {
            let l = TopList::from_bytes(&read(&tops)?).map_err(|e| format!("{tops}: {e}"))?;
            if !l.is_of(&bytes) {
                return Err(format!("{tops}: pictures of other bricks than the list's: draw them again"));
            }
            listed.extend(l.pictures.iter().map(|(c, sum)| format!("{}/{}", bricks::OSM, TopPicture::path(*c, *sum))));
        }
    }
    let mut names = BTreeSet::from([bricks::INDEX.to_string()]);
    for set in [bricks::OSM, bricks::OPEN] {
        walk(root, set, &mut names)?;
    }
    if let Some(gone) = listed.iter().find(|l| !names.contains(*l)) {
        return Err(format!("{}: {gone} is listed and missing from the folder", root.display()));
    }
    let all = names.len();
    let object = |n: &str| bricks::parse_path(n).is_some() || n.split_once('/').is_some_and(|(_, p)| TopPicture::parse_path(p).is_some());
    names.retain(|n| !object(n) || listed.contains(n));
    let left = all - names.len();
    Ok((names, left))
}

/// Write the folder of bricks `dir` (`.../v11`, or a folder holding its `v11/`) as one zip,
/// `out`. Returns what was done.
pub fn pack(dir: &Path, out: &Path) -> Result<String, String> {
    let v11 = dir.join(bricks::FOLDER);
    let root = if v11.join(bricks::INDEX).is_file() || both_in(&v11) { &v11 } else { dir };
    let (names, left) = names_of(root)?;
    // (there it would replace a file of the folder's, or be packed itself the next time)
    let to = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let to = to.canonicalize().map_err(|e| format!("{}: {e}", to.display()))?;
    if to.starts_with(root.canonicalize().map_err(|e| format!("{}: {e}", root.display()))?) {
        return Err(format!("{}: inside the folder it would pack: write it beside that folder", out.display()));
    }
    // (written beside its place and renamed: a zip that is there is whole)
    let part = out.with_extension("zip.part");
    let written = write(root, &names, &part).and_then(|n| std::fs::rename(&part, out).map(|_| n).map_err(|e| format!("{}: {e}", out.display())));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    Ok(format!("{}: {} files, {} bytes; {left} objects no list names left out", out.display(), names.len(), written?))
}

fn write(root: &Path, names: &BTreeSet<String>, to: &Path) -> Result<u64, String> {
    let fail = |e: std::io::Error| format!("{}: {e}", to.display());
    let too_big = || format!("{}: more than a zip holds (4 GB, 65,535 files): bake it as two packs", root.display());
    let count = u16::try_from(names.len()).ok().filter(|n| *n < u16::MAX).ok_or_else(too_big)?;
    let mut f = std::io::BufWriter::new(std::fs::File::create(to).map_err(fail)?);
    let (mut at, mut directory) = (0u64, Vec::new());
    for name in names {
        let b = std::fs::read(root.join(name)).map_err(|e| format!("{}: {e}", root.join(name).display()))?;
        let offset = at as u32;
        // (version 1.0; no flags; stored; 1 January 1980, 0:00, the format's first day)
        let mut head = vec![10, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
        head.extend(crc32(&b).to_le_bytes());
        head.extend([(b.len() as u32).to_le_bytes(); 2].concat());
        head.extend((name.len() as u16).to_le_bytes());
        head.extend([0, 0]);
        at += (LOCAL_LEN + name.len() + b.len()) as u64;
        if at >= u32::MAX as u64 {
            return Err(too_big());
        }
        for part in [&LOCAL[..], &head, name.as_bytes(), &b] {
            f.write_all(part).map_err(fail)?;
        }
        // (its record: no comment, disk 0, no attributes)
        directory.extend([&DIRECTORY[..], &[10, 0], &head, &[0; 10], &offset.to_le_bytes(), name.as_bytes()].concat());
    }
    let whole = at + (directory.len() + END_LEN) as u64;
    if whole >= u32::MAX as u64 {
        return Err(too_big());
    }
    let n = count.to_le_bytes();
    directory.extend([&END[..], &[0; 4], &n, &n, &(directory.len() as u32).to_le_bytes(), &(at as u32).to_le_bytes(), &[0, 0]].concat());
    f.write_all(&directory).and_then(|_| f.flush()).map_err(fail)?;
    Ok(whole)
}

// ---- Reading -----------------------------------------------------------------------------

/// Where a file lies in the zip.
struct Entry {
    offset: u64,
    len: u64,
    crc: u32,
}

/// A zip of bricks, open: its directory, and the file (or bytes in memory) it is read from.
pub struct BrickZip<R> {
    from: Mutex<R>,
    entries: HashMap<String, Entry>,
}

impl<R: Read + Seek> BrickZip<R> {
    /// Reads the directory at the end; refused when it is not whole, or holds no bricks.
    pub fn open(mut from: R) -> Result<Self, String> {
        let short = || "cut short or not a zip file (the list of its files, at its end, is missing)".to_string();
        let damaged = || "a damaged zip file (the list of its files does not fit it)".to_string();
        let len = from.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
        // (the end record is last, but for a comment of up to 65,535 bytes)
        let tail = read_at(&mut from, len.saturating_sub((END_LEN + 0xffff) as u64), len.min((END_LEN + 0xffff) as u64))?;
        let end = (0..(tail.len() + 1).saturating_sub(END_LEN)).rev().find(|&k| tail[k..].starts_with(END) && k + END_LEN + u16_at(&tail, k + 20) == tail.len()).ok_or_else(short)?;
        let end_at = len - (tail.len() - end) as u64;
        let (count, size, start) = (u16_at(&tail, end + 10), u32_at(&tail, end + 12) as u64, u32_at(&tail, end + 16) as u64);
        if start + size != end_at {
            return Err(damaged());
        }
        let d = read_at(&mut from, start, size)?;
        let (mut entries, mut at) = (HashMap::new(), 0);
        for _ in 0..count {
            let r = d.get(at..at + RECORD_LEN).filter(|r| r.starts_with(DIRECTORY)).ok_or_else(damaged)?;
            let name = d.get(at + RECORD_LEN..at + RECORD_LEN + u16_at(r, 28)).and_then(|n| std::str::from_utf8(n).ok()).ok_or_else(damaged)?;
            at += RECORD_LEN + u16_at(r, 28) + u16_at(r, 30) + u16_at(r, 32);
            if name.ends_with('/') {
                continue; // (a folder's own record, as zip programs write)
            }
            let e = Entry { offset: u32_at(r, 42) as u64, len: u32_at(r, 24) as u64, crc: u32_at(r, 16) };
            if u16_at(r, 10) != 0 || u16_at(r, 8) & 1 != 0 {
                return Err(format!("{name} is compressed or encrypted: a pack's files are stored as they are (7m --zip-bricks writes one)"));
            }
            if u32_at(r, 20) as u64 != e.len || e.offset + (LOCAL_LEN + name.len()) as u64 + e.len > start || entries.insert(name.to_string(), e).is_some() {
                return Err(damaged());
            }
        }
        if at != d.len() {
            return Err(damaged());
        }
        let z = BrickZip { from: Mutex::new(from), entries };
        let both = indexes();
        if both.iter().all(|i| z.has(i)) {
            for i in both {
                object::index_of(&z.read(&i)?).map_err(|e| format!("{i}: {e}"))?;
            }
            return Ok(z);
        }
        if !z.has(bricks::INDEX) {
            return Err(format!("a zip with no scene bricks in it (no {})", bricks::INDEX));
        }
        bricks::index_of(&z.read(bricks::INDEX)?)?;
        Ok(z)
    }

    pub fn has(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// The bytes of file `name`, checked.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let e = self.entries.get(name).ok_or_else(|| format!("{name}: not in the zip"))?;
        let mut from = self.from.lock().unwrap_or_else(|e| e.into_inner());
        let head = read_at(&mut *from, e.offset, (LOCAL_LEN + name.len()) as u64)?;
        let b = read_at(&mut *from, e.offset + head.len() as u64 + u16_at(&head, 28) as u64, e.len)?;
        drop(from);
        if !head.starts_with(LOCAL) || !head.ends_with(name.as_bytes()) || u16_at(&head, 26) != name.len() || crc32(&b) != e.crc {
            return Err(format!("{name}: damaged in the zip"));
        }
        Ok(b)
    }
}

fn read_at(from: &mut (impl Read + Seek), at: u64, len: u64) -> Result<Vec<u8>, String> {
    let mut b = vec![0; len as usize];
    from.seek(SeekFrom::Start(at)).and_then(|_| from.read_exact(&mut b)).map_err(|e| format!("the zip could not be read: {e}"))?;
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bricks::{index_bytes, path, Kind, List, Row, INDEX, LIST_LEVEL};
    use crate::s2cell::Cell;
    use std::io::Cursor;
    use std::path::PathBuf;

    /// A folder of made-up bricks: two listed, with bytes that are no brick of version 1,
    /// one object no list names, a half-written file, a licence, a list of places; and the names a pack has.
    fn folder(name: &str) -> (PathBuf, Vec<String>) {
        let root = std::env::temp_dir().join(format!("m7-brick-zip-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let c = Cell::from_token("1317274").unwrap();
        let five = c.parent(LIST_LEVEL);
        let list = List::of(vec![Row { id: c.id(), kind: Kind::Brick, sum: 7 }, Row { id: c.id(), kind: Kind::Heights, sum: 8 }]);
        let picture = |sum: u64| format!("osm/{}", TopPicture::path(c, sum));
        let tops = TopList { cell: five, pictures: vec![(c, 9)], made: Some((Default::default(), crate::format::fnv1a(&list.to_bytes()))) };
        let packed = [
            (INDEX.to_string(), index_bytes(&[five])),
            (path(Kind::Heights, c, 8), (0..3000u32).map(|v| (v * 7 % 251) as u8).collect()),
            (path(Kind::Brick, c, 7), b"a brick of some later version".to_vec()),
            (List::path(five), list.to_bytes()),
            ("osm/LICENCE.txt".to_string(), Vec::new()),
            (crate::places::List::path(five), crate::places::List::default().to_bytes()),
            (picture(9), b"a picture from above".to_vec()),
            (format!("osm/{}", TopList::path(five)), tops.to_bytes()),
        ];
        let left = [(path(Kind::Brick, c, 6), b"an earlier bake's".to_vec()), (picture(10), b"an earlier picture".to_vec()), ("osm/11/half.part".to_string(), vec![1])];
        for (rel, b) in packed.iter().chain(&left) {
            let f = root.join(rel);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b).unwrap();
        }
        (root, packed.into_iter().map(|p| p.0).collect())
    }

    fn zip_of(root: &Path) -> Vec<u8> {
        let out = root.with_extension("zip");
        pack(root, &out).unwrap();
        let b = std::fs::read(&out).unwrap();
        std::fs::remove_file(out).unwrap();
        b
    }

    fn refused(b: Vec<u8>) -> String {
        BrickZip::open(Cursor::new(b)).err().expect("opened")
    }

    #[test]
    fn every_file_reads_the_same_from_the_folder_and_the_zip() {
        let (root, names) = folder("same");
        let z = BrickZip::open(Cursor::new(zip_of(&root))).unwrap();
        let mut got: Vec<&str> = z.names().collect();
        got.sort();
        let mut want: Vec<&str> = names.iter().map(String::as_str).collect();
        want.sort();
        assert_eq!(got, want);
        for n in &names {
            assert_eq!(z.read(n).unwrap(), std::fs::read(root.join(n)).unwrap(), "{n}");
        }
        assert!(z.read("osm/11/none.m7z").unwrap_err().contains("not in the zip"));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The two folders of format v12, made up: a brick's map and ground, an object no list
    /// names; and what we chose for the game, with a file of another kind beside the three.
    fn two_folders(name: &str) -> (PathBuf, Vec<String>) {
        let root = std::env::temp_dir().join(format!("m7-brick-zip-two-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let c = Cell::from_token("1317274").unwrap();
        let map = m7_osm_format::Object { kind: m7_osm_format::Kind::Map, cell: c, sections: vec![(*b"TEST", vec![1])] };
        let ground = m7_open_format::Object { kind: m7_open_format::Kind::Ground, cell: c, sections: vec![(*b"TEST", vec![2])] };
        m7_osm_format::write(vec![map.clone()], &root).unwrap();
        m7_open_format::write(vec![ground.clone()], &root).unwrap();
        std::fs::write(root.join(object::path(m7_open_format::Kind::Far, c, 9)), b"an earlier bake's").unwrap();
        let starts = metadata::starts_path(c.parent(LIST_LEVEL));
        std::fs::create_dir_all(root.join(&starts).parent().unwrap()).unwrap();
        std::fs::write(root.join(&starts), "{\"starts\": []}").unwrap();
        std::fs::write(root.join(metadata::LICENCE_FILE), metadata::LICENCE).unwrap();
        std::fs::write(root.join("notes.txt"), "beside").unwrap();
        let five = c.parent(LIST_LEVEL).token();
        let of = |set: &str, object: String| [object, format!("{set}/5/{five}.list"), format!("{set}/LICENCE.txt"), format!("{set}/{INDEX}")];
        let mut names = [of("osm", map.path(&map.to_bytes())), of("open", ground.path(&ground.to_bytes()))].concat();
        names.extend([starts, metadata::LICENCE_FILE.to_string()]);
        names.sort();
        (root, names)
    }

    #[test]
    fn the_two_folders_are_packed_and_read_back() {
        let (root, names) = two_folders("whole");
        let z = BrickZip::open(Cursor::new(zip_of(&root))).unwrap();
        let mut got: Vec<&str> = z.names().collect();
        got.sort();
        assert_eq!(got, names);
        for n in &names {
            assert_eq!(z.read(n).unwrap(), std::fs::read(root.join(n)).unwrap(), "{n}");
        }
        // (a listed object gone; then one of the two folders without its index)
        let ground = names.iter().find(|n| n.ends_with(".ground.m7z")).unwrap();
        std::fs::remove_file(root.join(ground)).unwrap();
        assert!(pack(&root, &root.with_extension("zip")).unwrap_err().contains(ground));
        std::fs::remove_file(root.join("osm").join(INDEX)).unwrap();
        assert!(!both_in(&root) && pack(&root, &root.with_extension("zip")).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_same_folder_gives_the_same_bytes() {
        let ((a, _), (b, _)) = (folder("bytes-a"), folder("bytes-b"));
        assert_eq!(zip_of(&a), zip_of(&b));
        for d in [a, b] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn a_folder_missing_a_listed_brick_is_not_packed() {
        // (pictures of other bricks)
        let (root, names) = folder("others");
        std::fs::write(root.join(&names[3]), List::of(vec![Row { id: Cell::from_token("1317274").unwrap().id(), kind: Kind::Brick, sum: 7 }]).to_bytes()).unwrap();
        assert!(pack(&root, &root.with_extension("zip")).unwrap_err().contains("pictures of other bricks"));
        std::fs::remove_dir_all(root).unwrap();
        // (an object, and a picture from above)
        for gone in [1, 6] {
            let (root, names) = folder("missing");
            std::fs::remove_file(root.join(&names[gone])).unwrap();
            let out = root.with_extension("zip");
            let e = pack(&root, &out).unwrap_err();
            assert!(e.contains(&names[gone]) && e.contains("missing"), "{e}");
            assert!(!out.exists());
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    /// A folder holding two versions (another's beside `v11/`): its bricks are packed.
    #[test]
    fn the_bricks_of_a_folder_of_two_versions_are_packed() {
        let (root, _) = folder("both");
        let world = root.with_extension("world");
        let _ = std::fs::remove_dir_all(&world);
        std::fs::create_dir_all(world.join("v9")).unwrap();
        std::fs::write(world.join("v9").join(INDEX), b"another format's index").unwrap();
        let want = zip_of(&root);
        std::fs::rename(&root, world.join(crate::bricks::FOLDER)).unwrap();
        assert_eq!(zip_of(&world), want);
        let e = pack(&world.join("v9"), &world.join("no.zip")).unwrap_err();
        assert!(e.contains("v9") && e.contains("not a 7m brick index"), "{e}");
        std::fs::remove_dir_all(world).unwrap();
    }

    #[test]
    fn a_zip_is_not_written_into_the_folder_it_packs() {
        let (root, _) = folder("inside");
        for out in [INDEX, "osm/a.zip"] {
            let e = pack(&root, &root.join(out)).unwrap_err();
            assert!(e.contains("inside the folder"), "{e}");
        }
        assert!(crate::bricks::index_of(&std::fs::read(root.join(INDEX)).unwrap()).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A reader that counts the bytes read.
    struct Counted(Cursor<Vec<u8>>, std::rc::Rc<std::cell::Cell<usize>>);
    impl Read for Counted {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.read(b)?;
            self.1.set(self.1.get() + n);
            Ok(n)
        }
    }
    impl Seek for Counted {
        fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
            self.0.seek(p)
        }
    }

    #[test]
    fn opening_reads_the_end_and_not_the_bricks() {
        let (root, names) = folder("count");
        std::fs::write(root.join(&names[1]), vec![5u8; 4_000_000]).unwrap();
        let read = std::rc::Rc::new(std::cell::Cell::new(0));
        let z = BrickZip::open(Counted(Cursor::new(zip_of(&root)), read.clone())).unwrap();
        assert!(read.get() < 100_000, "{} bytes read to open", read.get());
        read.set(0);
        z.read(&names[2]).unwrap();
        assert!(read.get() < 1000, "{} bytes read for a small file", read.get());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_zip_cut_short_anywhere_is_refused() {
        let (root, _) = folder("cut");
        let b = zip_of(&root);
        for n in 0..b.len() {
            let e = refused(b[..n].to_vec());
            assert!(e.contains("cut short"), "{n} of {} bytes: {e}", b.len());
        }
        // (its start or its middle gone, the end whole)
        assert!(refused(b[100..].to_vec()).contains("damaged"));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Whichever byte is wrong, no file reads as anything but itself.
    #[test]
    fn a_damaged_byte_never_gives_a_wrong_file() {
        let (root, names) = folder("damage");
        let b = zip_of(&root);
        let want: Vec<Vec<u8>> = names.iter().map(|n| std::fs::read(root.join(n)).unwrap()).collect();
        let mut refusals = 0;
        for at in 0..b.len() {
            for flip in [0x01, 0xff] {
                let mut d = b.clone();
                d[at] ^= flip;
                let Ok(z) = BrickZip::open(Cursor::new(d)) else {
                    refusals += 1;
                    continue;
                };
                for (n, w) in names.iter().zip(&want) {
                    match z.read(n) {
                        Ok(g) => assert!(&g == w, "byte {at}: {n} read wrong"),
                        Err(_) => refusals += 1,
                    }
                }
            }
        }
        assert!(refusals > 2 * 3000, "{refusals}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn other_files_are_refused_in_plain_words() {
        assert!(refused(b"M7SCENE\0 and more, as long as a zip's end is".to_vec()).contains("not a zip"));
        // (a whole zip with nothing in it)
        let mut empty = b"PK\x05\x06".to_vec();
        empty.resize(22, 0);
        assert!(refused(empty).contains("no scene bricks"));
        // (deflated: the method in the directory's first record)
        let (root, _) = folder("deflated");
        let mut b = zip_of(&root);
        let dir = b.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        b[dir + 10] = 8;
        assert!(refused(b).contains("stored"));
        std::fs::remove_dir_all(root).unwrap();
    }
}

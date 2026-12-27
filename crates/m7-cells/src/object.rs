//! The object files every folder of scene bricks is made of: the object (a cell's data in
//! sections, compressed, named by its checksum), the lists of objects, the index of lists.
//! What the sections hold, and which kinds of objects there are, is each folder's own format
//! ([`Kind`]).

use crate::s2cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;

/// FNV-1a 64-bit hash.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

const MAGIC: &[u8; 8] = b"M7BRICK\0";
const HEADER: usize = 8 + 4 + 1 + 1 + 1 + 4 + 4 + 8 + 8;
/// The bricks' cell level.
pub const LEVEL: u8 = 11;

/// The bricks a list names by their cells' tokens, set apart by commas or white space.
pub fn chosen(list: &str) -> Result<Vec<Cell>, String> {
    let mut v = list
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .map(|t| Cell::from_token(t).filter(|c| c.level == LEVEL).ok_or(format!("{t}: not a scene brick's cell (S2 level {LEVEL}, such as 478210c)")))
        .collect::<Result<Vec<_>, _>>()?;
    v.sort();
    v.dedup();
    if v.is_empty() { Err("no brick named".into()) } else { Ok(v) }
}

/// What the objects of a folder are: each folder's format has a type of its own (the map's,
/// the open data's), so an object of one cannot be written into the other's folder, nor a list
/// of one name it. The codes of all of them are apart: a file of another folder is one of
/// unknown kind.
pub trait Kind: Copy + std::fmt::Debug + Ord + std::hash::Hash + Send + Sync + 'static {
    const ALL: &'static [Self];
    /// The folder its lists lie in, and its objects.
    const HOME: &'static str;
    /// The kind in an object's name.
    fn name(self) -> &'static str;
    /// The kind in an object's header and in a list's row.
    fn code(self) -> u8;
    /// The folder an object of this kind is in, where a format has more than one.
    fn set(self) -> &'static str {
        Self::HOME
    }
}

fn kind_of<K: Kind>(code: u8) -> Option<K> {
    K::ALL.iter().copied().find(|k| k.code() == code)
}

/// How long `b` is deflated as an object's payload is.
pub fn deflated_len(b: &[u8]) -> usize {
    miniz_oxide::deflate::compress_to_vec(b, 6).len()
}

/// An object: its kind, its cell, its sections.
#[derive(Clone, Debug, PartialEq)]
pub struct Object<K> {
    pub kind: K,
    pub cell: Cell,
    pub sections: Vec<([u8; 4], Vec<u8>)>,
}

impl<K: Kind> Object<K> {
    pub fn new(kind: K, cell: Cell) -> Object<K> {
        Object { kind, cell, sections: Vec::new() }
    }

    pub fn put(&mut self, tag: &[u8; 4], bytes: Vec<u8>) {
        self.sections.push((*tag, bytes));
    }

    pub fn get(&self, tag: &[u8; 4]) -> Option<&[u8]> {
        self.sections.iter().find(|s| &s.0 == tag).map(|s| s.1.as_slice())
    }

    /// The payload before compression (its sections).
    pub fn payload(&self) -> Vec<u8> {
        let mut p = Vec::new();
        for (tag, b) in &self.sections {
            p.extend_from_slice(tag);
            p.extend_from_slice(&(b.len() as u64).to_le_bytes());
            p.extend_from_slice(b);
        }
        p
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let p = self.payload();
        let mut b = MAGIC.to_vec();
        b.extend_from_slice(&1u32.to_le_bytes());
        b.push(self.kind.code());
        b.push(self.cell.face);
        b.push(self.cell.level);
        b.extend_from_slice(&self.cell.i.to_le_bytes());
        b.extend_from_slice(&self.cell.j.to_le_bytes());
        b.extend_from_slice(&(p.len() as u64).to_le_bytes());
        b.extend_from_slice(&fnv1a(&p).to_le_bytes());
        b.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(&p, 6));
        b
    }

    /// The checksum in an object's header (its payload's FNV-1a 64; not checked here).
    pub fn checksum(b: &[u8]) -> u64 {
        b.get(HEADER - 8..HEADER).map_or(0, |s| u64::from_le_bytes(s.try_into().unwrap()))
    }

    /// An object from its bytes: whole (its payload of the length and checksum its header
    /// gives), of a kind this build knows.
    pub fn from_bytes(b: &[u8]) -> Result<Object<K>, String> {
        if b.len() < HEADER || &b[..8] != MAGIC {
            return Err("not a 7m brick".into());
        }
        let v = u32::from_le_bytes(b[8..12].try_into().unwrap());
        if v != 1 {
            return Err(format!("brick version {v}, this build reads 1"));
        }
        let kind = kind_of(b[12]).ok_or(format!("brick of unknown kind {}", b[12]))?;
        let cell = Cell { face: b[13], level: b[14], i: u32::from_le_bytes(b[15..19].try_into().unwrap()), j: u32::from_le_bytes(b[19..23].try_into().unwrap()) };
        let n = u64::from_le_bytes(b[23..31].try_into().unwrap()) as usize;
        let sum = u64::from_le_bytes(b[31..39].try_into().unwrap());
        if n > 1 << 30 {
            return Err("brick: too big".into());
        }
        let p = miniz_oxide::inflate::decompress_to_vec_with_limit(&b[HEADER..], n).map_err(|e| format!("brick: {e:?}"))?;
        if p.len() != n || fnv1a(&p) != sum {
            return Err("brick: checksum mismatch (damaged or truncated)".into());
        }
        let mut sections = Vec::new();
        let mut at = 0;
        while at < p.len() {
            let short = || "brick: a section cut short".to_string();
            let tag: [u8; 4] = p.get(at..at + 4).ok_or_else(short)?.try_into().unwrap();
            let len = u64::from_le_bytes(p.get(at + 4..at + 12).ok_or_else(short)?.try_into().unwrap()) as usize;
            let body = p.get(at + 12..(at + 12).checked_add(len).ok_or_else(short)?).ok_or_else(short)?.to_vec();
            sections.push((tag, body));
            at += 12 + len;
        }
        Ok(Object { kind, cell, sections })
    }

    /// The object's path under the format's folder.
    pub fn path(&self, bytes: &[u8]) -> String {
        path(self.kind, self.cell, Object::<K>::checksum(bytes))
    }
}

/// The path of an object of `kind` of `cell` under checksum `sum`:
/// `<set>/<level>/<token>.<sum>.<kind>.m7z`.
pub fn path<K: Kind>(kind: K, cell: Cell, sum: u64) -> String {
    format!("{}/{}/{}.{sum:016x}.{}.m7z", kind.set(), cell.level, cell.token(), kind.name())
}

/// An object's path read back: (kind, cell, checksum); None for anything else.
pub fn parse_path<K: Kind>(rel: &str) -> Option<(K, Cell, u64)> {
    let mut it = rel.split('/');
    let (set, level, name) = (it.next()?, it.next()?, it.next()?);
    if it.next().is_some() {
        return None;
    }
    let mut p = name.strip_suffix(".m7z")?.split('.');
    let (token, sum, kind) = (p.next()?, p.next()?, p.next()?);
    if p.next().is_some() || sum.len() != 16 {
        return None;
    }
    let kind = K::ALL.iter().copied().find(|k| k.name() == kind)?;
    let cell = Cell::from_token(token)?;
    let sum = u64::from_str_radix(sum, 16).ok()?;
    (kind.set() == set && level == cell.level.to_string()).then_some((kind, cell, sum))
}

/// A number in as few bytes as it needs, seven bits each, the low ones first.
pub fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// The number at `at`, which moves past it.
pub fn read_varint(b: &[u8], at: &mut usize) -> Result<u64, String> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let x = *b.get(*at).ok_or("brick: a number cut short")?;
        *at += 1;
        v |= ((x & 0x7f) as u64) << shift;
        if x < 0x80 {
            return Ok(v);
        }
    }
    Err("brick: bad number".into())
}

/// A signed number as a [`varint`]: near zero, above or below, it is short.
pub fn step(out: &mut Vec<u8>, v: i64) {
    varint(out, ((v << 1) ^ (v >> 63)) as u64);
}

/// The signed number at `at`, which moves past it.
pub fn read_step(b: &[u8], at: &mut usize) -> Result<i64, String> {
    let z = read_varint(b, at)?;
    Ok((z >> 1) as i64 ^ -((z & 1) as i64))
}

/// `n` bytes at `at`, which moves past them.
pub fn take<'a>(b: &'a [u8], at: &mut usize, n: u64) -> Result<&'a [u8], String> {
    let end = usize::try_from(n).ok().and_then(|n| at.checked_add(n)).ok_or("brick: bad length")?;
    let s = b.get(*at..end).ok_or("brick: cut short")?;
    *at = end;
    Ok(s)
}

// ---- Lists ---------------------------------------------------------------------------

const LIST_MAGIC: &[u8; 8] = b"M7BLIST\0";
const INDEX_MAGIC: &[u8; 8] = b"M7BINDX\0";
/// The index's name under the format's folder.
pub const INDEX: &str = "index.m7i";
/// The level of the cells that have a list (about 300 km, the frames' cells).
pub const LIST_LEVEL: u8 = crate::geo::FRAME_LEVEL;

/// A row of a list: an object (its cell's number, its kind, its checksum).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Row<K> {
    pub id: u64,
    pub kind: K,
    pub sum: u64,
}

impl<K: Kind> Row<K> {
    pub fn cell(&self) -> Cell {
        Cell::from_id(self.id).expect("a list's rows are cells")
    }
    pub fn path(&self) -> String {
        path(self.kind, self.cell(), self.sum)
    }
}

/// The first and last leaf numbers under a cell: every cell inside it has its number in
/// this range, every other cell outside it (S2's `range_min`, `range_max`).
pub fn id_range(c: Cell) -> (u64, u64) {
    let id = c.id();
    let lsb = id & id.wrapping_neg();
    (id - (lsb - 1), id + (lsb - 1))
}

/// The objects under one level-5 cell, sorted by (cell number, kind).
#[derive(Clone, Debug, PartialEq)]
pub struct List<K> {
    pub rows: Vec<Row<K>>,
}

impl<K> Default for List<K> {
    fn default() -> List<K> {
        List { rows: Vec::new() }
    }
}

impl<K: Kind> List<K> {
    /// The path of `c`'s list (a level-5 cell).
    pub fn path(c: Cell) -> String {
        format!("{}/{}/{}.list", K::HOME, c.level, c.token())
    }

    pub fn of(mut rows: Vec<Row<K>>) -> List<K> {
        rows.sort();
        rows.dedup_by_key(|r| (r.id, r.kind));
        List { rows }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = LIST_MAGIC.to_vec();
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&(self.rows.len() as u32).to_le_bytes());
        for r in &self.rows {
            b.extend_from_slice(&r.id.to_le_bytes());
            b.push(r.kind.code());
            b.extend_from_slice(&r.sum.to_le_bytes());
        }
        b
    }

    pub fn from_bytes(b: &[u8]) -> Result<List<K>, String> {
        if b.len() < 16 || &b[..8] != LIST_MAGIC || u32::from_le_bytes(b[8..12].try_into().unwrap()) != 1 {
            return Err("not a 7m brick list".into());
        }
        let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
        if b.len() != 16 + 17 * n {
            return Err("brick list: cut short or too long".into());
        }
        let mut rows = Vec::with_capacity(n);
        for k in 0..n {
            let r = &b[16 + 17 * k..16 + 17 * (k + 1)];
            let id = u64::from_le_bytes(r[..8].try_into().unwrap());
            Cell::from_id(id).ok_or("brick list: a row of no cell")?;
            rows.push(Row { id, kind: kind_of(r[8]).ok_or(format!("brick list: unknown kind {}", r[8]))?, sum: u64::from_le_bytes(r[9..17].try_into().unwrap()) });
        }
        if rows.windows(2).any(|w| (w[0].id, w[0].kind) >= (w[1].id, w[1].kind)) {
            return Err("brick list: rows out of order".into());
        }
        Ok(List { rows })
    }

    /// The rows of `c`'s section (every object in cell `c` or below it), and the rest: one
    /// unbroken run of the table and what is round it.
    pub fn split(&self, c: Cell) -> (List<K>, List<K>) {
        let (lo, hi) = id_range(c);
        let a = self.rows.partition_point(|r| r.id < lo);
        let b = self.rows.partition_point(|r| r.id <= hi);
        let mut rest = self.rows[..a].to_vec();
        rest.extend_from_slice(&self.rows[b..]);
        (List { rows: self.rows[a..b].to_vec() }, List { rows: rest })
    }

    /// Two sorted tables as one: where both have a row of the same cell and kind, `newer`'s.
    pub fn merge(&self, newer: &List<K>) -> List<K> {
        let mut out = Vec::with_capacity(self.rows.len() + newer.rows.len());
        let (mut a, mut b) = (self.rows.iter().peekable(), newer.rows.iter().peekable());
        loop {
            match (a.peek(), b.peek()) {
                (Some(x), Some(y)) => match (x.id, x.kind).cmp(&(y.id, y.kind)) {
                    std::cmp::Ordering::Less => out.push(*a.next().unwrap()),
                    std::cmp::Ordering::Greater => out.push(*b.next().unwrap()),
                    std::cmp::Ordering::Equal => {
                        a.next();
                        out.push(*b.next().unwrap());
                    }
                },
                (Some(_), None) => out.push(*a.next().unwrap()),
                (None, Some(_)) => out.push(*b.next().unwrap()),
                (None, None) => break,
            }
        }
        List { rows: out }
    }
}

/// The index: the level-5 cells that have a list, sorted.
pub fn index_bytes(cells: &[Cell]) -> Vec<u8> {
    let mut ids: Vec<u64> = cells.iter().map(|c| c.id()).collect();
    ids.sort();
    ids.dedup();
    let mut b = INDEX_MAGIC.to_vec();
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&(ids.len() as u32).to_le_bytes());
    for id in ids {
        b.extend_from_slice(&id.to_le_bytes());
    }
    b
}

pub fn index_of(b: &[u8]) -> Result<Vec<Cell>, String> {
    if b.len() < 16 || &b[..8] != INDEX_MAGIC || u32::from_le_bytes(b[8..12].try_into().unwrap()) != 1 {
        return Err("not a 7m brick index".into());
    }
    let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
    if b.len() != 16 + 8 * n {
        return Err("brick index: cut short or too long".into());
    }
    b[16..].chunks_exact(8).map(|c| Cell::from_id(u64::from_le_bytes(c.try_into().unwrap())).ok_or("brick index: not a cell".to_string())).collect()
}

/// A file of the folder of `K`'s objects, by its name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Named<K> {
    Index,
    List(Cell),
    Object(K, Cell, u64),
}

impl<K: Kind> Named<K> {
    /// What `rel` (`<set>/...`) names; None: no index, list or object of this folder.
    pub fn of(rel: &str) -> Option<Named<K>> {
        if let Some((kind, c, sum)) = parse_path(rel) {
            return Some(Named::Object(kind, c, sum));
        }
        let name = rel.strip_prefix(K::HOME)?.strip_prefix('/')?;
        if name == INDEX {
            return Some(Named::Index);
        }
        let c = Cell::from_token(name.split_once('/')?.1.strip_suffix(".list")?).filter(|c| c.level == LIST_LEVEL)?;
        (List::<K>::path(c) == rel).then_some(Named::List(c))
    }

    /// Whether `b` is what the name says, whole.
    pub fn check(&self, b: &[u8]) -> Result<(), String> {
        let right = match *self {
            Named::Index => index_of(b).map(|_| true)?,
            Named::List(c) => List::<K>::from_bytes(b)?.rows.iter().all(|r| r.cell().level >= LIST_LEVEL && r.cell().parent(LIST_LEVEL) == c),
            Named::Object(kind, c, sum) => {
                let o = Object::<K>::from_bytes(b)?;
                Object::<K>::checksum(b) == sum && o.kind == kind && o.cell == c
            }
        };
        if right { Ok(()) } else { Err("another file's bytes".into()) }
    }
}

/// The files the index of the folder of `K`'s objects names, itself first: the lists, and the
/// objects they name.
pub fn listed<K: Kind>(read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<Vec<String>, String> {
    let index = format!("{}/{INDEX}", K::HOME);
    let cells = index_of(&read(&index)?).map_err(|e| format!("{index}: {e}"))?;
    let mut names = vec![index];
    for c in cells {
        let rel = List::<K>::path(c);
        let list = List::<K>::from_bytes(&read(&rel)?).map_err(|e| format!("{rel}: {e}"))?;
        names.push(rel);
        names.extend(list.rows.iter().map(Row::path));
    }
    Ok(names)
}

/// Write the folder of these objects' kinds ([`Kind::HOME`]) under `out`: the objects, their
/// lists, the index and the licence; how many objects and bytes. It is written as `<set>.part` and takes its name
/// when it is whole (one run at a time; a `<set>.part` left there is removed); a folder that
/// is there already is left as it is.
pub fn write_set<K: Kind>(objects: &mut dyn Iterator<Item = Object<K>>, licence: &str, out: &Path) -> Result<(usize, usize), String> {
    let set = K::HOME;
    let to = out.join(set);
    if to.exists() {
        return Err(format!("{}: is there already; a set is written whole, into a new folder", to.display()));
    }
    let part = out.join(format!("{set}.part"));
    let clear = || if part.exists() { std::fs::remove_dir_all(&part) } else { Ok(()) };
    let done = clear().map_err(|e| e.to_string()).and_then(|_| put_all(objects, licence, &part)).and_then(|w| {
        std::fs::rename(&part, &to).map_err(|e| e.to_string())?;
        Ok(w)
    });
    if done.is_err() {
        let _ = clear();
    }
    done.map_err(|e| format!("{}: {e}", to.display()))
}

/// The set's files under `root`.
fn put_all<K: Kind>(objects: &mut dyn Iterator<Item = Object<K>>, licence: &str, root: &Path) -> Result<(usize, usize), String> {
    let set = K::HOME;
    let (mut n, mut bytes) = (0, 0);
    let mut put = |rel: &str, b: &[u8]| -> Result<(), String> {
        let p = root.join(rel.strip_prefix(set).ok_or(format!("{rel}: of another set"))?.trim_start_matches('/'));
        bytes += b.len();
        std::fs::create_dir_all(p.parent().unwrap()).and_then(|_| std::fs::write(&p, b)).map_err(|e| format!("{}: {e}", p.display()))
    };
    let mut lists: BTreeMap<Cell, Vec<Row<K>>> = BTreeMap::new();
    for o in objects {
        let b = o.to_bytes();
        put(&o.path(&b), &b)?;
        lists.entry(o.cell.parent(LIST_LEVEL)).or_default().push(Row { id: o.cell.id(), kind: o.kind, sum: Object::<K>::checksum(&b) });
        n += 1;
    }
    put(&format!("{set}/LICENCE.txt"), licence.as_bytes())?;
    let cells: Vec<Cell> = lists.keys().copied().collect();
    for (c, rows) in lists {
        put(&List::<K>::path(c), &List::of(rows).to_bytes())?;
    }
    put(&format!("{set}/{INDEX}"), &index_bytes(&cells))?;
    Ok((n, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_bricks_are_named_by_token() {
        let two = chosen("478210c, 4782114\r\n\t478210c\r\n").unwrap();
        assert_eq!(two.iter().map(|c| c.token()).collect::<Vec<_>>(), ["478210c", "4782114"]);
        assert!(chosen(" \n").is_err() && chosen("478210c,none").is_err());
        let parent = two[0].parent(LEVEL - 1).token();
        assert!(chosen(&parent).unwrap_err().contains(&parent), "a cell of another level");
    }
}

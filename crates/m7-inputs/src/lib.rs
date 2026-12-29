//! The one door to a baker's input folder. Each of the two bakers (`m7_osm`, `m7_open`)
//! has a folder of its own and reads it through [`Inputs`] alone; this crate holds no data
//! and knows no source by name.
//!
//! **A baker stops, naming every fault, unless**
//! - each file in the folder is on the folder's list (`sources.txt`), and each file on the
//!   list is there with its size and SHA-256;
//! - the sources are described as the baker takes them ([`Takes`]: its licences and no other);
//! - each line of the list names one of those sources ([`Source`]) with that source's licence,
//!   and where the file comes from;
//! - each file lies in a folder of that source, which says what the file is to the baker, and its
//!   content is of the form that goes with it ([`Form`]), whatever its name says;
//! - the list is one that was read by a person: its lines are lines of the reviewed list the
//!   baker is given (`packaging/inputs/`), and of each region it has all of them.
//!
//! The reviewed list and the sources' description are read at each run, from outside the input folder;
//! the run says which they were ([`Inputs::summary`]).
//!
//! What is read afterwards ([`Inputs::bytes`]) is checked again against the list.

mod describe;
mod form;
mod sha256;

pub use describe::{Folder, Source, Takes};
pub use form::{Form, OUTLINES};
pub use sha256::sha256;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// The list's name in an input folder.
pub const LIST: &str = "sources.txt";
/// The only other file that need not be on the list: what the folder is, in words.
pub const README: &str = "README.md";

/// A file of the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// From the folder, with `/`; its first part is the region.
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
    /// What it is to the baker: the role of its folder.
    pub role: String,
    /// Its source's place among [`Inputs::sources`].
    pub source: usize,
    form: Form,
    /// Where it was taken from.
    pub origin: String,
}

impl Entry {
    /// The first part of its path.
    pub fn region(&self) -> &str {
        region(&self.path)
    }
}

/// An input folder that passed every check.
#[derive(Clone, Debug)]
pub struct Inputs {
    root: PathBuf,
    sources: Vec<Source>,
    entries: Vec<Entry>,
    /// What it was held to, in words.
    held_to: String,
}

/// The sources that `text` describes, as a baker that takes `takes` reads it, or every fault in it.
pub fn described(text: &str, takes: &Takes) -> Result<Vec<Source>, String> {
    describe::sources(text, takes).map_err(|f| format!("{} fault(s), nothing baked\n  {}", f.len(), f.join("\n  ")))
}

/// The licence that goes out with the bricks: this text, and an entry for every source that it
/// does not have yet, none of its entries beginning with that source's credit.
pub fn licence(text: &str, sources: &[Source]) -> String {
    let entries: Vec<String> = text.replace("\n- ", "\n\n- ").split("\n\n").map(|e| describe::words(e.trim().trim_start_matches("- "))).collect();
    // (a credit is a sentence or more, or the whole entry: not the first words of another's)
    let has = |c: &str| entries.iter().any(|e| e == c || c.ends_with('.') && e.starts_with(c));
    let more: String = sources.iter().map(|s| (describe::words(&s.credit), &s.licence)).filter(|c| !has(&c.0)).map(|(c, l)| format!("- {c}\n  Licence: {l}.\n  Modified: brought into these objects, as this text says of the others.\n")).collect();
    if more.is_empty() { text.into() } else { format!("{text}\nThey also hold data from:\n\n{more}") }
}

fn region(path: &str) -> &str {
    path.split('/').next().unwrap_or("")
}

/// The lines of a list that say something.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
}

/// A line of a list: path, SHA-256, bytes, source, licence, origin, set apart by tabs.
fn entry(line: &str, sources: &[Source]) -> Result<Entry, String> {
    let f: Vec<&str> = line.split('\t').collect();
    let [path, sum, bytes, name, licence, origin] = f[..] else {
        return Err(format!("{LIST}: not path, SHA-256, bytes, source, licence and origin set apart by tabs: {line}"));
    };
    let n = sources.iter().position(|s| s.name == name).ok_or_else(|| {
        let own: Vec<&str> = sources.iter().map(|s| s.name.as_str()).collect();
        format!("{path}: its source is '{name}', which is none of this baker's ({})", own.join("; "))
    })?;
    let source = &sources[n];
    if licence != source.licence {
        return Err(format!("{path}: '{name}' under '{licence}', this baker takes it under '{}'", source.licence));
    }
    if origin.trim().is_empty() {
        return Err(format!("{path}: the list does not say where it comes from"));
    }
    let plain = path.contains('/') && !path.contains('\\') && path.split('/').all(|p| !p.is_empty() && p != "." && p != "..");
    if !plain {
        return Err(format!("{path}: not a file of a region's folder"));
    }
    let folder = path.rsplit_once('/').map_or("", |p| p.0);
    let folder = source.folders.iter().find(|f| f.path == folder).ok_or_else(|| {
        let own: Vec<&str> = source.folders.iter().map(|f| f.path.as_str()).collect();
        format!("{path}: in no folder of '{name}' ({}): nothing says what it is", own.join(", "))
    })?;
    if sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(format!("{path}: no SHA-256 on the list"));
    }
    let bytes = bytes.parse().map_err(|_| format!("{path}: no size on the list"))?;
    Ok(Entry { path: path.into(), sha256: sum.into(), bytes, role: folder.role.clone(), source: n, form: folder.form, origin: origin.into() })
}

/// Every file under `root`, by its path from there. What is neither a file nor a folder (a
/// link, which may lead anywhere) is a fault.
fn files(root: &Path, faults: &mut Vec<String>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut todo = vec![(root.to_path_buf(), String::new())];
    while let Some((at, rel)) = todo.pop() {
        let entries = match std::fs::read_dir(&at) {
            Ok(e) => e,
            Err(e) => {
                faults.push(format!("{}: {e}", at.display()));
                continue;
            }
        };
        for e in entries {
            let e = match e {
                Ok(e) => e,
                Err(e) => {
                    faults.push(format!("{}: {e}", at.display()));
                    continue;
                }
            };
            let Ok(name) = e.file_name().into_string() else {
                faults.push(format!("{}: a name that is no text", e.path().display()));
                continue;
            };
            let rel = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            // (of the entry itself: a link is not followed)
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push((e.path(), rel)),
                Ok(t) if t.is_file() => {
                    out.insert(rel);
                }
                Ok(_) => faults.push(format!("{rel}: a link, not a file: what it leads to is not in this folder")),
                Err(e) => faults.push(format!("{rel}: {e}")),
            }
        }
    }
    out
}

/// `f` of each of these, on every core, in their order.
fn each<T: Sync, R: Send>(all: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(all.len()) {
            s.spawn(|| {
                while let Some((n, t)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|n| Some((n, all.get(n)?))) {
                    let r = f(t);
                    done.lock().unwrap().push((n, r));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// Is the folder a baker writes, `target`, apart from its input folder? One inside the other
/// would make what is written an input, or write over one.
pub fn apart(target: &Path, input: &Path) -> Result<(), String> {
    // (what is not there yet, below the part that is)
    let real = |p: &Path| -> Result<PathBuf, String> {
        let p = std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let there = p.ancestors().find_map(|a| Some((a, a.canonicalize().ok()?)));
        let (a, real) = there.ok_or_else(|| format!("{}: no such place", p.display()))?;
        let rest = p.strip_prefix(a).unwrap();
        if rest.components().any(|c| c == std::path::Component::ParentDir) {
            return Err(format!("{}: '..' after a folder that is not there", p.display()));
        }
        Ok(real.join(rest))
    };
    let (t, i) = (real(target)?, real(input)?);
    // (beside it, the folder it is written in before it takes its place)
    let part = t.with_extension("part");
    if t.starts_with(&i) || i.starts_with(&t) || i.starts_with(part) {
        return Err(format!("{} and the input folder {} lie one inside the other", t.display(), i.display()));
    }
    Ok(())
}

/// A text a baker is given beside its input folder `root` (a list, a description, its rules): the
/// line that says which it was, and the text.
pub fn beside(p: &Path, root: &Path) -> Result<(String, String), String> {
    // (a folder that approves itself is approved by nobody)
    apart(p, root)?;
    let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok((format!("  held to {}, SHA-256 {}\n", p.display(), sha256(t.as_bytes())), t))
}

impl Inputs {
    /// The input folder `root` of a baker that takes `takes`, held to the files `reviewed` (the
    /// list) and `described` (the sources): [`Inputs::held_to`] their texts.
    pub fn open(root: &Path, takes: &Takes, reviewed: &Path, described: &Path) -> Result<Inputs, String> {
        let ((a, reviewed), (b, described)) = (beside(reviewed, root)?, beside(described, root)?);
        Ok(Inputs { held_to: a + &b, ..Inputs::held_to(root, takes, &described, &reviewed)? })
    }

    /// The input folder `root` of a baker that takes `takes`, its sources as `described`, held to
    /// this `reviewed` list. Every file is read whole. The error names every fault found.
    pub fn held_to(root: &Path, takes: &Takes, described: &str, reviewed: &str) -> Result<Inputs, String> {
        let sources = crate::described(described, takes)?;
        let list = root.join(LIST);
        let text = std::fs::read_to_string(&list).map_err(|e| format!("{}: {e}: an input folder has a list of its files", list.display()))?;
        let mut faults = Vec::new();
        let mut entries: Vec<Entry> = Vec::new();
        // (every path the list gives, a faulty line's too)
        let mut listed = BTreeSet::new();
        for l in lines(&text) {
            let path = l.split('\t').next().unwrap_or("");
            if !listed.insert(path.to_string()) {
                faults.push(format!("{path}: twice on the list"));
                continue;
            }
            match entry(l, &sources) {
                Ok(e) => entries.push(e),
                Err(e) => faults.push(e),
            }
        }
        if listed.is_empty() {
            faults.push(format!("{LIST}: names no file"));
        }
        let known: BTreeSet<&str> = lines(reviewed).collect();
        for l in lines(&text).filter(|l| !known.contains(l)) {
            faults.push(format!("{}: not on the reviewed list", l.split('\t').next().unwrap_or("")));
        }
        let regions: BTreeSet<&str> = listed.iter().map(|p| region(p)).collect();
        for p in known.iter().map(|l| l.split('\t').next().unwrap_or("")) {
            if regions.contains(region(p)) && !listed.contains(p) {
                faults.push(format!("{p}: missing: the reviewed list has it in this region"));
            }
        }
        // (the order says which of two regions has the word)
        let right: Vec<&str> = lines(reviewed).filter(|l| regions.contains(region(l))).collect();
        if faults.is_empty() && !right.into_iter().eq(lines(&text)) {
            faults.push(format!("{LIST}: not in the reviewed list's order, or a file stands twice on that one"));
        }
        let there = files(root, &mut faults);
        if there.contains(README) && !std::fs::read(root.join(README)).is_ok_and(|b| Form::of(&b) == Form::Other) {
            faults.push(format!("{README}: not a text"));
        }
        for p in there.iter().filter(|p| !listed.contains(*p) && *p != LIST && *p != README) {
            let what = std::fs::read(root.join(p)).map_or("a file that cannot be read", |b| Form::of(&b).words());
            faults.push(format!("{p}: not on the list ({what})"));
        }
        let inputs = Inputs { root: root.to_path_buf(), sources, entries, held_to: String::new() };
        faults.extend(each(&inputs.entries, |e| inputs.check(e).err()).into_iter().flatten());
        if faults.is_empty() {
            Ok(inputs)
        } else {
            Err(format!("{}: {} fault(s), nothing baked\n  {}", root.display(), faults.len(), faults.join("\n  ")))
        }
    }

    /// The licence that goes out with the bricks: [`licence`] of the sources here.
    pub fn licence(&self, text: &str) -> String {
        licence(text, &self.sources)
    }

    /// The content of a file, as the list says it is.
    fn check(&self, e: &Entry) -> Result<Vec<u8>, String> {
        let at = self.root.join(&e.path);
        let kind = std::fs::symlink_metadata(&at).map_err(|x| format!("{}: on the list and not there: {x}", e.path))?;
        if !kind.is_file() {
            return Err(format!("{}: not a file", e.path));
        }
        let b = std::fs::read(&at).map_err(|x| format!("{}: {x}", e.path))?;
        let form = Form::of(&b);
        if form != e.form {
            return Err(format!("{}: {}, where '{}' gives {}", e.path, form.words(), self.sources[e.source].name, e.form.words()));
        }
        if b.len() as u64 != e.bytes || sha256(&b) != e.sha256 {
            return Err(format!("{}: not the file on the list (its size or SHA-256 differs)", e.path));
        }
        Ok(b)
    }

    /// The sources, in their description's order.
    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    /// The files, in the list's order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The regions, in the list's order: which of two is named first is the list's to say.
    pub fn regions(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for e in &self.entries {
            if !out.contains(&e.region()) {
                out.push(e.region());
            }
        }
        out
    }

    /// The content of a file on the list. Nothing else can be read.
    pub fn bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        self.check(self.entries.iter().find(|e| e.path == path).ok_or(format!("{path}: not on the list"))?)
    }

    /// How many files and bytes there are of each source, and its licence.
    pub fn summary(&self) -> String {
        let mut by: BTreeMap<(&str, &str), (usize, u64)> = BTreeMap::new();
        for e in &self.entries {
            let s = by.entry((&self.sources[e.source].name, &self.sources[e.source].licence)).or_default();
            *s = (s.0 + 1, s.1 + e.bytes);
        }
        let files: String = by.iter().map(|((n, l), (k, b))| format!("  {n} ({l}): {k} files, {:.1} MB\n", *b as f64 / 1e6)).collect();
        files + &self.held_to
    }
}

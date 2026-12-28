//! The folder `overrides/` of a set of scene bricks, beside `osm/`, `open/` and `metadata/`: the
//! source files the game puts over the bricks when it draws them (models, and what stands where in
//! one place). No baker reads or writes it, and no program holds a file of it.
//!
//! ```text
//! overrides/
//! ├─ LICENCE.txt        which part is under which terms, with the credits
//! ├─ osm/               drawn on the map
//! ├─ open/              read in open data
//! └─ ours/              our own choices and work
//!    ├─ files.txt       the part's files: a line each, its path, its bytes, its checksum
//!    └─ models/cypress.glb
//! ```
//!
//! A part is there only where it has a file, and a set without the folder is whole. `files.txt` is
//! for a set at an address, where nothing can be listed, and for a cache, which tells by the
//! checksum whether the file it keeps is still the one.
//!
//! The sources are the files of `assets/overrides/`, in the same form: [`write_lists`] writes their
//! lists and [`put`] copies them into a set as they are.

use std::collections::BTreeSet;
use std::path::Path;

pub const FOLDER: &str = "overrides";
/// The name of a part's list of its files.
pub const LIST: &str = "files.txt";
/// The licence file's name in a set, and how its text begins: the credits of the surveys follow.
pub const LICENCE_FILE: &str = "overrides/LICENCE.txt";
pub const LICENCE: &str = include_str!("../../../packaging/world/v12/LICENCE-overrides.txt");
/// The licence's name in the folder.
const LICENCE_NAME: &str = "LICENCE.txt";
/// A list's first line.
const HEAD: &str = "# path, bytes, checksum (tabs between)";
/// What a part's files end in.
const ENDINGS: [&str; 4] = [".ron", ".tsv", ".json", ".glb"];

/// The three parts, one for each group of licences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// Drawn on the map.
    Osm,
    /// Read in open data.
    Open,
    /// Our own choices and work.
    Ours,
}

impl Part {
    pub const ALL: [Part; 3] = [Part::Osm, Part::Open, Part::Ours];
    pub fn name(self) -> &'static str {
        match self {
            Part::Osm => "osm",
            Part::Open => "open",
            Part::Ours => "ours",
        }
    }
}

/// A file of a part, as its list has it. `path` is from the part's folder, with `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub path: String,
    pub bytes: u64,
    pub sum: u64,
}

/// The checksum the bricks have (FNV-1a, 64 bits): it tells one version of a file from another.
pub fn checksum(bytes: &[u8]) -> u64 {
    crate::object::fnv1a(bytes)
}

/// Whether `path` is a file a part may hold: one to four names joined by `/`, in small letters,
/// digits, `-`, `_` and `.`, none beginning with a sign, so that none climbs out of the folder.
pub fn is_path(path: &str) -> bool {
    let name = |n: &str| {
        let own = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        n.bytes().next().is_some_and(own) && n.bytes().all(|b| own(b) || b"-_.".contains(&b))
    };
    path.split('/').count() <= 4
        && path.split('/').all(name)
        && ENDINGS.iter().any(|e| path.ends_with(e))
}

/// The name in a set of the file `path` of a part.
pub fn rel(part: Part, path: &str) -> String {
    format!("{FOLDER}/{}/{path}", part.name())
}

/// The name in a set of a part's list.
pub fn list_rel(part: Part) -> String {
    rel(part, LIST)
}

/// The part and the path of a name [`rel`] writes.
pub fn known(rel: &str) -> Option<(Part, String)> {
    let (part, path) = rel
        .strip_prefix(FOLDER)?
        .strip_prefix('/')?
        .split_once('/')?;
    let part = Part::ALL.into_iter().find(|p| p.name() == part)?;
    is_path(path).then(|| (part, path.to_string()))
}

fn line_of(f: &Listed) -> String {
    format!("{}\t{}\t{:016x}", f.path, f.bytes, f.sum)
}

/// The files a list's text names, or what is wrong with it.
pub fn list_of(text: &[u8]) -> Result<Vec<Listed>, String> {
    let text = std::str::from_utf8(text).map_err(|e| e.to_string())?;
    let rest = text
        .strip_prefix(HEAD)
        .and_then(|r| r.strip_prefix('\n'))
        .ok_or(format!("its first line is not \"{HEAD}\""))?;
    let (mut files, mut seen) = (Vec::new(), BTreeSet::new());
    if !rest.is_empty() && !rest.ends_with('\n') {
        return Err("its last line is cut short".into());
    }
    for (n, line) in rest.split_terminator('\n').enumerate() {
        let one = |l: &str| {
            let mut of = l.split('\t');
            let f = Listed {
                path: of.next()?.into(),
                bytes: of.next()?.parse().ok()?,
                sum: u64::from_str_radix(of.next()?, 16).ok()?,
            };
            // (written again it is the same line: no sign, no other case, nothing after it)
            (line_of(&f) == l).then_some(f)
        };
        let f = one(line).ok_or(format!(
            "line {}: not a path, its bytes and its checksum",
            n + 2
        ))?;
        if !is_path(&f.path) {
            return Err(format!(
                "line {}: {}: no name of a file of overrides/",
                n + 2,
                f.path
            ));
        }
        if !seen.insert(f.path.clone()) {
            return Err(format!("line {}: {}: named twice", n + 2, f.path));
        }
        files.push(f);
    }
    Ok(files)
}

/// The text of a list of `files`.
pub fn list_text(files: &[Listed]) -> String {
    let mut out = format!("{HEAD}\n");
    files
        .iter()
        .for_each(|f| out += &format!("{}\n", line_of(f)));
    out
}

/// The files of a part of the folder `dir` (an `overrides` folder) as they lie there, by path. Its
/// list is none of them, and the system's own, whose names begin with a dot, are passed over.
pub fn walk(dir: &Path, part: Part) -> Result<Vec<Listed>, String> {
    fn under(at: &Path, part: Part, path: &str, out: &mut Vec<Listed>) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("{}: {e}", rel(part, path).trim_end_matches('/'));
        let m = std::fs::symlink_metadata(at).map_err(fail)?;
        if m.is_symlink() {
            return Err(format!("{}: a link", rel(part, path).trim_end_matches('/')));
        }
        if m.is_dir() || path.is_empty() {
            for e in std::fs::read_dir(at).map_err(fail)? {
                let e = e.map_err(fail)?;
                let name = e.file_name().to_string_lossy().into_owned();
                if !name.starts_with('.') && !(path.is_empty() && name == LIST) {
                    under(
                        &e.path(),
                        part,
                        &if path.is_empty() {
                            name
                        } else {
                            format!("{path}/{name}")
                        },
                        out,
                    )?;
                }
            }
            return Ok(());
        }
        if !is_path(path) {
            return Err(format!(
                "{}: no name of a file of {FOLDER}/",
                rel(part, path)
            ));
        }
        let b = std::fs::read(at).map_err(fail)?;
        out.push(Listed {
            path: path.into(),
            bytes: b.len() as u64,
            sum: checksum(&b),
        });
        Ok(())
    }
    let mut out = Vec::new();
    under(&dir.join(part.name()), part, "", &mut out)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// The parts that are in the folder `dir`.
fn parts(dir: &Path) -> impl Iterator<Item = Part> + '_ {
    Part::ALL
        .into_iter()
        .filter(|p| dir.join(p.name()).exists())
}

/// Writes the list of each part of the folder `dir`; a line for each.
pub fn write_lists(dir: &Path) -> Result<Vec<String>, String> {
    // (all are read before one is written)
    let all = parts(dir)
        .map(|p| walk(dir, p).map(|f| (p, f)))
        .collect::<Result<Vec<_>, _>>()?;
    if all.is_empty() {
        return Err(format!(
            "{}: none of osm/, open/ and ours/ is there",
            dir.display()
        ));
    }
    all.into_iter()
        .map(|(part, files)| {
            let to = dir.join(part.name()).join(LIST);
            std::fs::write(&to, list_text(&files)).map_err(|e| format!("{}: {e}", to.display()))?;
            Ok(format!("{}: {} file(s)", list_rel(part), files.len()))
        })
        .collect()
}

/// What is wrong with the folder `dir`, a line a fault: nothing where there is no such folder.
pub fn faults(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if !dir.exists() {
        return out;
    }
    if !std::fs::read(dir.join(LICENCE_NAME)).is_ok_and(|b| b.starts_with(LICENCE.as_bytes())) {
        out.push(format!(
            "{LICENCE_FILE}: not this version's text (packaging/world/v12/LICENCE-overrides.txt)"
        ));
    }
    match std::fs::read_dir(dir) {
        Err(e) => out.push(format!("{FOLDER}: {e}")),
        Ok(all) => {
            let mut names: Vec<String> = all
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.retain(|n| {
                !n.starts_with('.') && n != LICENCE_NAME && Part::ALL.iter().all(|p| p.name() != n)
            });
            names.sort();
            out.extend(
                names
                    .iter()
                    .map(|n| format!("{FOLDER}/{n}: none of its parts osm/, open/ and ours/")),
            );
        }
    }
    for part in parts(dir) {
        match walk(dir, part) {
            Err(e) => out.push(e),
            Ok(files) => match std::fs::read(dir.join(part.name()).join(LIST)) {
                Err(e) => out.push(format!("{}: {e}", list_rel(part))),
                Ok(b) if b != list_text(&files).as_bytes() => out.push(format!(
                    "{}: not the list of the files there: {}",
                    list_rel(part),
                    differs(&b, &files)
                )),
                Ok(_) => {}
            },
        }
    }
    out
}

/// The first thing in which a list's text is not the one of `files`.
fn differs(text: &[u8], files: &[Listed]) -> String {
    let listed = match list_of(text) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let changed = |f: &&Listed| listed.iter().all(|l| l != *f);
    let gone = |l: &&Listed| files.iter().all(|f| f.path != l.path);
    match (listed.iter().find(gone), files.iter().find(changed)) {
        (Some(l), _) => format!("{} is not there", l.path),
        (_, Some(f)) if listed.iter().any(|l| l.path == f.path) => {
            format!("{} is not the one listed", f.path)
        }
        (_, Some(f)) => format!("{} is not listed", f.path),
        _ => "not in the order of the paths".into(),
    }
}

/// Copies the folder `from` into the set of bricks `set` as its folder `overrides/`, in the place of
/// the one there: its licence, and each part's files and list. Nothing is written where `from` has a
/// fault. A line for each part.
pub fn put(from: &Path, set: &Path) -> Result<Vec<String>, String> {
    if !from.is_dir() {
        return Err(format!("{}: no such folder", from.display()));
    }
    if !set.join(m7_open_format::FOLDER).is_dir() {
        return Err(format!("{}: no set of scene bricks", set.display()));
    }
    let wrong = faults(from);
    if !wrong.is_empty() {
        return Err(format!("{}:\n  {}", from.display(), wrong.join("\n  ")));
    }
    let (to, part_of) = (set.join(FOLDER), set.join(format!("{FOLDER}.part")));
    let fail = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let clear = |p: &Path| {
        if p.exists() {
            std::fs::remove_dir_all(p).map_err(|e| fail(p, e))
        } else {
            Ok(())
        }
    };
    clear(&part_of)?;
    std::fs::create_dir_all(&part_of).map_err(|e| fail(&part_of, e))?;
    let copy = |path: &str| {
        let at = part_of.join(path);
        std::fs::create_dir_all(at.parent().expect("under the folder"))
            .and_then(|_| std::fs::copy(from.join(path), &at))
            .map(|_| ())
            .map_err(|e| fail(&at, e))
    };
    copy(LICENCE_NAME)?;
    let mut said = Vec::new();
    for part in parts(from) {
        let files = walk(from, part)?;
        copy(&format!("{}/{LIST}", part.name()))?;
        for f in &files {
            copy(&format!("{}/{}", part.name(), f.path))?;
        }
        said.push(format!(
            "{FOLDER}/{}: {} file(s), {} bytes",
            part.name(),
            files.len(),
            files.iter().map(|f| f.bytes).sum::<u64>()
        ));
    }
    clear(&to)?;
    std::fs::rename(&part_of, &to).map_err(|e| fail(&to, e))?;
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A folder `from/` that is right, with a file of `ours/` and one of `open/`, and a set `set/`.
    fn scratch(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let d = std::env::temp_dir().join(format!("m7-overrides-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (from, set) = (d.join("from"), d.join("set"));
        for p in [
            from.join("ours/models"),
            from.join("open"),
            set.join("open"),
        ] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(from.join("LICENCE.txt"), LICENCE).unwrap();
        std::fs::write(from.join("ours/models/tree.glb"), b"a tree").unwrap();
        std::fs::write(from.join("ours/trees.ron"), b"()").unwrap();
        std::fs::write(from.join("open/tower.trees.tsv"), b"1\t2\n").unwrap();
        write_lists(&from).unwrap();
        (d, from, set)
    }

    #[test]
    fn only_these_are_a_parts_files() {
        for yes in [
            "models/cypress.glb",
            "arco-castle.trees.tsv",
            "arco-castle.json",
            "trees.ron",
            "a.ron",
            "3d_x.ron",
            "a/b/c.ron",
            "a/b/c/d.ron",
        ] {
            assert!(is_path(yes), "{yes}");
            for part in Part::ALL {
                assert_eq!(known(&rel(part, yes)), Some((part, yes.to_string())));
            }
        }
        for no in [
            "../x.ron",
            "/x.ron",
            "a\\b.ron",
            "x.txt",
            "files.txt",
            "Models/x.glb",
            ".hidden.ron",
            "a/b/c/d/e.ron",
            "x.ron/",
            "",
            ".ron",
            "a//b.ron",
            "a/../b.ron",
            "a/./b.ron",
            "a b.ron",
            "è.ron",
            "x.ron\n",
            "x",
        ] {
            assert!(!is_path(no), "{no}");
            assert_eq!(known(&format!("overrides/ours/{no}")), None, "{no}");
        }
        for no in [
            "overrides/x.ron",
            "overrides/theirs/x.ron",
            "ours/x.ron",
            "overrides/LICENCE.txt",
            "overrides//x.ron",
            "/overrides/ours/x.ron",
        ] {
            assert_eq!(known(no), None, "{no}");
        }
        assert_eq!(
            (rel(Part::Ours, "a.ron"), list_rel(Part::Osm)),
            (
                "overrides/ours/a.ron".into(),
                "overrides/osm/files.txt".into()
            )
        );
    }

    #[test]
    fn a_list_reads_back() {
        let of = |path: &str, bytes: &[u8]| Listed {
            path: path.into(),
            bytes: bytes.len() as u64,
            sum: checksum(bytes),
        };
        let files = [of("models/tree.glb", b"a tree"), of("trees.ron", b"()")];
        let text = list_text(&files);
        assert_eq!(text, format!("# path, bytes, checksum (tabs between)\nmodels/tree.glb\t6\t{:016x}\ntrees.ron\t2\t{:016x}\n", checksum(b"a tree"), checksum(b"()")));
        assert_eq!(list_of(text.as_bytes()).unwrap(), files);
        assert_eq!(list_of(list_text(&[]).as_bytes()).unwrap(), []);
        let sum = format!("{:016x}", checksum(b"()"));
        for (bad, what) in [
            (String::new(), "first line"),
            (text.replace("# path", "path"), "first line"),
            (text.replace('\n', "\r\n"), "first line"),
            (text.replace("trees.ron\t2", "trees.ron 2"), "line 3"),
            (text.replace("trees.ron\t2", "trees.ron\t+2"), "line 3"),
            (text.replace("trees.ron\t2", "trees.ron\t-2"), "line 3"),
            (text.replace(&sum, &sum[1..]), "line 3"),
            (text.replace(&sum, &sum.to_uppercase()), "line 3"),
            (text.replace(&sum, &format!("{sum}\tx")), "line 3"),
            (format!("{text}\n"), "line 4"),
            (text.trim_end().into(), "last line"),
            (text.replace("trees.ron", "../trees.ron"), "../trees.ron"),
            (text.replace("trees.ron", "models/tree.glb"), "twice"),
        ] {
            let e = list_of(bad.as_bytes()).unwrap_err();
            assert!(e.contains(what), "{what}: {e}: {bad}");
        }
        assert!(list_of(b"\xff\n").is_err());
    }

    #[test]
    fn a_folder_is_held_to_its_lists() {
        let (d, from, _) = scratch("faults");
        assert_eq!(faults(&d.join("none")), Vec::<String>::new());
        assert_eq!(faults(&from), Vec::<String>::new());
        assert_eq!(
            walk(&from, Part::Ours)
                .unwrap()
                .iter()
                .map(|f| f.path.as_str())
                .collect::<Vec<_>>(),
            ["models/tree.glb", "trees.ron"]
        );
        // (what a system puts there itself is no file of ours)
        std::fs::write(from.join("ours/.DS_Store"), b"x").unwrap();
        std::fs::write(from.join(".DS_Store"), b"x").unwrap();
        assert_eq!(faults(&from), Vec::<String>::new());
        // One fault each, and right again after it.
        let one = |what: &str| {
            let f = faults(&from);
            assert!(
                f.len() == 1 && f[0].starts_with("overrides/") && f[0].contains(what),
                "{what}: {f:?}"
            );
        };
        let tree = from.join("ours/models/tree.glb");
        std::fs::write(&tree, b"a tref").unwrap();
        one("ours/files.txt");
        std::fs::write(&tree, b"a tree").unwrap();
        std::fs::write(from.join("ours/new.ron"), b"()").unwrap();
        one("ours/files.txt");
        std::fs::remove_file(from.join("ours/new.ron")).unwrap();
        std::fs::rename(&tree, d.join("kept")).unwrap();
        one("ours/files.txt");
        std::fs::rename(d.join("kept"), &tree).unwrap();
        std::fs::write(from.join("ours/readme.txt"), b"x").unwrap();
        one("ours/readme.txt");
        std::fs::remove_file(from.join("ours/readme.txt")).unwrap();
        std::fs::remove_file(from.join("open/files.txt")).unwrap();
        one("open/files.txt");
        write_lists(&from).unwrap();
        std::fs::write(
            from.join("LICENCE.txt"),
            LICENCE.replace("(ODbL) 1.0", "(ODbL) 0.9"),
        )
        .unwrap();
        one("LICENCE.txt");
        std::fs::write(
            from.join("LICENCE.txt"),
            format!("{LICENCE}\nIn open/:\n\n- a survey\n"),
        )
        .unwrap();
        assert_eq!(faults(&from), Vec::<String>::new());
        std::fs::create_dir(from.join("theirs")).unwrap();
        one("overrides/theirs");
        std::fs::remove_dir(from.join("theirs")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&tree, from.join("ours/link.glb")).unwrap();
            one("ours/link.glb");
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn our_own_overrides_are_right() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/overrides");
        assert!(dir.is_dir());
        assert_eq!(faults(&dir), Vec::<String>::new(), "after a change: cargo run --release -p m7-scene --bin m7-overrides -- list assets/overrides");
    }

    #[test]
    fn the_folder_is_put_into_a_set_whole() {
        let (d, from, set) = scratch("put");
        let to = set.join(FOLDER);
        std::fs::write(from.join("ours/.DS_Store"), b"x").unwrap();
        let said = put(&from, &set).unwrap();
        assert!(
            said.iter().any(|l| l.contains("overrides/ours: 2 file(s)")),
            "{said:?}"
        );
        assert_eq!(faults(&to), Vec::<String>::new());
        assert_eq!(
            std::fs::read(to.join("ours/models/tree.glb")).unwrap(),
            b"a tree"
        );
        assert_eq!(
            std::fs::read(to.join("LICENCE.txt")).unwrap(),
            LICENCE.as_bytes()
        );
        assert!(
            !to.join("ours/.DS_Store").exists()
                && !to.join("osm").exists()
                && !set.join("overrides.part").exists()
        );
        // What went from the source goes from the set, a whole part too.
        std::fs::remove_file(from.join("ours/trees.ron")).unwrap();
        std::fs::remove_dir_all(from.join("open")).unwrap();
        // (its list is stale: nothing is written)
        assert!(put(&from, &set).unwrap_err().contains("ours/files.txt"));
        assert!(to.join("ours/trees.ron").exists() && to.join("open").exists());
        write_lists(&from).unwrap();
        put(&from, &set).unwrap();
        assert!(!to.join("ours/trees.ron").exists() && !to.join("open").exists());
        assert_eq!(faults(&to), Vec::<String>::new());
        // No source, and no set.
        assert!(put(&d.join("none"), &set).is_err() && to.exists());
        assert!(put(&from, &d.join("none"))
            .unwrap_err()
            .contains("no set of scene bricks"));
        assert!(write_lists(&d.join("none")).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
}

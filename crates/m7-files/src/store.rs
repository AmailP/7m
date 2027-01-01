//! The user's small text files (`controls.json`, `graphics.json`, `setups/*.json`) by
//! path. Natively these are plain `std::fs` calls on the folders from `paths`. In the web
//! build there is no file system: each file is one entry of the browser's `localStorage`,
//! keyed by its path (`7m/setups/drift.json`), and a folder is the set of keys under it.

use std::io;
use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;

    pub fn read_to_string(path: &Path) -> io::Result<String> {
        std::fs::read_to_string(path)
    }
    pub fn write(path: &Path, text: &str) -> io::Result<()> {
        std::fs::write(path, text)
    }
    pub fn write_whole(path: &Path, text: &str) -> io::Result<()> {
        // (Where the path is a link, the file it leads to: the link stays.)
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".part");
        let part = path.with_file_name(name);
        let done = std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, &path));
        if done.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        done
    }
    pub fn remove(path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }
    pub fn create_dir_all(dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)
    }
    pub fn exists(path: &Path) -> bool {
        path.exists()
    }
    pub fn list(dir: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|rd| rd.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;

    fn storage() -> io::Result<web_sys::Storage> {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "no browser storage"))
    }
    fn key(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "/")
    }

    pub fn read_to_string(path: &Path) -> io::Result<String> {
        storage()?
            .get_item(&key(path))
            .ok()
            .flatten()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not in browser storage"))
    }
    pub fn write(path: &Path, text: &str) -> io::Result<()> {
        storage()?
            .set_item(&key(path), text)
            .map_err(|_| io::Error::other("browser storage refused the write (full?)"))
    }
    /// (An entry of the storage is replaced whole or not at all.)
    pub fn write_whole(path: &Path, text: &str) -> io::Result<()> {
        write(path, text)
    }
    pub fn remove(path: &Path) -> io::Result<()> {
        storage()?
            .remove_item(&key(path))
            .map_err(|_| io::Error::other("browser storage refused the removal"))
    }
    pub fn create_dir_all(_dir: &Path) -> io::Result<()> {
        Ok(())
    }
    pub fn exists(path: &Path) -> bool {
        read_to_string(path).is_ok()
    }
    pub fn list(dir: &Path) -> Vec<PathBuf> {
        let Ok(s) = storage() else { return Vec::new() };
        let prefix = key(dir).trim_end_matches('/').to_string() + "/";
        let n = s.length().unwrap_or(0);
        (0..n)
            .filter_map(|i| s.key(i).ok().flatten())
            .filter(|k| k.starts_with(&prefix) && !k[prefix.len()..].contains('/'))
            .map(PathBuf::from)
            .collect()
    }
}

/// The whole file as text.
pub fn read_to_string(path: &Path) -> io::Result<String> {
    imp::read_to_string(path)
}

/// Replace the file's contents.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    imp::write(path, text)
}

/// Replace the file's contents whole or not at all: written beside it first (`NAME.part`), then
/// put in its place, so a game that ends meanwhile, or a full disk, leaves the old file as it was.
/// For the files the player cannot get back: `controls.json` and the device files.
pub fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    imp::write_whole(path, text)
}

/// A copy of `text` that has been read back the same: `first` if it holds that text already or
/// is free, else the first of `NAME-2`, `NAME-3`, ... that does or is. Where it is. For a file
/// that is about to be replaced and cannot be got back.
pub fn keep_copy(first: &Path, text: &str) -> Result<PathBuf, String> {
    let same = |p: &Path| read_to_string(p).is_ok_and(|t| t == text);
    let stem = first.file_stem().unwrap_or_default().to_string_lossy();
    let ext = first.extension().unwrap_or_default().to_string_lossy();
    let mut to = first.to_path_buf();
    let mut n = 1;
    while exists(&to) {
        if same(&to) {
            return Ok(to);
        }
        n += 1;
        to = first.with_file_name(format!("{stem}-{n}.{ext}"));
    }
    write_whole(&to, text).map_err(|e| format!("cannot write {}: {e}", to.display()))?;
    if !same(&to) {
        return Err(format!("{} does not read as it was written", to.display()));
    }
    Ok(to)
}

/// Take the file away (in the browser: its entry out of the storage).
pub fn remove(path: &Path) -> io::Result<()> {
    imp::remove(path)
}

/// Make sure the folder exists (nothing to do in the browser).
pub fn create_dir_all(dir: &Path) -> io::Result<()> {
    imp::create_dir_all(dir)
}

pub fn exists(path: &Path) -> bool {
    imp::exists(path)
}

/// The entries directly in `dir` (none if it does not exist).
pub fn list(dir: &Path) -> Vec<PathBuf> {
    imp::list(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A write that fails, before the new text is whole or as it is put in place, leaves what was
    /// there, and nothing of its own beside it.
    #[test]
    fn a_failed_write_leaves_the_old_file() {
        let dir = std::env::temp_dir().join(format!("m7-write-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("controls.json");
        write_whole(&file, "old").unwrap();
        write_whole(&file, "older no more").unwrap();
        assert_eq!(read_to_string(&file).unwrap(), "older no more");
        assert_eq!(list(&dir), [file.clone()]);

        // (A folder where the new text would be written: it cannot be.)
        let part = dir.join("controls.json.part");
        std::fs::create_dir(&part).unwrap();
        assert!(write_whole(&file, "new").is_err());
        assert_eq!(read_to_string(&file).unwrap(), "older no more");
        std::fs::remove_dir(&part).unwrap();

        // (A folder with something in it in the file's place: nothing can be put there.)
        let taken = dir.join("taken");
        std::fs::create_dir(&taken).unwrap();
        std::fs::write(taken.join("inside"), "kept").unwrap();
        assert!(write_whole(&taken, "new").is_err());
        assert_eq!(read_to_string(&taken.join("inside")).unwrap(), "kept");
        assert!(!dir.join("taken.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

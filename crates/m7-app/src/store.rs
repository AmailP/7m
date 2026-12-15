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

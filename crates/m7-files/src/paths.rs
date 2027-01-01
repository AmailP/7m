//! Where the user's files live: `controls.json` (controller bindings), `setups/*.json`
//! (saved setups) and `telemetry.csv` (the last drive); a player's own device files, if any
//! (`controls/keyboard.json`, `controls/controller.json`, `controls/aids.json`,
//! `wheels/wheel.json`), and the file of who has which layout (`controls/players.json`), beside
//! `controls.json`; and `controls-v1.json`, a copy of it from before the keys saved there moved to
//! `controls/keyboard.json`.
//!
//! - `M7_HOME` set: everything under that folder.
//! - macOS: `~/Library/Application Support/7m/`.
//! - Linux and other Unix: `$XDG_CONFIG_HOME/7m` (default `~/.config/7m`) for
//!   `controls.json`, `$XDG_DATA_HOME/7m` (default `~/.local/share/7m`) for `setups/` and
//!   `telemetry.csv`.
//! - Windows: `%APPDATA%\7m`.
//! - iOS: `Documents/7m/` in the app's container, which the Files app shows (the bundle
//!   sets `UIFileSharingEnabled`, see `scripts/package-ios.sh`).
//! - The web build: the browser's `localStorage`, one entry per file keyed `7m/<file>`
//!   (see `store`).
//!
//! Folders are created on demand by whoever writes into them. Unit tests always resolve to
//! a private temporary folder: this crate's own, and those of a crate that turns on the
//! feature `test-folder` for its tests. The game that a test run builds beside them keeps to
//! the player's folders.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const APP_DIR: &str = "7m";
pub const HOME_ENV: &str = "M7_HOME";

#[derive(Clone, Debug, PartialEq)]
pub struct Dirs {
    /// Holds `controls.json`, `controls/` and `wheels/`.
    pub config: PathBuf,
    /// Holds `setups/` and `telemetry.csv`.
    pub data: PathBuf,
}

fn non_empty(v: Option<std::ffi::OsString>) -> Option<PathBuf> {
    v.filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// XDG base directory: the variable if it is an absolute path, else `$HOME/<fallback>`.
fn xdg(var: Option<std::ffi::OsString>, home: &Path, fallback: &str) -> PathBuf {
    match non_empty(var) {
        Some(p) if p.is_absolute() => p,
        _ => home.join(fallback),
    }
}

/// Resolve from explicit inputs (`os` as in `std::env::consts::OS`); pure, for the tests.
pub fn resolve(
    os: &str,
    m7_home: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
    xdg_config: Option<std::ffi::OsString>,
    xdg_data: Option<std::ffi::OsString>,
    appdata: Option<std::ffi::OsString>,
) -> Dirs {
    if let Some(h) = non_empty(m7_home) {
        return Dirs {
            config: h.clone(),
            data: h,
        };
    }
    let home = non_empty(home).unwrap_or_else(|| PathBuf::from("."));
    match os {
        "macos" => {
            let d = home
                .join("Library")
                .join("Application Support")
                .join(APP_DIR);
            Dirs {
                config: d.clone(),
                data: d,
            }
        }
        "ios" => {
            let d = home.join("Documents").join(APP_DIR);
            Dirs {
                config: d.clone(),
                data: d,
            }
        }
        "windows" => {
            let d = non_empty(appdata).unwrap_or(home).join(APP_DIR);
            Dirs {
                config: d.clone(),
                data: d,
            }
        }
        _ => Dirs {
            config: xdg(xdg_config, &home, ".config").join(APP_DIR),
            data: xdg(xdg_data, &home, ".local/share").join(APP_DIR),
        },
    }
}

/// Whether this program is a test's. Cargo builds the game beside the tests with the same
/// features, as `7m` (its tests are `7m-` and a number): that one alone is none, so a program
/// under another name, or under none that can be told, keeps out of the player's folders.
#[cfg(any(test, feature = "test-folder"))]
fn is_a_test() -> bool {
    std::env::current_exe().map_or(true, |p| p.file_stem().is_none_or(|n| n != "7m"))
}

fn from_env() -> Dirs {
    #[cfg(any(test, feature = "test-folder"))]
    if is_a_test() {
        let d = std::env::temp_dir().join(format!("m7-unit-tests-{}", std::process::id()));
        return Dirs {
            config: d.clone(),
            data: d,
        };
    }
    #[cfg(target_arch = "wasm32")]
    {
        let d = PathBuf::from(APP_DIR);
        return Dirs {
            config: d.clone(),
            data: d,
        };
    }
    #[allow(unreachable_code)]
    {
        let v = std::env::var_os;
        resolve(
            std::env::consts::OS,
            v(HOME_ENV),
            v("HOME").or_else(|| v("USERPROFILE")),
            v("XDG_CONFIG_HOME"),
            v("XDG_DATA_HOME"),
            v("APPDATA"),
        )
    }
}

/// The folders for this run (resolved once).
pub fn dirs() -> &'static Dirs {
    static DIRS: OnceLock<Dirs> = OnceLock::new();
    DIRS.get_or_init(from_env)
}

/// The player's own folder of cars, `cars/<key>/car.ron` (`car_files`).
#[cfg(not(target_arch = "wasm32"))]
pub fn cars_dir() -> PathBuf {
    dirs().data.join("cars")
}

pub fn controls_file() -> PathBuf {
    controls_file_in(&dirs().config)
}

/// The controller's file under the folder `config`.
pub fn controls_file_in(config: &Path) -> PathBuf {
    config.join("controls.json")
}

/// `controls.json` as it was when the keys saved in it were moved to the player's keyboard file
/// (`controls::saved_keys`).
pub fn controls_before_file(config: &Path) -> PathBuf {
    config.join("controls-v1.json")
}

/// The player's own keyboard file under the folder `config` (`Dirs::config`), read if it is
/// there (`controls::settings`), as the three after it.
pub fn keyboard_file(config: &Path) -> PathBuf {
    config.join("controls").join("keyboard.json")
}

/// The player's own controller file.
pub fn controller_file(config: &Path) -> PathBuf {
    config.join("controls").join("controller.json")
}

/// The player's own file of the driving aids.
pub fn aids_file(config: &Path) -> PathBuf {
    config.join("controls").join("aids.json")
}

/// The player's own wheel file.
pub fn wheel_file(config: &Path) -> PathBuf {
    config.join("wheels").join("wheel.json")
}

/// The player's own file of who has which layout (`controls::players`).
pub fn players_file(config: &Path) -> PathBuf {
    config.join("controls").join("players.json")
}

pub fn setups_dir() -> PathBuf {
    dirs().data.join("setups")
}

pub fn telemetry_file() -> PathBuf {
    dirs().data.join("telemetry.csv")
}

/// One-time courtesy for players of pre-release builds: if `config` has no
/// `controls.json` yet and `legacy` (the old file in the working directory) exists, copy
/// it over. The old file is left where it is. Returns whether a copy was made.
pub fn migrate_controls(legacy: &Path, config: &Path) -> std::io::Result<bool> {
    let target = config.join("controls.json");
    if target.exists() || !legacy.is_file() {
        return Ok(false);
    }
    std::fs::create_dir_all(config)?;
    std::fs::copy(legacy, &target)?;
    Ok(true)
}

/// Startup: make sure the folders exist and migrate `./controls.json` if needed.
pub fn prepare() {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    let d = dirs();
    for p in [&d.config, &d.data] {
        if let Err(e) = std::fs::create_dir_all(p) {
            eprintln!("7m: cannot create {}: {e}", p.display());
        }
    }
    match migrate_controls(Path::new("controls.json"), &d.config) {
        Ok(true) => eprintln!(
            "7m: copied ./controls.json to {}",
            controls_file().display()
        ),
        Ok(false) => {}
        Err(e) => eprintln!(
            "7m: could not copy ./controls.json to {}: {e}",
            d.config.display()
        ),
    }
}

/// Human summary for the drawer and the log.
pub fn describe() -> String {
    let d = dirs();
    if cfg!(target_arch = "wasm32") {
        return format!("browser storage ({}/...)", d.data.display());
    }
    if d.config == d.data {
        format!("{}", d.data.display())
    } else {
        format!(
            "controls: {}\nsetups, telemetry: {}",
            d.config.display(),
            d.data.display()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn s(x: &str) -> Option<OsString> {
        Some(OsString::from(x))
    }

    #[test]
    fn platform_locations() {
        let m = resolve("macos", None, s("/Users/a"), None, None, None);
        assert_eq!(
            m.config,
            PathBuf::from("/Users/a/Library/Application Support/7m")
        );
        assert_eq!(m.data, m.config);

        let l = resolve("linux", None, s("/home/a"), None, None, None);
        assert_eq!(l.config, PathBuf::from("/home/a/.config/7m"));
        assert_eq!(l.data, PathBuf::from("/home/a/.local/share/7m"));

        let x = resolve("linux", None, s("/home/a"), s("/cfg"), s("/dat"), None);
        assert_eq!(x.config, PathBuf::from("/cfg/7m"));
        assert_eq!(x.data, PathBuf::from("/dat/7m"));
        // Relative XDG values are invalid per the spec and ignored; empty means unset.
        let r = resolve("linux", None, s("/home/a"), s("rel"), s(""), None);
        assert_eq!(r, l);

        let o = resolve("linux", s("/tmp/m7"), s("/home/a"), s("/cfg"), None, None);
        assert_eq!(o.config, PathBuf::from("/tmp/m7"));
        assert_eq!(o.data, PathBuf::from("/tmp/m7"));
        let o = resolve("macos", s("/tmp/m7"), s("/Users/a"), None, None, None);
        assert_eq!(o.data, PathBuf::from("/tmp/m7"));

        // iOS: HOME is the app's container.
        let i = resolve(
            "ios",
            None,
            s("/var/mobile/Containers/Data/Application/X"),
            None,
            None,
            None,
        );
        assert_eq!(
            i.config,
            PathBuf::from("/var/mobile/Containers/Data/Application/X/Documents/7m")
        );
        assert_eq!(i.data, i.config);
    }

    #[test]
    fn unit_tests_never_use_the_real_folders() {
        let d = dirs();
        assert!(d.config.starts_with(std::env::temp_dir()));
        assert!(d.data.starts_with(std::env::temp_dir()));
    }

    #[test]
    fn controls_migration_copies_once_and_keeps_the_original() {
        let root = std::env::temp_dir().join(format!("m7-migrate-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let legacy = root.join("old_controls.json");
        let config = root.join("config");
        // No legacy file: nothing happens.
        assert!(!migrate_controls(&legacy, &config).unwrap());
        assert!(!config.exists());
        std::fs::write(&legacy, "{\"version\": 1}").unwrap();
        assert!(migrate_controls(&legacy, &config).unwrap());
        assert_eq!(
            std::fs::read_to_string(config.join("controls.json")).unwrap(),
            "{\"version\": 1}"
        );
        assert!(legacy.exists());
        // Already there: never overwritten.
        std::fs::write(&legacy, "{\"version\": 2}").unwrap();
        assert!(!migrate_controls(&legacy, &config).unwrap());
        assert_eq!(
            std::fs::read_to_string(config.join("controls.json")).unwrap(),
            "{\"version\": 1}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

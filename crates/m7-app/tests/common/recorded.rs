//! The values the tests hold each car to and a command writes: a folder per car, `tests/recorded/<key>/`, so that a new car
//! adds files and changes none. Which cars there are, the cars' own folders say.

#![allow(dead_code)]

use super::folders;
use std::path::PathBuf;

/// The files one test writes and reads of every car.
pub struct Recorded {
    /// The variable that makes the test write them: a car's key, or `all`.
    pub var: &'static str,
    /// What cargo runs to do it.
    pub test: &'static str,
    pub files: &'static [&'static str],
}

pub const CONTROLS: Recorded = Recorded {
    var: "M7_RECORD_CONTROLS",
    test: "--bin 7m -- todays_shaping_is_reproduced --nocapture",
    files: &["controls_parity.json", "controls_values.txt"],
};
pub const DRAWN: Recorded = Recorded {
    var: "M7_RECORD_DRAWN",
    test: "--bin 7m -- what_each_car_draws --nocapture",
    files: &["drawn_digests.txt", "drawn_values.txt", "drawn_triangles.txt"],
};
pub const SELFTEST: Recorded = Recorded {
    var: "M7_RECORD_SELFTEST",
    test: "--test selftest_lines -- the_self_test_prints_the_saved_lines --nocapture",
    files: &["selftest_lines.txt"],
};

pub fn folder() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/recorded"))
}

impl Recorded {
    /// The cars whose files this run writes; none: it compares.
    pub fn asked(&self) -> Option<Vec<String>> {
        let want = std::env::var(self.var).ok()?;
        let mut keys: Vec<String> = folders::driven().into_iter().map(|f| f.key).collect();
        if want != "all" {
            assert!(keys.contains(&want), "{}={want}: a car's key or all ({})", self.var, keys.join(", "));
            keys = vec![want];
        }
        Some(keys)
    }

    /// A car's file, or how it is written where it is not there.
    pub fn read(&self, key: &str, file: &str) -> Result<String, String> {
        std::fs::read_to_string(folder().join(key).join(file)).map_err(|_| self.missing(key, file))
    }

    pub fn missing(&self, key: &str, file: &str) -> String {
        let Recorded { var, test, .. } = self;
        format!("{key} has no tests/recorded/{key}/{file}; on a Mac with Apple silicon: {var}={key} scripts/slot.py small cargo test --profile quick -p m7-app {test}")
    }

    /// Every car's lines in `file`, with what is missing.
    pub fn lines(&self, file: &str) -> (Vec<String>, Vec<String>) {
        let (mut lines, mut missing) = (Vec::new(), Vec::new());
        for f in folders::driven() {
            match self.read(&f.key, file) {
                Ok(text) => lines.extend(text.lines().map(str::to_string)),
                Err(e) => missing.push(e),
            }
        }
        (lines, missing)
    }

    /// Writes a car's file and says whether it changed.
    pub fn write(&self, key: &str, file: &str, lines: &[String]) {
        let text = lines.join("\n") + "\n";
        let same = self.read(key, file).is_ok_and(|was| was == text);
        println!("{key}/{file}: {}", if same { "as it was" } else { "written anew" });
        std::fs::create_dir_all(folder().join(key)).unwrap();
        std::fs::write(folder().join(key).join(file), text).unwrap();
    }
}

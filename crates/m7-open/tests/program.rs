//! The program itself: it bakes from a folder that is, line by line, the reviewed one, and from
//! no other, however whole its own list is.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The reviewed list and the sources, as the repository has them.
const LIST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/inputs/open.txt");
const SOURCES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/inputs/open.ron");

fn folder(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("m7-open-program-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn run(out: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_m7-open")).arg(out).args(args).output().unwrap()
}

#[test]
fn a_folder_that_was_not_reviewed_is_not_baked() {
    // A right file under a right line, in a region of the reviewed list and in one of its own.
    for path in ["busa/ground/x.tif", "new/ground/x.tif"] {
        let (at, out) = (folder("in"), folder("out"));
        let b = include_bytes!("data/plain.tif");
        std::fs::create_dir_all(at.join(path).parent().unwrap()).unwrap();
        std::fs::write(at.join(path), b).unwrap();
        std::fs::write(at.join(m7_inputs::LIST), format!("{path}\t{}\t{}\tLiDAR PAT\tCC BY 4.0\ta test\n", m7_inputs::sha256(b), b.len())).unwrap();
        let r = run(&out, &[at.to_str().unwrap(), LIST, SOURCES]);
        let said = String::from_utf8(r.stderr).unwrap();
        assert_eq!(r.status.code(), Some(1), "{said}");
        assert!(said.contains(&format!("{path}: not on the reviewed list")), "{said}");
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0, "something was written");
        // The reviewed files of a region it has are missed.
        assert_eq!(said.contains("missing: the reviewed list has it in this region"), path == "busa/ground/x.tif", "{said}");
    }
}

#[test]
fn what_is_asked_for_is_a_brick() {
    let r = run(&folder("bad"), &["nowhere", LIST, SOURCES, "4784"]);
    assert!(r.status.code() == Some(1) && String::from_utf8(r.stderr).unwrap().contains("4784: not a scene brick's cell"));
    let r = Command::new(env!("CARGO_BIN_EXE_m7-open")).arg("--help").output().unwrap();
    assert!(String::from_utf8(r.stderr).unwrap().starts_with("the CC Baker\n"));
}

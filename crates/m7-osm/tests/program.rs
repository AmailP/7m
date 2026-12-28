//! The program itself: it bakes from a folder that is, line by line, the reviewed one, and from
//! no other, however whole its own list is.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The reviewed list, the sources and the rules, as the repository has them.
const LIST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/inputs/osm.txt");
const SOURCES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/inputs/osm-sources.ron");
const RULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/inputs/osm-edits.json");

fn folder(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("m7-osm-program-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn run(out: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_m7-osm")).arg(out).args(args).output().unwrap()
}

#[test]
fn a_folder_that_was_not_reviewed_is_not_baked() {
    // A right file under a right line, in a region of the reviewed list and in one of its own.
    for path in ["coast/osm.json", "new/osm.json"] {
        let (at, out) = (folder("in"), folder("out"));
        let b = b"{\"osm3s\":{\"copyright\":\"www.openstreetmap.org\"},\"elements\":[]}";
        std::fs::create_dir_all(at.join(path).parent().unwrap()).unwrap();
        std::fs::write(at.join(path), b).unwrap();
        std::fs::write(at.join(m7_inputs::LIST), format!("{path}\t{}\t{}\tOpenStreetMap\tODbL 1.0\ta test\n", m7_inputs::sha256(b), b.len())).unwrap();
        let r = run(&out, &[at.to_str().unwrap(), LIST, SOURCES, RULES]);
        let said = String::from_utf8(r.stderr).unwrap();
        assert_eq!(r.status.code(), Some(1), "{said}");
        assert!(said.contains(&format!("{path}: not on the reviewed list")), "{said}");
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0, "something was written");
        // The reviewed files of a region it has are missed.
        assert_eq!(said.contains("missing: the reviewed list has it in this region"), path == "coast/osm.json", "{said}");
    }
}

#[test]
fn what_is_asked_for_is_a_brick() {
    let r = run(&folder("bad"), &["nowhere", LIST, SOURCES, RULES, "4784"]);
    assert!(r.status.code() == Some(1) && String::from_utf8(r.stderr).unwrap().contains("4784: not a scene brick's cell"));
    let r = Command::new(env!("CARGO_BIN_EXE_m7-osm")).arg("--help").output().unwrap();
    assert!(String::from_utf8(r.stderr).unwrap().starts_with("the ODbL Baker\n"));
}

#[test]
fn a_source_that_only_the_two_files_name_is_baked() {
    // This program, as it is built, with a list and a description of its own.
    let b: &[u8] = b"{\"osm3s\":{\"copyright\":\"The data is from www.openstreetmap.org.\"},\"elements\":[{\"type\":\"way\",\"id\":1,\"tags\":{\"highway\":\"primary\"},\"geometry\":[{\"lat\":46.0,\"lon\":11.5},{\"lat\":46.001,\"lon\":11.501}]}]}";
    let (at, by, out) = (folder("new-in"), folder("new-by"), folder("new-out"));
    std::fs::create_dir_all(at.join("new/roads/a.json").parent().unwrap()).unwrap();
    std::fs::write(at.join("new/roads/a.json"), b).unwrap();
    let (list, sources) = (by.join("list.txt"), by.join("sources.ron"));
    let write = |licence: &str| {
        let l = format!("new/roads/a.json\t{}\t{}\tAnother map\t{licence}\ta test\n", m7_inputs::sha256(b), b.len());
        let s = format!("[(name: \"Another map\", licence: \"{licence}\", credit: \"Another map: some people\", folders: [(\"map\", \"new/roads\")], says: [])]");
        std::fs::write(at.join(m7_inputs::LIST), &l).unwrap();
        std::fs::write(&list, &l).unwrap();
        std::fs::write(&sources, &s).unwrap();
        [l, s].map(|t| m7_inputs::sha256(t.as_bytes()))
    };
    let bake = || run(&out, &[at.to_str().unwrap(), list.to_str().unwrap(), sources.to_str().unwrap(), RULES]);
    // Under the other baker's licence it is refused, whatever both files say.
    write("CC BY 4.0");
    let r = bake();
    let said = String::from_utf8(r.stderr).unwrap();
    assert!(r.status.code() == Some(1) && said.contains("Another map: under 'CC BY 4.0', where this baker takes "), "{said}");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0, "something was written");
    let sums = write("ODbL 1.0");
    let r = bake();
    let said = String::from_utf8(r.stdout).unwrap();
    assert!(r.status.success(), "{said}{}", String::from_utf8(r.stderr).unwrap());
    assert!(sums.iter().all(|s| said.contains(&format!("SHA-256 {s}"))), "{said}");
    assert!(std::fs::read_dir(out.join("osm/11")).unwrap().count() > 0);
    assert!(std::fs::read_to_string(out.join("osm/LICENCE.txt")).unwrap().contains("\n- Another map: some people\n  Licence: ODbL 1.0.\n"));
}

/// The made-up area's folder, and what is given beside its files.
const MADE_UP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/made-up-area");

#[test]
fn an_area_no_program_knows_is_baked_with_its_rules() {
    let by = folder("area-by");
    let of = |p: &str| format!("{MADE_UP}/{p}");
    // (a set is written into a new folder)
    let bake = |rules: &str| run(&folder("area-out"), &[&of("osm"), &of("lists/osm.txt"), &of("lists/osm-sources.ron"), rules]);
    let own = of("lists/osm-edits.json");
    let r = bake(&own);
    let said = String::from_utf8(r.stdout).unwrap();
    assert!(r.status.success(), "{said}{}", String::from_utf8(r.stderr).unwrap());
    // It says which rule file it had, and has nothing to say of a rule.
    let text = std::fs::read_to_string(&own).unwrap();
    assert!(said.contains(&own) && said.contains(&m7_inputs::sha256(text.as_bytes())), "{said}");
    assert!(!said.contains(&format!("{own}: ")), "{said}");
    let told = |text: &str| {
        let p = by.join("osm-edits.json");
        std::fs::write(&p, text).unwrap();
        bake(p.to_str().unwrap())
    };
    // A rule about nothing in the map is a printed line.
    let r = told(&text.replace("\"lat\": 47.", "\"lat\": 48."));
    let said = String::from_utf8(r.stdout).unwrap();
    assert!(r.status.success() && said.lines().any(|l| l.contains("osm-edits.json: ") && l.contains("no house of the map in it")), "{said}");
    // A fault in the file stops the run and names the file.
    let r = told(&text.replace("7m:houses_in_rows", "7m:houses_in_row"));
    let said = String::from_utf8(r.stderr).unwrap();
    assert!(r.status.code() == Some(1) && said.contains("osm-edits.json: "), "{said}");
}

/// The rules of the repository are read whole.
#[test]
fn the_rules_in_use_are_right() {
    // (they are read before the input folder, which is not there)
    let r = run(&folder("rules"), &["nowhere", LIST, SOURCES, RULES]);
    let said = String::from_utf8(r.stderr).unwrap();
    assert!(r.status.code() == Some(1) && said.contains("nowhere") && !said.contains("osm-edits.json"), "{said}");
}

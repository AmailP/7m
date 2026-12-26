//! Every way past the list is shut, each fault named.

use m7_inputs::{apart, sha256, Form, Inputs, Source, LIST, README};
use std::path::PathBuf;

const GRID: Source = Source { name: "Some lidar", licence: "CC BY 4.0", form: Form::HeightGrid };
const HEIGHTS: &[u8] = b"ncols 1\nnrows 1\n5.0\n";
const MAP: &[u8] = b"{\"osm3s\":{\"copyright\":\"from www.openstreetmap.org.\"},\"elements\":[]}";

fn line(path: &str, b: &[u8]) -> String {
    format!("{path}\t{}\t{}\tSome lidar\tCC BY 4.0\ta test\n", sha256(b), b.len())
}

/// A folder of these files, and a list.
fn folder(name: &str, files: &[(&str, &[u8])], list: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("m7-inputs-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    for (f, b) in files {
        let f = p.join(f);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, b).unwrap();
    }
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join(LIST), list).unwrap();
    p
}

/// The faults of a folder whose reviewed list is its own.
fn faults(name: &str, files: &[(&str, &[u8])], list: &str) -> String {
    Inputs::open(&folder(name, files, list), &[GRID], list).unwrap_err()
}

#[test]
fn a_listed_folder_opens_and_reads() {
    let list = format!("# path, sum\n\n{}{}", line("b/one.asc", HEIGHTS), line("a/two.asc", HEIGHTS));
    let p = folder("good", &[("b/one.asc", HEIGHTS), ("a/two.asc", HEIGHTS), (README, b"words")], &list);
    let i = Inputs::open(&p, &[GRID], &list).unwrap();
    assert_eq!(i.regions(), ["b", "a"], "in the list's order");
    assert_eq!(i.bytes("b/one.asc").unwrap(), HEIGHTS);
    assert!(i.bytes("README.md").unwrap_err().contains("not on the list"));
    assert!(i.bytes("../x").is_err());
    // A file changed after the folder was opened is not read.
    std::fs::write(p.join("b/one.asc"), b"ncols 1\nnrows 1\n6.0\n").unwrap();
    assert!(i.bytes("b/one.asc").unwrap_err().contains("not the file on the list"));
}

#[test]
fn a_file_off_the_list_stops_it_and_is_named_by_its_content() {
    let l = line("a/one.asc", HEIGHTS);
    for (what, b) in [("an extract of the map", MAP), ("compiled by this project", b"M7BRICK\0...".as_slice()), ("a picture", b"\xff\xd8\xff\xe0"), ("no known form", b"hello"), ("compiled by this project", b"PK\x03\x04")] {
        let e = faults("extra", &[("a/one.asc", HEIGHTS), ("a/heights.asc", b)], &l);
        assert!(e.contains("a/heights.asc: not on the list") && e.contains(what), "{e}");
    }
    // Hidden files too, and a readme anywhere but at the top.
    assert!(faults("hidden", &[("a/one.asc", HEIGHTS), ("a/.x", b"x")], &l).contains("a/.x: not on the list"));
    assert!(faults("readme", &[("a/one.asc", HEIGHTS), ("a/README.md", b"x")], &l).contains("a/README.md: not on the list"));
}

#[test]
fn a_file_is_what_its_source_gives_whatever_its_name() {
    for b in [MAP, b"M7SCENE\0", b"\x89PNG", b"II*\0"] {
        let e = faults("form", &[("a/one.asc", b)], &line("a/one.asc", b));
        assert!(e.contains("where 'Some lidar' gives an ASCII grid of heights"), "{e}");
    }
}

#[test]
fn a_list_that_is_not_right_stops_it() {
    let f: &[(&str, &[u8])] = &[("a/one.asc", HEIGHTS)];
    let good = line("a/one.asc", HEIGHTS);
    for (list, says) in [
        (good.replace("Some lidar", "OpenStreetMap"), "its source is 'OpenStreetMap', which is none of this baker's (Some lidar)"),
        (good.replace("CC BY 4.0", "ODbL 1.0"), "under 'ODbL 1.0', this baker takes it under 'CC BY 4.0'"),
        (good.replace("a test", " "), "does not say where it comes from"),
        (good.replace("\ta test", ""), "set apart by tabs"),
        (good.replace("a/one.asc", "one.asc"), "not a file of a region's folder"),
        (good.replace("a/one.asc", "a/../one.asc"), "not a file of a region's folder"),
        (format!("{good}{good}"), "twice on the list"),
        (line("a/one.asc", b"other"), "not the file on the list"),
        (format!("{good}{}", line("a/two.asc", HEIGHTS)), "a/two.asc: on the list and not there"),
        (String::new(), "names no file"),
    ] {
        let e = faults("list", f, &list);
        assert!(e.contains(says), "{says}: {e}");
    }
    let none = folder("no-list", f, "");
    std::fs::remove_file(none.join(LIST)).unwrap();
    assert!(Inputs::open(&none, &[GRID], "").unwrap_err().contains("an input folder has a list"));
}

#[test]
fn the_list_is_held_to_the_reviewed_one() {
    let (a, b, c) = (line("a/one.asc", HEIGHTS), line("a/two.asc", HEIGHTS), line("b/one.asc", HEIGHTS));
    let p = folder("reviewed", &[("a/one.asc", HEIGHTS)], &a);
    assert!(Inputs::open(&p, &[GRID], "").unwrap_err().contains("not on the reviewed list"));
    assert!(Inputs::open(&p, &[GRID], &a.replace("a test", "elsewhere")).unwrap_err().contains("not on the reviewed list"));
    assert!(Inputs::open(&p, &[GRID], &format!("{a}{b}")).unwrap_err().contains("a/two.asc: missing"));
    // A region may be left out whole.
    assert!(Inputs::open(&p, &[GRID], &format!("{a}{c}")).is_ok());
}

#[test]
fn every_fault_is_named() {
    let e = faults("many", &[("a/one.asc", MAP), ("a/two", b"x")], &line("a/one.asc", MAP));
    assert!(e.contains("2 fault(s)") && e.contains("a/one.asc") && e.contains("a/two"), "{e}");
}

#[cfg(unix)]
#[test]
fn a_link_leads_nowhere() {
    let l = line("a/one.asc", HEIGHTS);
    let away = folder("away", &[("x/one.asc", HEIGHTS)], "");
    for (to, at) in [(away.join("x/one.asc"), "a/one.asc"), (away.join("x"), "a")] {
        let p = folder("link", &[], &l);
        if at.contains('/') {
            std::fs::create_dir_all(p.join("a")).unwrap();
        }
        std::os::unix::fs::symlink(&to, p.join(at)).unwrap();
        let e = Inputs::open(&p, &[GRID], &l).unwrap_err();
        assert!(e.contains(&format!("{at}: a link")), "{e}");
    }
}

#[test]
fn a_tiff_of_heights_and_one_of_a_photo() {
    // (count, type, value) of the tags for samples, bits and sample format, in either byte order.
    let tiff = |le: bool, tags: &[(u16, u32, u16)]| {
        let u2 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() }.to_vec();
        let u4 = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() }.to_vec();
        let mut b = if le { b"II".to_vec() } else { b"MM".to_vec() };
        b.extend([u2(42), u4(8), u2(tags.len() as u16)].concat());
        for t in tags {
            b.extend([u2(t.0), u2(3), u4(t.1), u2(t.2), u2(0)].concat());
        }
        b
    };
    for le in [true, false] {
        assert_eq!(Form::of(&tiff(le, &[(258, 1, 32), (277, 1, 1), (339, 1, 3)])), Form::HeightTiff);
        assert_eq!(Form::of(&tiff(le, &[(258, 1, 8)])), Form::Picture, "grey");
        assert_eq!(Form::of(&tiff(le, &[(258, 3, 200), (277, 1, 3)])), Form::Picture, "colours");
        assert_eq!(Form::of(&tiff(le, &[(258, 1, 32), (277, 1, 3), (339, 3, 200)])), Form::Picture, "colours as floats");
        assert_eq!(Form::of(&tiff(le, &[(258, 1, 32), (339, 1, 3)])[..30]), Form::Other, "cut short");
    }
    // The words that make an extract of the map come before its elements.
    assert_eq!(Form::of(MAP), Form::MapExtract);
    assert_eq!(Form::of(b"{\"elements\":[],\"osm3s\":{\"copyright\":\"www.openstreetmap.org\"}}"), Form::Other);
}

#[test]
fn the_order_is_the_reviewed_lists() {
    // Which of two regions has the word is part of what was reviewed.
    let (a, b) = (line("a/one.asc", HEIGHTS), line("b/one.asc", HEIGHTS));
    let p = folder("order", &[("a/one.asc", HEIGHTS), ("b/one.asc", HEIGHTS)], &format!("{b}{a}"));
    assert!(Inputs::open(&p, &[GRID], &format!("{b}{a}")).is_ok());
    assert!(Inputs::open(&p, &[GRID], &format!("{a}{b}")).unwrap_err().contains("not in the reviewed list's order"));
    // Two contents for one path on the reviewed list: neither is taken.
    assert!(Inputs::open(&p, &[GRID], &format!("{b}{a}{}", line("a/one.asc", b"other"))).unwrap_err().contains("stands twice"));
}

#[test]
fn the_readme_is_a_text() {
    let l = line("a/one.asc", HEIGHTS);
    for b in [MAP, HEIGHTS, b"M7SCENE\0", b"\x89PNG"] {
        assert!(faults("readme-form", &[("a/one.asc", HEIGHTS), (README, b)], &l).contains("README.md: not a text"));
    }
}

#[test]
fn what_is_written_is_never_an_input() {
    let p = folder("apart", &[("in/a/one.asc", HEIGHTS), ("out/x", b"x")], "");
    let ok = |t: &str| apart(&p.join(t), &p.join("in")).is_ok();
    assert!(apart(&p.join("open"), &p.join("open.part/in")).is_err() && apart(&p.join("open"), &p.join("open.part")).is_err());
    assert!(ok("out/open") && ok("new/open") && ok("in2/open"));
    assert!(!ok("in") && !ok("in/open") && !ok("in/new/open") && !ok("out/../in/open") && !ok("") && !ok("new/../in/open"));
}

//! Every way past the list is shut, each fault named.

use m7_inputs::{apart, described, sha256, Form, Inputs, Takes, LIST, README};
use std::path::PathBuf;

const GRID: Takes = Takes { licences: &["CC BY 4.0"], roles: &[("ground", Form::HeightTiff), ("far", Form::HeightTiff)], keys: &["scale"] };
const TEXT: &str = r#"// words
[(
    name: "Some lidar",
    licence: "CC BY 4.0",
    credit: "Some lidar: Some people, CC BY 4.0",
    folders: [("ground", "a"), ("ground", "b"), ("far", "a/far")],
    says: [],
)]"#;
/// The head of a TIFF of one 32-bit floating-point number to a pixel, a shade and no colour.
const HEIGHTS: &[u8] = b"II*\0\x08\0\0\0\x03\0\x02\x01\x03\0\x01\0\0\0\x20\0\0\0\x06\x01\x03\0\x01\0\0\0\x01\0\0\0\x53\x01\x03\0\x01\0\0\0\x03\0\0\0";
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
    Inputs::held_to(&folder(name, files, list), &GRID, TEXT, list).unwrap_err()
}

#[test]
fn a_listed_folder_opens_and_reads() {
    let list = format!("# path, sum\n\n{}{}", line("b/one.tif", HEIGHTS), line("a/two.tif", HEIGHTS));
    let p = folder("good", &[("b/one.tif", HEIGHTS), ("a/two.tif", HEIGHTS), (README, b"words")], &list);
    let i = Inputs::held_to(&p, &GRID, TEXT, &list).unwrap();
    assert_eq!(i.regions(), ["b", "a"], "in the list's order");
    assert_eq!(i.bytes("b/one.tif").unwrap(), HEIGHTS);
    assert!(i.bytes("README.md").unwrap_err().contains("not on the list"));
    assert!(i.bytes("../x").is_err());
    // A file changed after the folder was opened is not read.
    std::fs::write(p.join("b/one.tif"), [HEIGHTS, b"6"].concat()).unwrap();
    assert!(i.bytes("b/one.tif").unwrap_err().contains("not the file on the list"));
}

#[test]
fn a_file_off_the_list_stops_it_and_is_named_by_its_content() {
    let l = line("a/one.tif", HEIGHTS);
    for (what, b) in [("an extract of the map", MAP), ("compiled by this project", b"M7BRICK\0...".as_slice()), ("a picture", b"\xff\xd8\xff\xe0"), ("no known form", b"hello"), ("compiled by this project", b"PK\x03\x04")] {
        let e = faults("extra", &[("a/one.tif", HEIGHTS), ("a/heights.tif", b)], &l);
        assert!(e.contains("a/heights.tif: not on the list") && e.contains(what), "{e}");
    }
    // Hidden files too, and a readme anywhere but at the top.
    assert!(faults("hidden", &[("a/one.tif", HEIGHTS), ("a/.x", b"x")], &l).contains("a/.x: not on the list"));
    assert!(faults("readme", &[("a/one.tif", HEIGHTS), ("a/README.md", b"x")], &l).contains("a/README.md: not on the list"));
}

#[test]
fn a_file_is_what_its_source_gives_whatever_its_name() {
    for b in [MAP, b"M7SCENE\0", b"\x89PNG", b"II*\0", b"ncols 1\nnrows 1\n5.0\n"] {
        let e = faults("form", &[("a/one.tif", b)], &line("a/one.tif", b));
        assert!(e.contains("where 'Some lidar' gives a GeoTIFF of heights"), "{e}");
    }
}

#[test]
fn a_list_that_is_not_right_stops_it() {
    let f: &[(&str, &[u8])] = &[("a/one.tif", HEIGHTS)];
    let good = line("a/one.tif", HEIGHTS);
    for (list, says) in [
        (good.replace("Some lidar", "OpenStreetMap"), "its source is 'OpenStreetMap', which is none of this baker's (Some lidar)"),
        (good.replace("CC BY 4.0", "ODbL 1.0"), "under 'ODbL 1.0', this baker takes it under 'CC BY 4.0'"),
        (good.replace("a test", " "), "does not say where it comes from"),
        (good.replace("\ta test", ""), "set apart by tabs"),
        (good.replace("a/one.tif", "one.tif"), "not a file of a region's folder"),
        (good.replace("a/one.tif", "a/../one.tif"), "not a file of a region's folder"),
        (format!("{good}{good}"), "twice on the list"),
        (line("a/one.tif", b"other"), "not the file on the list"),
        (format!("{good}{}", line("a/two.tif", HEIGHTS)), "a/two.tif: on the list and not there"),
        (String::new(), "names no file"),
    ] {
        let e = faults("list", f, &list);
        assert!(e.contains(says), "{says}: {e}");
    }
    let none = folder("no-list", f, "");
    std::fs::remove_file(none.join(LIST)).unwrap();
    assert!(Inputs::held_to(&none, &GRID, TEXT, "").unwrap_err().contains("an input folder has a list"));
}

#[test]
fn the_list_is_held_to_the_reviewed_one() {
    let (a, b, c) = (line("a/one.tif", HEIGHTS), line("a/two.tif", HEIGHTS), line("b/one.tif", HEIGHTS));
    let p = folder("reviewed", &[("a/one.tif", HEIGHTS)], &a);
    assert!(Inputs::held_to(&p, &GRID, TEXT, "").unwrap_err().contains("not on the reviewed list"));
    assert!(Inputs::held_to(&p, &GRID, TEXT, &a.replace("a test", "elsewhere")).unwrap_err().contains("not on the reviewed list"));
    assert!(Inputs::held_to(&p, &GRID, TEXT, &format!("{a}{b}")).unwrap_err().contains("a/two.tif: missing"));
    // A region may be left out whole.
    assert!(Inputs::held_to(&p, &GRID, TEXT, &format!("{a}{c}")).is_ok());
}

#[test]
fn every_fault_is_named() {
    let e = faults("many", &[("a/one.tif", MAP), ("a/two", b"x")], &line("a/one.tif", MAP));
    assert!(e.contains("2 fault(s)") && e.contains("a/one.tif") && e.contains("a/two"), "{e}");
}

#[cfg(unix)]
#[test]
fn a_link_leads_nowhere() {
    let l = line("a/one.tif", HEIGHTS);
    let away = folder("away", &[("x/one.tif", HEIGHTS)], "");
    for (to, at) in [(away.join("x/one.tif"), "a/one.tif"), (away.join("x"), "a")] {
        let p = folder("link", &[], &l);
        if at.contains('/') {
            std::fs::create_dir_all(p.join("a")).unwrap();
        }
        std::os::unix::fs::symlink(&to, p.join(at)).unwrap();
        let e = Inputs::held_to(&p, &GRID, TEXT, &l).unwrap_err();
        assert!(e.contains(&format!("{at}: a link")), "{e}");
    }
}

#[test]
fn a_tiff_of_heights_and_one_of_a_photo() {
    // (tag, how many values, the value) for samples, bits, meaning and sample format, in either
    // byte order, as a TIFF and as a BigTIFF.
    let tiff = |le: bool, big: bool, tags: &[(u16, u64, u16)]| {
        let put = |v: u64, n: usize| if le { v.to_le_bytes()[..n].to_vec() } else { v.to_be_bytes()[8 - n..].to_vec() };
        let mut b = if le { b"II".to_vec() } else { b"MM".to_vec() };
        let wide = if big { 8 } else { 4 };
        b.extend(if big { [put(43, 2), put(8, 2), put(0, 2), put(16, 8), put(tags.len() as u64, 8)].concat() } else { [put(42, 2), put(8, 4), put(tags.len() as u64, 2)].concat() });
        // (three values do not fit in a TIFF's entry: they stand behind the directory)
        let end = b.len() + tags.len() * (4 + 2 * wide);
        for t in tags {
            let v = if t.1 as usize * 2 > wide { put(end as u64, wide) } else { [put(t.2 as u64, 2), vec![0; wide - 2]].concat() };
            b.extend([put(t.0 as u64, 2), put(3, 2), put(t.1, wide), v].concat());
        }
        b.extend([put(32, 2), put(32, 2), put(32, 2)].concat());
        b
    };
    for (le, big) in [(true, false), (false, false), (true, true), (false, true)] {
        let of = |tags: &[(u16, u64, u16)]| Form::of(&tiff(le, big, tags));
        assert_eq!(of(&[(258, 1, 32), (262, 1, 1), (277, 1, 1), (339, 1, 3)]), Form::HeightTiff);
        assert_eq!(of(&[(258, 1, 16), (262, 1, 1), (339, 1, 2)]), Form::HeightTiff, "whole numbers");
        assert_eq!(of(&[(258, 1, 16), (262, 1, 0)]), Form::HeightTiff, "whole numbers without a sign");
        assert_eq!(of(&[(258, 3, 32), (262, 1, 1), (277, 1, 3)]), Form::HeightTiff, "several bands of numbers");
        assert_eq!(of(&[(258, 1, 8), (262, 1, 1)]), Form::Picture, "grey");
        assert_eq!(of(&[(258, 3, 32), (262, 1, 2), (277, 1, 3)]), Form::Picture, "colours");
        assert_eq!(of(&[(258, 1, 32), (339, 1, 3)]), Form::Picture, "nothing says that they are no colours");
        assert_eq!(Form::of(&tiff(le, big, &[(258, 1, 32), (262, 1, 1), (339, 1, 3)])[..34]), Form::Other, "cut short");
    }
    assert_eq!(Form::of(b"# outlines, UTM zone 33\nH1\t1 2,3 4,5 6\n"), Form::Outlines);
    assert_eq!(Form::of(b"H1\t1 2,3 4,5 6\n"), Form::Other, "outlines that do not say so");
    // The words that make an extract of the map come before its elements.
    assert_eq!(Form::of(MAP), Form::MapExtract);
    assert_eq!(Form::of(b"{\"elements\":[],\"osm3s\":{\"copyright\":\"www.openstreetmap.org\"}}"), Form::Other);
}

#[test]
fn the_order_is_the_reviewed_lists() {
    // Which of two regions has the word is part of what was reviewed.
    let (a, b) = (line("a/one.tif", HEIGHTS), line("b/one.tif", HEIGHTS));
    let p = folder("order", &[("a/one.tif", HEIGHTS), ("b/one.tif", HEIGHTS)], &format!("{b}{a}"));
    assert!(Inputs::held_to(&p, &GRID, TEXT, &format!("{b}{a}")).is_ok());
    assert!(Inputs::held_to(&p, &GRID, TEXT, &format!("{a}{b}")).unwrap_err().contains("not in the reviewed list's order"));
    // Two contents for one path on the reviewed list: neither is taken.
    assert!(Inputs::held_to(&p, &GRID, TEXT, &format!("{b}{a}{}", line("a/one.tif", b"other"))).unwrap_err().contains("stands twice"));
}

#[test]
fn the_readme_is_a_text() {
    let l = line("a/one.tif", HEIGHTS);
    for b in [MAP, HEIGHTS, b"M7SCENE\0", b"\x89PNG"] {
        assert!(faults("readme-form", &[("a/one.tif", HEIGHTS), (README, b)], &l).contains("README.md: not a text"));
    }
}

#[test]
fn what_is_written_is_never_an_input() {
    let p = folder("apart", &[("in/a/one.tif", HEIGHTS), ("out/x", b"x")], "");
    let ok = |t: &str| apart(&p.join(t), &p.join("in")).is_ok();
    assert!(apart(&p.join("open"), &p.join("open.part/in")).is_err() && apart(&p.join("open"), &p.join("open.part")).is_err());
    assert!(ok("out/open") && ok("new/open") && ok("in2/open"));
    assert!(!ok("in") && !ok("in/open") && !ok("in/new/open") && !ok("out/../in/open") && !ok("") && !ok("new/../in/open"));
}

#[test]
fn a_source_is_what_its_description_says() {
    let s = described(TEXT, &GRID).unwrap();
    let folders: Vec<(&str, &str)> = s[0].folders.iter().map(|f| (f.role.as_str(), f.path.as_str())).collect();
    assert_eq!((s.len(), s[0].name.as_str(), folders), (1, "Some lidar", vec![("ground", "a"), ("ground", "b"), ("far", "a/far")]));
    assert_eq!((s[0].says("scale"), described(&TEXT.replace("says: []", "says: [(\"scale\", \"0.1\")]"), &GRID).unwrap()[0].says("scale")), (None, Some("0.1")));
    // A file is what its own folder is, not the one above.
    let l = line("a/far/one.tif", HEIGHTS);
    let i = Inputs::held_to(&folder("roles", &[("a/far/one.tif", HEIGHTS)], &l), &GRID, TEXT, &l).unwrap();
    assert_eq!((i.entries()[0].role.as_str(), i.sources()[i.entries()[0].source].name.as_str()), ("far", "Some lidar"));
    let l = line("a/deep/one.tif", HEIGHTS);
    assert!(faults("deep", &[("a/deep/one.tif", HEIGHTS)], &l).contains("a/deep/one.tif: in no folder of 'Some lidar' (a, b, a/far)"));
}

#[test]
fn a_description_that_is_not_right_stops_it() {
    for (from, to, says) in [
        (r#"licence: "CC BY 4.0""#, r#"licence: "ODbL 1.0""#, "Some lidar: under 'ODbL 1.0', where this baker takes CC BY 4.0"),
        (r#"licence: "CC BY 4.0","#, "", "missing field"),
        (r#"credit: "Some lidar: Some people, CC BY 4.0""#, r#"credit: """#, "its credit does not name it"),
        ("Some lidar: Some", "Some", "its credit does not name it"),
        (r#""b""#, r#""a""#, "a: described twice"),
        (r#""b""#, r#""../b""#, "not a folder of the input folder"),
        (r#""b""#, r#""b/""#, "not a folder of the input folder"),
        (r#"("ground", "b")"#, r#"("roads", "b")"#, "Some lidar: roads: not a kind of folder this baker knows"),
        ("says: []", r#"says: [("colour", "1")]"#, "Some lidar: colour: not a word this baker knows"),
        ("says: []", r#"says: [("scale", "1"), ("scale", "1")]"#, "scale: said twice"),
        ("says: []", r#"says: [], more: 1"#, "more"),
        (r#"name: "Some lidar""#, r#"name: """#, "no name for a source"),
        (")]", r#"), (name: "Some lidar", licence: "CC BY 4.0", credit: "Some lidar: Some people", folders: [("ground", "c")], says: [])]"#, "Some lidar: described twice"),
        (")]", r#"), (name: "Other", licence: "CC BY 4.0", credit: "Some lidar: Some people", folders: [], says: [])]"#, "Other: no folder"),
        (TEXT, "[]", "names no source"),
        (TEXT, "", "the sources' description: "),
    ] {
        assert!(TEXT.contains(from), "{from}");
        let e = described(&{
            // (the last: a bracket closes more than the file)
            let at = TEXT.rfind(from).unwrap();
            [&TEXT[..at], to, &TEXT[at + from.len()..]].concat()
        }, &GRID).unwrap_err();
        assert!(e.contains(says), "{says}: {e}");
    }
}

#[test]
fn the_list_and_the_description_are_files_outside_the_folder() {
    let l = line("a/one.tif", HEIGHTS);
    let p = folder("papers", &[("a/one.tif", HEIGHTS)], &l);
    let by = folder("papers-by", &[("list.txt", l.as_bytes()), ("sources.ron", TEXT.as_bytes())], "");
    let i = Inputs::open(&p, &GRID, &by.join("list.txt"), &by.join("sources.ron")).unwrap();
    // The run says what it was held to.
    for (f, b) in [("list.txt", l.as_bytes()), ("sources.ron", TEXT.as_bytes())] {
        assert!(i.summary().contains(&format!("held to {}, SHA-256 {}", by.join(f).display(), sha256(b))), "{}", i.summary());
    }
    // What goes out with the bricks names every source, once.
    let text = "Data:\n- Some lidar: Some\n  people, CC BY 4.0\n";
    assert_eq!(i.licence(text), text);
    // (the first words of another's entry are not its own)
    assert!(i.licence(&text.replace("4.0", "4.0 and others")).contains("also hold"));
    assert_eq!(i.licence("Data:\n"), "Data:\n\nThey also hold data from:\n\n- Some lidar: Some people, CC BY 4.0\n  Licence: CC BY 4.0.\n  Modified: brought into these objects, as this text says of the others.\n");
    // Its own list does not approve it.
    let e = Inputs::open(&p, &GRID, &p.join(LIST), &by.join("sources.ron")).unwrap_err();
    assert!(e.contains("lie one inside the other"), "{e}");
    let e = Inputs::open(&p, &GRID, &by.join("none.txt"), &by.join("sources.ron")).unwrap_err();
    assert!(e.contains("none.txt"), "{e}");
}

#[test]
fn a_shapefile_is_told_by_the_length_it_gives() {
    let mut shp = vec![0u8; 100];
    shp[..4].copy_from_slice(&9994u32.to_be_bytes());
    shp[24..28].copy_from_slice(&50u32.to_be_bytes());
    // (one field of 4 letters, two rows)
    let mut dbf = vec![0u8; 65 + 2 * 5];
    (dbf[0], dbf[4], dbf[8], dbf[10]) = (3, 2, 65, 5);
    for mut f in [shp, dbf] {
        assert_eq!(Form::of(&f), Form::Shapes);
        f.extend([26, 26]);
        assert_eq!(Form::of(&f), Form::Other, "longer than it says");
        f.truncate(60);
        assert_eq!(Form::of(&f), Form::Other, "cut short");
    }
}

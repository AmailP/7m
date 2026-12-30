//! The game's own cars for the tests that go through all of them: the folders of `assets/cars`, so that a new car is in these
//! tests by being there. The game's part of a file is not the physics' to read: what is needed of it is found in the text.
#![allow(dead_code)]

use std::path::PathBuf;

/// A car that is driven: its folder's name, the name it is shown by, and its place among the cars.
pub struct Folder {
    pub key: String,
    pub label: String,
    order: u32,
}

pub fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/cars"))
}

fn text(folder: &std::path::Path) -> String {
    let file = folder.join("car.ron");
    std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}

/// Every folder's name and the text of its file.
fn texts() -> Vec<(String, String)> {
    let all = std::fs::read_dir(path()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir());
    all.map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), text(&p))).collect()
}

fn is_driven(text: &str) -> bool {
    text.contains("\n    physics: (")
}

/// The cars that are driven, in their order.
pub fn driven() -> Vec<Folder> {
    let mut all: Vec<Folder> = (texts().into_iter().filter(|(_, text)| is_driven(text)))
        .map(|(key, text)| {
            let game = &text[text.find("\n    game: (").unwrap_or_else(|| panic!("{key}: no game: part"))..];
            let after = |what: &str| -> &str {
                let at = game.find(&format!("\n        {what}")).unwrap_or_else(|| panic!("{key}: no {what} in its game: part"));
                &game[at + 9 + what.len()..]
            };
            let label = after("label: \"").split('"').next().unwrap().to_string();
            let order = after("order: ").split(',').next().unwrap().parse().unwrap();
            Folder { key, label, order }
        })
        .collect();
    // (Two of one place by their keys, as the game does.)
    all.sort_by(|a, b| (a.order, &a.key).cmp(&(b.order, &b.key)));
    all
}

/// The names of the folders whose vehicle is only parked.
pub fn only_parked() -> Vec<String> {
    texts().into_iter().filter(|(_, text)| !is_driven(text)).map(|(key, _)| key).collect()
}

/// How many kinds the folders park: those only parked, and the cars that are parked too.
pub fn parked_kinds() -> usize {
    texts().iter().filter(|(_, text)| text.contains("\n        parked: (")).count()
}

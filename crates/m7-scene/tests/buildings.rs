//! Every scene brick of the set (`M7_WORLD`, a folder of format v11) reads with as many
//! buildings as `buildings.txt` records: the map's and those only the lidar has, each counted
//! in the brick that holds its middle. Without `M7_WORLD` nothing is checked: the set is held
//! by a run on it (`docs/world-publishing.md`).

use m7_scene::bricks::{self, Kind, List, Object};
use m7_scene::geo::Tangent;
use m7_scene::s2frame::S2Frame;
use m7_scene::{shapes, Scene};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How many buildings each brick of `folder` (the format's folder, or the one that holds it)
/// has, by the brick's token.
fn counts(folder: &Path) -> Result<BTreeMap<String, usize>, String> {
    let inner = folder.join(bricks::FOLDER);
    let root = if inner.is_dir() {
        inner
    } else {
        folder.to_path_buf()
    };
    let read = |rel: &str| {
        std::fs::read(root.join(rel)).map_err(|e| format!("{}: {e}", root.join(rel).display()))
    };
    let mut out = BTreeMap::new();
    for area in bricks::index_of(&read(bricks::INDEX)?)? {
        let list = List::from_bytes(&read(&List::path(area))?)?;
        for r in list.rows.iter().filter(|r| r.kind == Kind::Brick) {
            let object = Object::from_bytes(&read(&r.path())?)?;
            let s = Scene::from_bytes(
                object
                    .get(b"SCEN")
                    .ok_or(format!("{}: no scene", r.path()))?,
            )?;
            let at = s.world.frame.ok_or(format!("{}: no frame", r.path()))?;
            let f = S2Frame::of(&Tangent::cells(at.lat0, at.lon0));
            let here = |c: [f64; 2]| f.cell(c[0], c[1], r.cell().level) == r.cell();
            out.insert(
                r.cell().token(),
                s.buildings
                    .iter()
                    .filter(|b| here(shapes::centroid(&b.pts)))
                    .count(),
            );
        }
    }
    Ok(out)
}

#[test]
fn every_brick_has_as_many_buildings_as_recorded() {
    let Some(set) = std::env::var_os("M7_WORLD").map(PathBuf::from) else {
        eprintln!("skipped: no set of scene bricks (M7_WORLD)");
        return;
    };
    let mut found = counts(&set).unwrap();
    let mut wrong = Vec::new();
    for l in include_str!("buildings.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let (token, n) = l.split_once(' ').unwrap();
        let n: usize = n.trim().parse().unwrap();
        match found.remove(token) {
            Some(d) if d == n => {}
            Some(d) => wrong.push(format!("brick {token}: {d} buildings, {n} recorded")),
            None => wrong.push(format!("brick {token}: not in the set")),
        }
    }
    wrong.extend(
        found
            .iter()
            .map(|(token, n)| format!("brick {token}: {n} buildings, no line in buildings.txt")),
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

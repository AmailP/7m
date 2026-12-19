//! The world scene's felt tiles answer as the whole area does (the design's "tile equals
//! whole", docs/superpowers/specs/2026-12-19-world-scene-design.md, 11.2): every tile of
//! the baked Busa area, written and read back, against the whole area, at points every
//! `M7_CUT_STEP` m (default 7) over its cell and every 0.5 m along its edges, bit for bit.
//! Needs `world-busa.m7scene` (`m7-bake --world busa`) in `$M7_SCENES` or `assets/scenes`;
//! skipped without it. The Busa has no railway and no bridge groups: the same check runs
//! on `tusa-cefalu.m7scene` (railway, level crossings, bridges side by side), given a world
//! frame at its origin for the partition (its metres are UTM grid metres, which the cut
//! does not care about: a frame only decides which cell a point is in).

use m7_scene::world;
use m7_scene::{Scene, SceneTerrain};

fn load(file: &str) -> Option<(Scene, Vec<u8>)> {
    let dirs = [std::env::var("M7_SCENES").ok(), Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/scenes").to_string())];
    let p = dirs.into_iter().flatten().map(|d| std::path::PathBuf::from(d).join(file)).find(|p| p.is_file())?;
    let b = std::fs::read(&p).ok()?;
    Some((Scene::from_bytes(&b).expect(file), b))
}

#[test]
fn tiles_answer_as_the_whole_area() {
    let Some((whole, bytes)) = load("world-busa.m7scene") else {
        eprintln!("world-busa.m7scene not found: skipped");
        return;
    };
    check(&whole, &bytes, 104);
}

#[test]
fn tiles_answer_as_the_whole_area_along_the_railway() {
    let Some((mut whole, _)) = load("tusa-cefalu.m7scene") else {
        eprintln!("tusa-cefalu.m7scene not found: skipped");
        return;
    };
    let t = m7_scene::geo::Tangent::new(whole.origin_latlon[0], whole.origin_latlon[1]);
    let f = m7_scene::s2frame::S2Frame::of(&t);
    whole.world.frame = Some(m7_scene::format::FrameRec { lat0: t.lat0, lon0: t.lon0, ne: t.ne, nn: t.nn, p0: f.p0, ex: f.ex, ez: f.ez });
    assert!(!whole.railway.is_empty() && !whole.bridge_groups.is_empty());
    let bytes = whole.to_bytes();
    check(&whole, &bytes, 1);
}

fn check(whole: &Scene, bytes: &[u8], at_least: usize) {
    let whole = whole.clone();
    let step: f64 = std::env::var("M7_CUT_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(7.0);
    let t0 = std::time::Instant::now();
    let wt = SceneTerrain::new(&whole);
    let cells = world::tile_cells(&whole);
    eprintln!("{}: {} tiles, {} railway lines, {} bridge groups; the whole area's surface in {:.2} s", whole.name, cells.len(), whole.railway.len(), whole.bridge_groups.len(), t0.elapsed().as_secs_f64());
    // (the Busa: 104 cells meet the lidar window; the frame's grid, turned against it,
    // reaches a few more)
    assert!(cells.len() >= at_least, "{}", cells.len());
    let sum = world::file_checksum(bytes);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(12);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&cell) = cells.get(k) else { break };
                let file = world::cut(&whole, cell, "busa", sum).to_bytes();
                let object = world::object_bytes(&file);
                let back = Scene::from_bytes(&world::object_scene_file(&object).unwrap()).unwrap();
                let tb = std::time::Instant::now();
                let tt = SceneTerrain::new(&back);
                let build = tb.elapsed().as_secs_f64();
                let c = world::compare(&wt, &back, &tt, cell, step, 0.5);
                results.lock().unwrap().push((cell, file.len(), object.len(), build, c));
            });
        }
    });
    let mut r = results.into_inner().unwrap();
    r.sort_by_key(|x| x.0);
    let points: usize = r.iter().map(|x| x.4.points).sum();
    let differ: usize = r.iter().map(|x| x.4.differ).sum();
    let mut raw: Vec<usize> = r.iter().map(|x| x.1).collect();
    let mut obj: Vec<usize> = r.iter().map(|x| x.2).collect();
    let mut build: Vec<f64> = r.iter().map(|x| x.3).collect();
    raw.sort();
    obj.sort();
    build.sort_by(f64::total_cmp);
    let mb = |v: usize| v as f64 / 1e6;
    eprintln!(
        "tiles: scene files {:.2} / {:.2} / {:.2} MB (smallest / median / largest), {:.1} MB in all; objects {:.2} / {:.2} / {:.2} MB, {:.1} MB in all; surface built in {:.0} / {:.0} ms (median / largest)",
        mb(raw[0]), mb(raw[raw.len() / 2]), mb(raw[raw.len() - 1]), mb(raw.iter().sum()),
        mb(obj[0]), mb(obj[obj.len() / 2]), mb(obj[obj.len() - 1]), mb(obj.iter().sum()),
        build[build.len() / 2] * 1e3, build[build.len() - 1] * 1e3
    );
    eprintln!("{points} points compared in {:.0} s, {differ} differ", t0.elapsed().as_secs_f64());
    for (cell, _, _, _, c) in r.iter().filter(|x| x.4.differ > 0) {
        eprintln!("tile {cell}: {} of {} points differ", c.differ, c.points);
        for l in &c.first {
            eprintln!("  {l}");
        }
    }
    assert_eq!(differ, 0);
}

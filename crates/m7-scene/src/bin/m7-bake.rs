//! `m7-bake [--scene NAME] [DATA_DIR] [OUT_FILE|OUT_DIR] [--region R] [--features FILE] [--lidar DIR] [--views DIR]`
//!
//! Bake a scene (`tusa-cefalu`, the default, or `busa`; see `bake::spec`) from its raw
//! data folder (default `data/NAME`) into one `.m7scene` file (default
//! `assets/scenes/NAME.m7scene`; given a folder, `NAME.m7scene` in it). `--region R` bakes
//! only a box of the scene (`bake::region`): R is a preset of the spec (`village` or
//! `cefalu` for tusa-cefalu) or `X0,Z0,X1,Z1` in the metres of the baked scene
//! (as the game shows them; a preset is written in UTM metres about the scene's origin); the result is written under
//! the region's own scene name (`tusa-village`, `cefalu-town`; a box: `tusa-village`),
//! never the full scene's. Its railway takes its level from
//! the full scene baked before (`--reference FILE`, default `NAME.m7scene` beside the output
//! or in `assets/scenes`). The hand-placed features come from the scene's feature file
//! (`--features FILE`, default `crates/m7-scene/features/NAME.ron`, `bake::feature_file`);
//! its parking rows are written beside the scene (`NAME.parking.json`) for the game.
//! `--bricks CELL,CELL` bakes the ground round those scene bricks only (S2 cells of level 11
//! by token; `bake::region::bricks_window`), written as `NAME-bricks.m7scene` with their list
//! beside it (`NAME-bricks.bricks`): what `7m --bake-world` cuts those bricks from, each with
//! the same bytes as from the whole scene's bake. Not a scene to drive.
//! A data folder whose tracked inputs (`data/NAME` in the repository) differ is refused
//! (`bake::input::check_tracked`); `--own-inputs` bakes from it all the same.
//! `--count-buildings DIR` compares the map's buildings with those of the scene bricks in
//! `DIR`, brick by brick (`bake::count`).
//! `--info FILE` describes a baked scene; `--osm-content DATA_DIR` prints the content
//! checksums of a data folder's OSM files (`bake::input::osm_content`), as its
//! `window.json` lists them under `osm_content`.
//! `--lidar DIR` takes the lidar tiles from `DIR/dtm` and
//! `DIR/dsm_first` instead of the folders `window.json` names. `--views DIR` also writes
//! orthophoto views with the baked road edges, guard rails and railway drawn on top.
//! Orthophoto measurements (`bake::ocache`): with the tiles in `DATA_DIR/ortho` they are
//! taken on them and checked against the cache `crates/m7-scene/measurements/NAME.txt`
//! (`--ortho-cache FILE` for another); `--write-ortho-cache` (re)writes the cache (with
//! `--region`, the region's own section); without the tiles, or with `--no-ortho`, they come
//! from the cache, and `--ortho-cache-nearest` lets a value missing from it be the nearest
//! cached one within 3 m, else no photo (an approximate bake, reported; without it the bake
//! fails, naming the value).
//! `--scene NAME` bakes a scene in the metres its scene bricks use: the frame of its
//! level-5 cell from the cell's centre, its grids on whole multiples of 256 m
//! (`bake::Options::cells`), its ground as measured written beside it (`NAME.heights`,
//! `bake::Baked::heights`). The one file is the scene pack's, and what the bricks are cut
//! from (`7m --bake-world NAME.m7scene`).
//! `--watch` keeps running after the bake and bakes again whenever the feature file or the
//! data folder's `osm.json`, `osm_extra.json` or `window.json` change, reading the lidar and
//! the OSM again only when those changed (`bake::InputCache`); every file is written whole
//! through a temporary file, so a program reading it never reads half.
//! `--compare-sitr` (comparison only) also compares the lidar terrain model with the old
//! regional model `dem_2m.tif` if it is in the data folder (with `--views`, also a map of
//! the differences).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("usage: m7-bake [--scene tusa-cefalu|busa|etna] [DATA_DIR] [OUT_FILE|OUT_DIR] [--region PRESET|X0,Z0,X1,Z1 [--reference FULL.m7scene]] [--bricks CELL,CELL] [--features FILE.ron] [--lidar DIR] [--views DIR] [--compare-sitr] [--write-ortho-cache | --no-ortho [--ortho-cache-nearest]] [--ortho-cache FILE] [--map-out DIR] [--watch]\n       m7-bake --info FILE.m7scene | --osm-content DATA_DIR | --count-buildings BRICKS_DIR [--scene NAME] [DATA_DIR] [--but WAY,WAY]\n  defaults: data/NAME assets/scenes/NAME.m7scene (NAME: --scene, else the data folder's name if it is a scene, else tusa-cefalu)\n  --scene: written with the ground as measured beside it (NAME.heights): the scene pack's file, and what the scene bricks are cut from (`7m --bake-world NAME.m7scene`); in metres of the frame of its level-5 cell\n  --region: bake only that box (presets for tusa-cefalu: village -> tusa-village, cefalu -> cefalu-town; a box, in the scene's metres -> tusa-village)\n  --bricks: bake only the ground round these scene bricks (S2 cells of level 11 by token, such as 478210c), written as NAME-bricks.m7scene for `7m --bake-world` to cut them from\n  --features: the hand-placed features (default crates/m7-scene/features/NAME.ron)\n  --write-ortho-cache: write the orthophoto measurements to the cache (default crates/m7-scene/measurements/NAME.txt; --ortho-cache FILE)\n  --no-ortho: bake from that cache even with the orthophoto tiles there (without them, it always does)\n  --own-inputs: bake from a data folder whose window, photo list or map differ from the repository's data/NAME (refused without it; with --watch asked at the start only); a map file with a checksum in the folder's window.json is held to that too\n  --map-out: after the bake, write the map's own folder of the scene bricks too (DIR/osm/, as `m7-osm DIR DATA_DIR` does from the map's files alone; DIR/osm must not be there yet; with --watch, after the first bake only)\n  --count-buildings: the map's buildings against those of a folder of scene bricks, brick by brick; ends with an error naming those missing and counting those whose brick is not in the folder (--but: ways known to lie on a road)\n  --watch: keep running and bake again whenever the feature file or the OSM extracts or window.json change (the file is replaced whole)");
        return;
    }
    const OPTIONS: [&str; 21] = [
        "--bricks", "--but", "--compare-sitr", "--count-buildings", "--features", "--info", "--lidar", "--map-out", "--no-ortho", "--ortho-cache", "--ortho-cache-nearest",
        "--osm-content", "--own-inputs", "--reference", "--region", "--scene", "--views", "--views-of", "--watch", "--write-ortho-cache", "--help",
    ];
    if let Some(a) = args.iter().find(|a| a.starts_with("--") && !OPTIONS.contains(&a.as_str())) {
        eprintln!("m7-bake: unknown option {a} (--help lists them)");
        std::process::exit(2);
    }
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned());
    if let Some(f) = opt("--info") {
        let read = || -> Result<m7_scene::format::Scene, String> {
            let b = std::fs::read(&f).map_err(|e| format!("{f}: {e}"))?;
            m7_scene::format::Scene::from_bytes(&b)
        };
        match read() {
            Ok(s) => {
                let g = &s.grid;
                println!("{}: {} ({})", f, s.name, s.title);
                println!("start {:?}, origin utm {:?} latlon {:?}", s.start, s.origin_utm, s.origin_latlon);
                println!("terrain lattice {} x {} nodes at {} m, {} of {} tiles of {} m present; far field {} x {} at {} m", g.nx, g.nz, g.cell, g.tile_count(), g.tx * g.tz, g.tile as f64 * g.cell, g.far.nx, g.far.nz, g.far.cell);
                println!("roads {}, samples {}, trees {}, buildings {}, structures {}, patches {}, props {}, places {}", s.roads.len(), s.roads.iter().map(|r| r.samples.len()).sum::<usize>(), s.trees.len(), s.buildings.len(), s.structures.len(), s.patches.len(), s.props.len(), s.places.len());
                println!("sea: {}; lakes and reservoirs: {}", if s.has_sea() { format!("at {} m", s.sea_level) } else { "none".into() }, s.waters.len());
                println!("drawing rules {}: {}", s.drawing, if s.drawing >= m7_scene::format::DRAWING_TOWN { "the town work's look" } else { "the drawing of before the town work (any file of format v8 or older, and scenes baked without it)" });
                for w in &s.waters {
                    println!("  water {} at {:.2} m", w.name, w.level);
                }
                for p in &s.places {
                    println!("  place {} ({}) at s = {:.0} m, at {:.0},{:.0}", p.name, p.kind, p.s, p.p[0], p.p[1]);
                }
                if let Some(fr) = &s.world.frame {
                    if m7_scene::s2frame::S2Frame::of(&m7_scene::geo::Tangent::of_cell(m7_scene::s2cell::Cell::of_latlon(fr.lat0, fr.lon0, m7_scene::geo::FRAME_LEVEL))).p0 == fr.p0 {
                        println!("world frame: the level-5 cell's, touching the earth at {:.6}, {:.6} (its centre; scene bricks, v11)", fr.lat0, fr.lon0);
                    } else {
                        println!("world frame at {:.6}, {:.6}", fr.lat0, fr.lon0);
                    }
                }
                if let Some(t) = &s.world.tile {
                    let c = m7_scene::s2cell::Cell { face: t.face, level: t.level, i: t.i, j: t.j };
                    println!("tile {c} of area {} (margin {} m, cut from {:016x}); {} road pieces, {} of them cut", t.area, t.margin, t.bake, s.world.roads.len(), s.world.roads.iter().filter(|r| r.cut != 0).count());
                }
            }
            Err(e) => eprintln!("m7-bake: {e}"),
        }
        return;
    }
    if let Some(d) = opt("--osm-content") {
        // The content checksums of a data folder's OSM files, as `osm_content` in its
        // window.json lists them.
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&d)
            .unwrap_or_else(|e| panic!("{d}: {e}"))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("osm") && n.ends_with(".json")))
            .collect();
        files.sort();
        for p in files {
            match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|e| e.to_string())) {
                Ok(v) => println!("\"{}\": \"{:016x}\"", p.file_name().unwrap().to_string_lossy(), m7_scene::bake::input::osm_content(&v)),
                Err(e) => eprintln!("m7-bake: {}: {e}", p.display()),
            }
        }
        return;
    }
    if let Some(f) = opt("--views-of") {
        // Views of a baked scene file (with the data folder given first).
        let s = m7_scene::format::Scene::load(std::path::Path::new(&f)).unwrap_or_else(|e| panic!("{e}"));
        let dir = std::path::PathBuf::from(args.first().cloned().unwrap_or_default());
        let vdir = std::path::PathBuf::from(opt("--views").unwrap_or_else(|| "views".into()));
        let _ = std::fs::create_dir_all(&vdir);
        match m7_scene::bake::debug_views(&dir, &s, &vdir) {
            Ok(files) => files.iter().for_each(|f| println!("view: {}", f.display())),
            Err(e) => eprintln!("m7-bake: views: {e}"),
        }
        return;
    }
    let views = opt("--views");
    let lidar = opt("--lidar").map(std::path::PathBuf::from);
    let pos: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || !matches!(args[i - 1].as_str(), "--views" | "--lidar" | "--scene" | "--info" | "--views-of" | "--region" | "--reference" | "--features" | "--ortho-cache" | "--bricks" | "--count-buildings" | "--but" | "--map-out")))
        .map(|(_, a)| a)
        .collect();
    let by_dir = pos.first().and_then(|d| std::path::Path::new(d.as_str()).file_name()).and_then(|n| m7_scene::bake::spec::by_name(&n.to_string_lossy()));
    if args.iter().any(|a| a == "--map-out") {
        match opt("--map-out") {
            Some(o) if !o.starts_with("--") && !std::path::Path::new(&o).join("osm").exists() => {}
            Some(o) if !o.starts_with("--") => {
                eprintln!("m7-bake: --map-out: {o}/osm is there already; it is written whole, into a new folder");
                std::process::exit(2);
            }
            _ => {
                eprintln!("m7-bake: --map-out DIR");
                std::process::exit(2);
            }
        }
    }
    let spec = match opt("--scene") {
        Some(n) => match m7_scene::bake::spec::by_name(&n) {
            Some(s) => s,
            None => {
                eprintln!("m7-bake: unknown scene '{n}' (known: {})", m7_scene::bake::spec::ALL.iter().map(|s| s.name).collect::<Vec<_>>().join(", "));
                std::process::exit(2);
            }
        },
        None => by_dir.unwrap_or(&m7_scene::bake::spec::TUSA_CEFALU),
    };
    let region = match opt("--region").map(|r| m7_scene::bake::region::parse(&r, spec)) {
        None => None,
        Some(Ok(r)) => Some(r),
        Some(Err(e)) => {
            eprintln!("m7-bake: {e}");
            std::process::exit(2);
        }
    };
    // (every scene is baked in the metres its bricks use, the frame of its level-5 cell)
    let Some(at) = m7_scene::bake::spec::world_area(spec.name).map(|a| a.latlon) else {
        eprintln!("m7-bake: scene {} has no place on the earth (bake::spec::WORLD)", spec.name);
        std::process::exit(2);
    };
    let region_name = region.as_ref().map(|r| r.name.clone());
    let bricks = match opt("--bricks").map(|l| m7_scene::bricks::chosen(&l)) {
        None => Vec::new(),
        Some(Ok(_)) if region.is_some() || args.iter().any(|a| a == "--write-ortho-cache") => {
            eprintln!("m7-bake: --bricks bakes bricks of a whole scene: no --region or --write-ortho-cache");
            std::process::exit(2);
        }
        Some(Ok(v)) => v,
        Some(Err(e)) => {
            eprintln!("m7-bake: --bricks: {e}");
            std::process::exit(2);
        }
    };
    let bricks_name = (!bricks.is_empty()).then(|| format!("{}-bricks", spec.name));
    let region_name = region_name.or(bricks_name);
    let name = region_name.as_deref().unwrap_or(spec.name);
    let dir = pos.first().map(|s| std::path::PathBuf::from(s.as_str())).unwrap_or_else(|| std::path::PathBuf::from("data").join(spec.name));
    if !args.iter().any(|a| a == "--own-inputs") {
        match m7_scene::bake::input::check_tracked(&dir, spec.name) {
            Ok(said) => println!("{said}"),
            Err(e) => {
                eprintln!("m7-bake: {e}");
                std::process::exit(1);
            }
        }
    }
    if args.iter().any(|a| a == "--count-buildings") {
        let but: Result<Vec<u64>, _> = opt("--but").iter().flat_map(|l| l.split(',')).map(|n| n.parse::<u64>().map_err(|_| format!("--but: '{n}' is not a way's number"))).collect();
        let counted = opt("--count-buildings").filter(|f| !f.starts_with("--")).ok_or("--count-buildings: give the folder of scene bricks".to_string());
        match counted.and_then(|f| m7_scene::bake::count::buildings(std::path::Path::new(&f), spec, &dir, &but?)) {
            Ok(said) => println!("{said}"),
            Err(e) => {
                eprintln!("m7-bake: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let out = match pos.get(1) {
        Some(s) if s.ends_with('/') || std::path::Path::new(s.as_str()).is_dir() => std::path::PathBuf::from(s.as_str()).join(format!("{name}.m7scene")),
        Some(s) => std::path::PathBuf::from(s.as_str()),
        None => std::path::PathBuf::from("assets/scenes").join(format!("{name}.m7scene")),
    };
    // (a region bake is never written where the full scene's file would be)
    if (region.is_some() || !bricks.is_empty()) && out.file_name().and_then(|f| f.to_str()) != Some(&format!("{name}.m7scene")) {
        eprintln!("m7-bake: a bake of a region or of chosen bricks is written as {name}.m7scene (give a folder, or that file name), not {}", out.display());
        std::process::exit(2);
    }
    match &region {
        Some(r) => println!("baking {} (region x {:.0}..{:.0}, z {:.0}..{:.0} of {}, {}) from {}", name, r.bbox[0], r.bbox[2], r.bbox[1], r.bbox[3], spec.name, if r.hand { "in UTM metres about its origin" } else { "in the baked scene's metres" }, dir.display()),
        None => println!("baking {} from {}", spec.name, dir.display()),
    }
    let t0 = std::time::Instant::now();
    // (a region bake's reference: `--reference FILE`, else the full scene's file beside the
    // output, else in assets/scenes)
    let reference = region.as_ref().and_then(|_| {
        opt("--reference").map(std::path::PathBuf::from).or_else(|| {
            let file = format!("{}.m7scene", spec.name);
            [out.parent().map(|p| p.join(&file)), Some(std::path::PathBuf::from("assets/scenes").join(&file))].into_iter().flatten().find(|p| p.is_file())
        })
    });
    let features = opt("--features").map(std::path::PathBuf::from);
    let flag = |k: &str| args.iter().any(|a| a == k);
    if flag("--write-ortho-cache") && flag("--no-ortho") {
        eprintln!("m7-bake: --write-ortho-cache measures on the orthophoto tiles; --no-ortho bakes without them: give one");
        std::process::exit(2);
    }
    let ortho = m7_scene::bake::ocache::CacheOptions {
        mode: if flag("--write-ortho-cache") {
            m7_scene::bake::ocache::Mode::Write
        } else if flag("--no-ortho") {
            m7_scene::bake::ocache::Mode::CacheOnly
        } else {
            m7_scene::bake::ocache::Mode::Auto
        },
        nearest: flag("--ortho-cache-nearest"),
        path: opt("--ortho-cache").map(std::path::PathBuf::from),
    };
    let watch = flag("--watch");
    let inputs = m7_scene::bake::InputCache::default();
    let options = m7_scene::bake::Options { lidar: lidar.as_deref(), region, bricks: &bricks, reference: reference.as_deref(), features: features.as_deref(), ortho, world: Some(at), cells: true, inputs: watch.then_some(&inputs) };
    if let Err(e) = bake_and_write(&dir, spec, &options, &out, views.as_deref(), t0, args.iter().any(|a| a == "--compare-sitr")) {
        eprintln!("m7-bake: {e}");
        if !watch {
            std::process::exit(1);
        }
    }
    if let Some(o) = opt("--map-out") {
        match m7_osm::write(&[&dir], std::path::Path::new(&o)) {
            Ok(w) => println!("{o}/osm: {} bricks of {} map elements, {:.2} MB", w.bricks, w.elements, w.bytes as f64 / 1e6),
            Err(e) => {
                eprintln!("m7-bake: {e}");
                std::process::exit(1);
            }
        }
    }
    if !watch {
        return;
    }
    // `--watch`: bake again whenever the feature file or the data folder's OSM extracts and
    // window change (polled twice a second), reading the lidar and the OSM again only when
    // those changed. A pass that fails (a bad entry) leaves the last file in place.
    let feature_file = features.clone().or_else(|| m7_scene::bake::feature_file::source_path(spec.name));
    let data_files: Vec<std::path::PathBuf> = ["osm.json", "osm_extra.json", "window.json"].iter().map(|f| dir.join(f)).collect();
    let stamp = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let stamps = |ps: &[std::path::PathBuf]| ps.iter().map(|p| stamp(p)).collect::<Vec<_>>();
    let mut seen_feat = feature_file.as_deref().and_then(stamp);
    let mut seen_data = stamps(&data_files);
    println!(
        "watching {} and {}'s osm.json, osm_extra.json, window.json (Ctrl-C to stop)",
        feature_file.as_ref().map_or("no feature file".to_string(), |p| p.display().to_string()),
        dir.display()
    );
    loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let (f, d) = (feature_file.as_deref().and_then(stamp), stamps(&data_files));
        if f == seen_feat && d == seen_data {
            continue;
        }
        // (an editor saving in steps: wait until the files are quiet)
        std::thread::sleep(std::time::Duration::from_millis(300));
        let (f, d) = (feature_file.as_deref().and_then(stamp), stamps(&data_files));
        let data_changed = d != seen_data;
        (seen_feat, seen_data) = (f, d);
        if data_changed {
            println!("-- the data changed: reading it again");
            inputs.clear();
        }
        println!("-- baking again");
        let t = std::time::Instant::now();
        match bake_and_write(&dir, spec, &options, &out, views.as_deref(), t, false) {
            Ok(()) => println!("-- done in {:.1} s; watching", t.elapsed().as_secs_f64()),
            Err(e) => println!("-- failed: {e}\n-- the last good file stays; watching"),
        }
    }
}

/// One bake: the scene written to `out` through a temporary file renamed into place (a
/// game watching the file never reads half of it), its parking rows beside it, then the
/// comparisons and views asked for. Prints the report and a summary.
fn bake_and_write(
    dir: &std::path::Path,
    spec: &m7_scene::bake::spec::Spec,
    options: &m7_scene::bake::Options,
    out: &std::path::Path,
    views: Option<&str>,
    t0: std::time::Instant,
    compare_sitr: bool,
) -> Result<(), String> {
    let baked = m7_scene::bake::bake_with_options(dir, spec, options)?;
    for l in &baked.report {
        println!("{l}");
    }
    let bytes = baked.scene.to_bytes();
    if let Some(parent) = out.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // (chosen bricks: an earlier bake's scene is not this list's, nor its files'. Gone first)
    if !options.bricks.is_empty() && out.exists() {
        std::fs::remove_file(out).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    // The parking rows beside the scene, for the game (`feature_file::sidecar`): first, so a
    // reader of the new scene finds its rows. Written even when
    // there are none, so an edit that removes every row does not leave the old file behind.
    let p = m7_scene::bake::feature_file::write_sidecar(out, &baked.parking)?;
    println!("wrote {} ({} parking rows, {} nose-in rows)", p.display(), baked.parking.parallel.len(), baked.parking.nose_in.len());
    // The scene's ground as measured, beside it (`NAME.heights`): the heights set of its
    // bricks (`7m --bake-world`).
    if let Some(h) = &baked.heights {
        let hb = h.to_bytes();
        let hp = out.with_extension("heights");
        let part = out.with_extension("heights.part");
        std::fs::write(&part, &hb).map_err(|e| format!("{}: {e}", part.display()))?;
        std::fs::rename(&part, &hp).map_err(|e| format!("{}: {e}", hp.display()))?;
        println!("wrote {} ({:.2} MB, the ground as measured)", hp.display(), hb.len() as f64 / 1e6);
    }
    // The bricks it was baked for, before the scene: no whole scene without its list.
    if !options.bricks.is_empty() {
        let p = out.with_extension(m7_scene::bricks::CHOSEN);
        std::fs::write(&p, options.bricks.iter().map(|c| c.token() + "\n").collect::<String>()).map_err(|e| format!("{}: {e}", p.display()))?;
        println!("wrote {} ({} bricks to cut from it)", p.display(), options.bricks.len());
    }
    let part = out.with_extension("m7scene.part");
    std::fs::write(&part, &bytes).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, out).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "wrote {} ({:.2} MB, fnv1a {:016x}) in {:.1} s",
        out.display(),
        bytes.len() as f64 / 1e6,
        m7_scene::format::fnv1a(&bytes),
        t0.elapsed().as_secs_f64()
    );
    if compare_sitr {
        match m7_scene::bake::compare::compare_sitr(dir, &baked.scene) {
            Ok(lines) => lines.iter().for_each(|l| println!("{l}")),
            Err(e) => eprintln!("m7-bake: compare: {e}"),
        }
        if let Some(v) = views {
            let p = std::path::PathBuf::from(v).join("diff_mase_minus_sitr.jpg");
            let _ = std::fs::create_dir_all(v);
            match m7_scene::bake::compare::diff_map(dir, &p) {
                Ok(()) => println!("view: {}", p.display()),
                Err(e) => eprintln!("m7-bake: compare: {e}"),
            }
        }
    }
    if let Some(v) = views {
        let vdir = std::path::PathBuf::from(v);
        let _ = std::fs::create_dir_all(&vdir);
        match m7_scene::bake::debug_views(dir, &baked.scene, &vdir) {
            Ok(files) => {
                for f in files {
                    println!("view: {}", f.display());
                }
            }
            Err(e) => eprintln!("m7-bake: views: {e}"),
        }
    }
    Ok(())
}

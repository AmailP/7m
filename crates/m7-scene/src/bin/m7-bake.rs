//! `m7-bake [--scene NAME] [DATA_DIR] [OUT_FILE|OUT_DIR] [--region R] [--features FILE] [--lidar DIR] [--views DIR]`
//!
//! Bake a scene (`tusa-cefalu`, the default, or `busa`; see `bake::spec`) from its raw
//! data folder (default `data/NAME`) into one `.m7scene` file (default
//! `assets/scenes/NAME.m7scene`; given a folder, `NAME.m7scene` in it). `--region R` bakes
//! only a box of the scene (`bake::region`): R is a preset of the spec (`village` for
//! tusa-cefalu) or `X0,Z0,X1,Z1` in scene metres; the result is written under the region's
//! own scene name (`tusa-village`), never the full scene's. Its railway takes its level from
//! the full scene baked before (`--reference FILE`, default `NAME.m7scene` beside the output
//! or in `assets/scenes`). The hand-placed features come from the scene's feature file
//! (`--features FILE`, default `crates/m7-scene/features/NAME.ron`, `bake::feature_file`);
//! its parking rows are written beside the scene (`NAME.parking.json`) for the game.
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
//! `--world AREA` bakes an area of the world scene (`bake::spec::WORLD`): its scene's spec
//! in the world frame (`geo::Tangent`), from the scene's data folder, written as one file
//! (default `assets/scenes/world-AREA.m7scene`).
//! `--cut-world WORLD-AREA.m7scene OUT_DIR` cuts a baked world area into its felt tiles
//! (`world::cut`), written as objects `OUT_DIR/f1/13/<token>.<checksum>.m7t`.
//! `--info` reads such an object too.
//! `--compare-sitr` (comparison only) also compares the lidar terrain model with the old
//! regional model `dem_2m.tif` if it is in the data folder (with `--views`, also a map of
//! the differences).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("usage: m7-bake [--scene tusa-cefalu|busa | --world busa] [DATA_DIR] [OUT_FILE|OUT_DIR] [--region PRESET|X0,Z0,X1,Z1 [--reference FULL.m7scene]] [--features FILE.ron] [--lidar DIR] [--views DIR] [--compare-sitr] [--write-ortho-cache | --no-ortho [--ortho-cache-nearest]] [--ortho-cache FILE]\n       m7-bake --info FILE.m7scene|FILE.m7t | --osm-content DATA_DIR | --cut-world WORLD-AREA.m7scene OUT_DIR\n  defaults: data/NAME assets/scenes/NAME.m7scene (NAME: --scene, else the data folder's name if it is a scene, else tusa-cefalu)\n  --region: bake only that box (presets: village for tusa-cefalu), written as the region's scene (tusa-village)\n  --features: the hand-placed features (default crates/m7-scene/features/NAME.ron)\n  --write-ortho-cache: write the orthophoto measurements to the cache (default crates/m7-scene/measurements/NAME.txt; --ortho-cache FILE)\n  --no-ortho: bake from that cache even with the orthophoto tiles there (without them, it always does)");
        return;
    }
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned());
    if let Some(f) = opt("--cut-world") {
        let Some(out) = args.iter().position(|a| a == "--cut-world").and_then(|i| args.get(i + 2)) else {
            eprintln!("m7-bake: --cut-world WORLD-AREA.m7scene OUT_DIR");
            std::process::exit(2);
        };
        if let Err(e) = cut_world(std::path::Path::new(&f), std::path::Path::new(out)) {
            eprintln!("m7-bake: {e}");
            std::process::exit(1);
        }
        return;
    }
    if let Some(f) = opt("--info") {
        let read = || -> Result<m7_scene::format::Scene, String> {
            let b = std::fs::read(&f).map_err(|e| format!("{f}: {e}"))?;
            let b = if b.starts_with(b"M7TILE") { m7_scene::world::object_scene_file(&b)? } else { b };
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
                for w in &s.waters {
                    println!("  water {} at {:.2} m", w.name, w.level);
                }
                for p in &s.places {
                    println!("  place {} ({}) at s = {:.0} m", p.name, p.kind, p.s);
                }
                if let Some(fr) = &s.world.frame {
                    println!("world frame at {:.6}, {:.6}", fr.lat0, fr.lon0);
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
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || !matches!(args[i - 1].as_str(), "--views" | "--lidar" | "--scene" | "--world" | "--info" | "--views-of" | "--region" | "--reference" | "--features" | "--ortho-cache")))
        .map(|(_, a)| a)
        .collect();
    let by_dir = pos.first().and_then(|d| std::path::Path::new(d.as_str()).file_name()).and_then(|n| m7_scene::bake::spec::by_name(&n.to_string_lossy()));
    let world = match opt("--world") {
        None => None,
        Some(n) => match m7_scene::bake::spec::world_area(&n) {
            Some(a) if opt("--scene").is_none() && opt("--region").is_none() => Some(a),
            Some(_) => {
                eprintln!("m7-bake: --world names its scene itself and is baked whole: no --scene, no --region");
                std::process::exit(2);
            }
            None => {
                eprintln!("m7-bake: unknown world area '{n}' (known: {})", m7_scene::bake::spec::WORLD.iter().map(|a| a.name).collect::<Vec<_>>().join(", "));
                std::process::exit(2);
            }
        },
    };
    let spec = match opt("--scene") {
        Some(n) => match m7_scene::bake::spec::by_name(&n) {
            Some(s) => s,
            None => {
                eprintln!("m7-bake: unknown scene '{n}' (known: {})", m7_scene::bake::spec::ALL.iter().map(|s| s.name).collect::<Vec<_>>().join(", "));
                std::process::exit(2);
            }
        },
        None => world.map(|a| a.spec).or(by_dir).unwrap_or(&m7_scene::bake::spec::TUSA_CEFALU),
    };
    let region = match opt("--region").map(|r| m7_scene::bake::region::parse(&r, spec)) {
        None => None,
        Some(Ok(r)) => Some(r),
        Some(Err(e)) => {
            eprintln!("m7-bake: {e}");
            std::process::exit(2);
        }
    };
    let world_name = world.map(|a| format!("world-{}", a.name));
    let name = region.as_ref().map_or(world_name.as_deref().unwrap_or(spec.name), |r| r.name.as_str());
    let dir = pos.first().map(|s| std::path::PathBuf::from(s.as_str())).unwrap_or_else(|| std::path::PathBuf::from("data").join(spec.name));
    let out = match pos.get(1) {
        Some(s) if s.ends_with('/') || std::path::Path::new(s.as_str()).is_dir() => std::path::PathBuf::from(s.as_str()).join(format!("{name}.m7scene")),
        Some(s) => std::path::PathBuf::from(s.as_str()),
        None => std::path::PathBuf::from("assets/scenes").join(format!("{name}.m7scene")),
    };
    // (a region bake is never written where the full scene's file would be)
    if region.is_some() && out.file_name().and_then(|f| f.to_str()) != Some(&format!("{name}.m7scene")) {
        eprintln!("m7-bake: a region bake is written as {name}.m7scene (give a folder, or that file name), not {}", out.display());
        std::process::exit(2);
    }
    match &region {
        Some(r) => println!("baking {} (region x {:.0}..{:.0}, z {:.0}..{:.0} of {}) from {}", name, r.bbox[0], r.bbox[2], r.bbox[1], r.bbox[3], spec.name, dir.display()),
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
    let options = m7_scene::bake::Options { lidar: lidar.as_deref(), region, reference: reference.as_deref(), features: features.as_deref(), ortho, world: world.map(|a| a.latlon) };
    let baked = match m7_scene::bake::bake_with_options(&dir, spec, &options) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("m7-bake: {e}");
            std::process::exit(1);
        }
    };
    for l in &baked.report {
        println!("{l}");
    }
    let bytes = baked.scene.to_bytes();
    if let Some(parent) = out.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = std::fs::write(&out, &bytes) {
        eprintln!("m7-bake: {}: {e}", out.display());
        std::process::exit(1);
    }
    // The parking rows beside the scene, for the game (`feature_file::sidecar`).
    match m7_scene::bake::feature_file::for_bake(spec.name, features.as_deref()) {
        Ok((f, _)) if !f.parking_rows.is_empty() || !f.nose_in_rows.is_empty() => match m7_scene::bake::feature_file::write_sidecar(&out, &f.parking()) {
            Ok(p) => println!("wrote {} ({} parking rows, {} nose-in rows)", p.display(), f.parking_rows.len(), f.nose_in_rows.len()),
            Err(e) => {
                eprintln!("m7-bake: {e}");
                std::process::exit(1);
            }
        },
        Ok(_) => {}
        Err(e) => {
            eprintln!("m7-bake: {e}");
            std::process::exit(1);
        }
    }
    println!(
        "wrote {} ({:.2} MB, fnv1a {:016x}) in {:.1} s",
        out.display(),
        bytes.len() as f64 / 1e6,
        m7_scene::format::fnv1a(&bytes),
        t0.elapsed().as_secs_f64()
    );
    if args.iter().any(|a| a == "--compare-sitr") {
        match m7_scene::bake::compare::compare_sitr(&dir, &baked.scene) {
            Ok(lines) => lines.iter().for_each(|l| println!("{l}")),
            Err(e) => eprintln!("m7-bake: compare: {e}"),
        }
        if let Some(v) = &views {
            let p = std::path::PathBuf::from(v).join("diff_mase_minus_sitr.jpg");
            let _ = std::fs::create_dir_all(v);
            match m7_scene::bake::compare::diff_map(&dir, &p) {
                Ok(()) => println!("view: {}", p.display()),
                Err(e) => eprintln!("m7-bake: compare: {e}"),
            }
        }
    }
    if let Some(v) = views {
        let vdir = std::path::PathBuf::from(v);
        let _ = std::fs::create_dir_all(&vdir);
        match m7_scene::bake::debug_views(&dir, &baked.scene, &vdir) {
            Ok(files) => {
                for f in files {
                    println!("view: {}", f.display());
                }
            }
            Err(e) => eprintln!("m7-bake: views: {e}"),
        }
    }
}

/// `--cut-world`: every felt tile of a baked world area, written as objects.
fn cut_world(file: &std::path::Path, out: &std::path::Path) -> Result<(), String> {
    use m7_scene::world;
    let t0 = std::time::Instant::now();
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let whole = m7_scene::format::Scene::from_bytes(&bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    if whole.world.frame.is_none() || whole.world.tile.is_some() {
        return Err(format!("{}: not a whole world area (bake one with --world)", file.display()));
    }
    let area = whole.name.strip_prefix("world-").unwrap_or(&whole.name).to_string();
    let sum = world::file_checksum(&bytes);
    let cells = world::tile_cells(&whole);
    let dir = out.join("f1").join(world::TILE_LEVEL.to_string());
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut sizes = Vec::new();
    for &c in &cells {
        let file = world::cut(&whole, c, &area, sum).to_bytes();
        let object = world::object_bytes(&file);
        let path = out.join("f1").join(world::object_path(c, &file));
        std::fs::write(&path, &object).map_err(|e| format!("{}: {e}", path.display()))?;
        sizes.push(object.len());
    }
    sizes.sort();
    let mb = |v: usize| v as f64 / 1e6;
    println!(
        "{} tiles of {area} written to {} in {:.1} s: objects {:.2} / {:.2} / {:.2} MB (smallest / median / largest), {:.1} MB in all",
        cells.len(),
        dir.display(),
        t0.elapsed().as_secs_f64(),
        mb(sizes[0]),
        mb(sizes[sizes.len() / 2]),
        mb(sizes[sizes.len() - 1]),
        mb(sizes.iter().sum())
    );
    Ok(())
}

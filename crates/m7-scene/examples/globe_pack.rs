//! Makes the globe's file from Natural Earth's land and lakes (the world scene's globe,
//! `m7_scene::globe`):
//!
//! `cargo run --release -p m7-scene --example globe_pack -- [DATA_DIR] [OUT_FILE]`
//!
//! `DATA_DIR` (default `data/natural-earth`) holds `ne_50m_land.geojson` and
//! `ne_50m_lakes.geojson` (`tools/fetch-data.sh natural-earth`); `OUT_FILE` defaults to
//! `crates/m7-scene/globe/earth.m7globe`, the file the game carries. Printed: what was
//! read, what was made, the land's share of the sphere and the file's size. The same
//! inputs give the same bytes.

use m7_scene::globe;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::PathBuf::from(args.first().map_or("data/natural-earth", |s| s.as_str()));
    let out = std::path::PathBuf::from(args.get(1).map_or("crates/m7-scene/globe/earth.m7globe", |s| s.as_str()));
    let read = |name: &str| {
        std::fs::read_to_string(dir.join(name)).unwrap_or_else(|e| {
            eprintln!("globe_pack: {}: {e}", dir.join(name).display());
            std::process::exit(1);
        })
    };
    let t0 = std::time::Instant::now();
    let (g, rep) = globe::pack(&read("ne_50m_land.geojson"), &read("ne_50m_lakes.geojson")).unwrap_or_else(|e| {
        eprintln!("globe_pack: {e}");
        std::process::exit(1);
    });
    let bytes = g.write();
    for (name, i, f) in [("land", 0, &g.land), ("water", 1, &g.water), ("islands", 2, &g.islands)] {
        println!("{name}: {} rings, {} points read; {} points, {} triangles made ({} face inwards); {:.4} % of the sphere, the rings {:.4} %", rep.rings[i], rep.points[i], f.points.len(), f.tris.len() / 3, f.inward(), 100.0 * f.share_of_sphere(), 100.0 * rep.ring_share[i]);
    }
    let count = |l: &Vec<Vec<[f32; 2]>>| (l.len(), l.iter().map(|x| x.len()).sum::<usize>());
    println!("coast: {} lines, {} points ({} edges of the flat map left out); shore: {} lines, {} points", count(&g.coast).0, count(&g.coast).1, rep.seam_edges, count(&g.shore).0, count(&g.shore).1);
    println!("ears cut with a point in them: {}", rep.forced);
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p).ok();
    }
    std::fs::write(&out, &bytes).unwrap_or_else(|e| {
        eprintln!("globe_pack: {}: {e}", out.display());
        std::process::exit(1);
    });
    println!("{}: {} bytes, FNV-1a {:016x}, in {:.1} s", out.display(), bytes.len(), m7_scene::format::fnv1a(&bytes), t0.elapsed().as_secs_f64());
}

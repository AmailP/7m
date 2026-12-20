//! One tile of a baked world drawn from above, as a JPEG to look at (the globe's map,
//! `m7_scene::topview`): a tool for judging the look, not part of the bake.
//!
//! `cargo run --release -p m7-scene --example top_show -- WORLD_DIR LAT,LON OUT.jpg [low|full]`
//!
//! Or a baked picture: `... top_show -- FILE.m7p OUT.jpg`. See-through pixels come out in
//! the globe's land colour.

use m7_scene::meshfile::MeshObject;
use m7_scene::s2cell::Cell;
use m7_scene::topview::{Canvas, TopPicture, SIZE};

fn fail(m: String) -> ! {
    eprintln!("top_show: {m}");
    std::process::exit(1);
}

fn write_jpeg(p: &TopPicture, out: &str) {
    let land = [241u32, 238, 230];
    let rgb: Vec<u8> = p.rgba.chunks_exact(4).flat_map(|q| [0, 1, 2].map(|c| ((q[c] as u32 * q[3] as u32 + land[c] * (255 - q[3] as u32)) / 255) as u8)).collect();
    let f = std::fs::File::create(out).unwrap_or_else(|e| fail(format!("{out}: {e}")));
    image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 92).encode(&rgb, p.size, p.size, image::ExtendedColorType::Rgb8).unwrap_or_else(|e| fail(format!("{out}: {e}")));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() == 2 {
        let b = std::fs::read(&args[0]).unwrap_or_else(|e| fail(format!("{}: {e}", args[0])));
        let p = TopPicture::from_bytes(&b).unwrap_or_else(|e| fail(e));
        write_jpeg(&p, &args[1]);
        println!("{}: {} px, {:.0} % drawn", p.cell, p.size, 100.0 * p.cover());
        return;
    }
    if args.len() < 3 {
        fail("usage: top_show WORLD_DIR LAT,LON OUT.jpg [low|full]   or   top_show FILE.m7p OUT.jpg".into());
    }
    let base = std::path::Path::new(&args[0]).join("f1");
    let ll: Vec<f64> = args[1].split(',').filter_map(|v| v.parse().ok()).collect();
    let full = args.get(3).is_some_and(|k| k == "full");
    let cell = Cell::of_latlon(ll[0], ll[1], 13);
    // (a tool: the tile and its chunks found by their names)
    let find = |level: u8, token: &str, end: &str| -> Option<std::path::PathBuf> {
        std::fs::read_dir(base.join(level.to_string())).ok()?.flatten().map(|e| e.path()).find(|p| {
            let n = p.file_name().unwrap().to_string_lossy().to_string();
            n.starts_with(&format!("{token}.")) && n.ends_with(end)
        })
    };
    let tile = find(13, &cell.token(), ".m7t").unwrap_or_else(|| fail(format!("no tile {} in {}", cell.token(), base.display())));
    let scene = m7_scene::Scene::from_bytes(&m7_scene::world::object_scene_file(&std::fs::read(&tile).unwrap()).unwrap()).unwrap();
    let frame = m7_scene::world::s2frame(&scene).unwrap_or_else(|| fail("the tile states no frame".into()));
    let t0 = std::time::Instant::now();
    let mut canvas = Canvas::new(cell, frame, SIZE);
    let (mut chunks, mut tris) = (0, 0);
    for c in cell.children(2) {
        let Some(f) = find(15, &c.token(), if full { ".full.m7m" } else { ".low.m7m" }) else { continue };
        let o = MeshObject::from_bytes(&std::fs::read(f).unwrap()).unwrap();
        tris += o.triangles();
        canvas.draw(&o, |g| !matches!(g, 11 | 12 | 13));
        chunks += 1;
    }
    // The lakes' surfaces, from the far object over the tile.
    if let Some(f) = find(9, &cell.parent(9).token(), ".far.m7m") {
        let o = MeshObject::from_bytes(&std::fs::read(f).unwrap()).unwrap();
        canvas.draw(&o, |g| g == 40);
    }
    let drawn = canvas.drawn;
    let p = canvas.finish();
    let bytes = p.to_bytes();
    write_jpeg(&p, &args[2]);
    println!("{cell}: {chunks} chunks, {tris} triangles ({drawn} seen), {:.0} % drawn, {} bytes as a picture file, {:.2} s", 100.0 * p.cover(), bytes.len(), t0.elapsed().as_secs_f64());
}

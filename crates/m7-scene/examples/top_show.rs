//! A baked picture of the globe's map (`m7_scene::topview`, written by `7m --bake-top`) as a
//! JPEG to look at:
//!
//! `cargo run --release -p m7-scene --example top_show -- FILE.m7p OUT.jpg`
//!
//! See-through pixels come out in the globe's land colour.

use m7_scene::topview::TopPicture;

fn fail(m: String) -> ! {
    eprintln!("top_show: {m}");
    std::process::exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        fail("usage: top_show FILE.m7p OUT.jpg".into());
    }
    let b = std::fs::read(&args[0]).unwrap_or_else(|e| fail(format!("{}: {e}", args[0])));
    let p = TopPicture::from_bytes(&b).unwrap_or_else(|e| fail(e));
    let land = [241u32, 238, 230];
    let rgb: Vec<u8> = p.rgba.chunks_exact(4).flat_map(|q| [0, 1, 2].map(|c| ((q[c] as u32 * q[3] as u32 + land[c] * (255 - q[3] as u32)) / 255) as u8)).collect();
    let f = std::fs::File::create(&args[1]).unwrap_or_else(|e| fail(format!("{}: {e}", args[1])));
    image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 92).encode(&rgb, p.size, p.size, image::ExtendedColorType::Rgb8).unwrap_or_else(|e| fail(format!("{}: {e}", args[1])));
    println!("{}: {} px, {:.0} % drawn", p.cell, p.size, 100.0 * p.cover());
}

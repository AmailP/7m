//! The hole detector's counter: for every PNG in the given folders (screenshots taken with
//! `M7_HOLE_CHECK=1 7m --shots ...`), the pixels in the hole colour (magenta: nothing drawn
//! below the horizon) and in the colour of back faces in older pictures (yellow), worst first.
//! (The words with the place, at the bottom edge of every picture, hide what is under them.)
//! `cargo run --release -p m7-app --example hole_count -- DIR... [--min N] [--magenta M --yellow Y]`
//! (`--magenta` / `--yellow`: also count the images with at least M magenta / Y yellow
//! pixels, the survey's flag thresholds.)
fn count(path: &std::path::Path) -> Option<(usize, usize, usize)> {
    let mut dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    let ch = info.color_type.samples();
    let (mut m, mut y) = (0, 0);
    for p in buf[..info.buffer_size()].chunks(ch) {
        let (r, g, b) = (p[0], p[1], p[2]);
        if r > 235 && g < 40 && b > 235 {
            m += 1;
        } else if r > 245 && g > 245 && b < 15 {
            y += 1;
        }
    }
    Some((m, y, (info.width * info.height) as usize))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse::<usize>().ok())
    };
    let min: usize = opt("--min").unwrap_or(1);
    let (mm, my) = (
        opt("--magenta").unwrap_or(50),
        opt("--yellow").unwrap_or(1000),
    );
    let mut rows = Vec::new();
    let mut total = 0;
    for d in args
        .iter()
        .filter(|a| !a.starts_with("--") && a.parse::<usize>().is_err())
    {
        let Ok(rd) = std::fs::read_dir(d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "png") {
                total += 1;
                if let Some((m, y, _)) = count(&p) {
                    if m >= min || y >= min {
                        rows.push((m, y, p.display().to_string()));
                    }
                }
            }
        }
    }
    rows.sort_by(|a, b| (b.0 + b.1).cmp(&(a.0 + a.1)));
    // (more than half the frame in back faces: the camera stands inside a hill, a wall or
    // a house - a camera placement, not a hole)
    let inside = |r: &(usize, usize, String)| r.1 * 2 > 960 * 540;
    for r in &rows {
        println!(
            "{:7} magenta {:7} yellow  {}{}",
            r.0,
            r.1,
            r.2,
            if inside(r) {
                "  (camera inside geometry)"
            } else {
                ""
            }
        );
    }
    println!("{total} images, {} flagged (at least {min} pixels), {} of them with the camera inside geometry", rows.len(), rows.iter().filter(|r| inside(r)).count());
    println!(
        "{} images with at least {mm} magenta pixels, {} with at least {my} yellow pixels",
        rows.iter().filter(|r| r.0 >= mm).count(),
        rows.iter().filter(|r| r.1 >= my).count()
    );
}

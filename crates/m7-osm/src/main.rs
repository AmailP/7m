//! `m7-osm OUT_DIR INPUT_DIR LIST SOURCES RULES [BRICK...]`: the ODbL Baker. The map in, `OUT_DIR/osm/` out.

use m7_cells::object::chosen;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, input, list, described, rules, bricks @ ..] = args.as_slice() else { usage() };
    if args.iter().any(|a| a.starts_with('-')) {
        usage();
    }
    let run = || -> Result<(), String> {
        let bricks = if bricks.is_empty() { Vec::new() } else { chosen(&bricks.join(" "))? };
        m7_inputs::apart(&Path::new(out).join("osm"), Path::new(input))?;
        let sources = m7_osm::Sources::open(Path::new(input), Path::new(list), Path::new(described), Path::new(rules))?;
        print!("{input}: every file on the reviewed list, its content as listed\n{}", sources.summary());
        let w = m7_osm::write(&sources, &bricks, Path::new(out))?;
        println!("{out}/osm: {} bricks and {} cells of the far view, {:.2} MB", w.bricks, w.objects - w.bricks, w.bytes as f64 / 1e6);
        for l in w.idle {
            println!("{rules}: {l}");
        }
        if w.bricks < bricks.len() {
            println!("{} of the bricks asked for have nothing of the map: not written", bricks.len() - w.bricks);
        }
        Ok(())
    };
    if let Err(e) = run() {
        eprintln!("m7-osm: {e}");
        std::process::exit(1);
    }
}

fn usage() -> ! {
    eprintln!("the ODbL Baker\nusage: m7-osm OUT_DIR INPUT_DIR LIST SOURCES RULES [BRICK...]\n  writes OUT_DIR/osm/ from the map: the files of INPUT_DIR, each on its list\n  (sources.txt) and on the reviewed one (LIST: packaging/inputs/osm.txt).\n  SOURCES: what the sources are (packaging/inputs/osm-sources.ron).\n  RULES: looks for houses and starts for places (packaging/inputs/osm-edits.json).\n  BRICK: a brick to bake, by its cell's token (such as 13173bc); all when none is named");
    std::process::exit(2);
}

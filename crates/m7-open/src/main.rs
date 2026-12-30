//! `m7-open OUT_DIR INPUT_DIR LIST SOURCES RULES [BRICK...]`: the CC Baker. Open data under CC BY and like terms
//! in, `OUT_DIR/open/` out.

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
        m7_inputs::apart(&Path::new(out).join("open"), Path::new(input))?;
        let sources = m7_open::Sources::open(Path::new(input), Path::new(list), Path::new(described), Path::new(rules))?;
        print!("{input}: every file on the reviewed list, its content as listed\n{}", sources.summary());
        let w = m7_open::write(&sources, &bricks, Path::new(out))?;
        println!("{out}/open: {} objects, {:.2} MB", w.objects, w.bytes as f64 / 1e6);
        if w.houses != [0; 2] {
            println!("{} houses; {} outlines left out, nothing stands in them", w.houses[0], w.houses[1]);
        }
        for l in w.idle {
            println!("{rules}: {l}");
        }
        for l in w.unused {
            println!("{described}: {l}");
        }
        for c in w.empty {
            println!("{}: no height measured in this brick, nothing written", c.token());
        }
        if !w.without.is_empty() {
            let names: Vec<String> = w.without.iter().map(|s| format!("{} N {} E", s[0], s[1])).collect();
            println!("no tile of the coarse model (sea, or missing from the input folder): {}", names.join(", "));
        }
        Ok(())
    };
    if let Err(e) = run() {
        eprintln!("m7-open: {e}");
        std::process::exit(1);
    }
}

fn usage() -> ! {
    eprintln!("the CC Baker\nusage: m7-open OUT_DIR INPUT_DIR LIST SOURCES RULES [BRICK...]\n  writes OUT_DIR/open/ from open data under CC BY and like terms: the files of INPUT_DIR,\n  each on its list (sources.txt) and on the reviewed one (LIST: packaging/inputs/open.txt).\n  SOURCES: what the sources are (packaging/inputs/open-sources.ron).\n  RULES: what is switched on in a piece of ground (packaging/inputs/open-rules.ron).\n  BRICK: a brick to bake, by its cell's token (such as 13173bc); all when none is named");
    std::process::exit(2);
}

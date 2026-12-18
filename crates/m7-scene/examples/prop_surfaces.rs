//! Debug aid: what each sign and prop of a baked scene stands on.
//! `cargo run --release -p m7-scene --example prop_surfaces -- FILE [list]`.
use m7_scene::terrain::Surface;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let scene = m7_scene::Scene::load(std::path::Path::new(&a[1])).expect("load");
    let t = m7_scene::SceneTerrain::new(&scene);
    let mut tally: std::collections::BTreeMap<(u8, String), usize> = Default::default();
    for p in &scene.props {
        let (s, _) = t.surface(p.p[0] as f64, p.p[2] as f64);
        let name = match s {
            Surface::Ground(_) => "ground".to_string(),
            other => format!("{other:?}"),
        };
        if a.len() > 2 && matches!(s, Surface::Asphalt | Surface::Paint | Surface::Stone) {
            println!("kind {} at ({:.1}, {:.1}) on {name}, formation gap {:.2}", p.kind, p.p[0], p.p[2], t.formation_gap(p.p[0] as f64, p.p[2] as f64));
        }
        *tally.entry((p.kind, name)).or_default() += 1;
    }
    for ((k, s), n) in tally {
        println!("kind {k:2} on {s:9} {n}");
    }
    // The scenery's points (bollards, posts, ...), by kind.
    let mut tally: std::collections::BTreeMap<(u8, String), usize> = Default::default();
    for sc in &scene.scenery {
        for q in &sc.pts {
            let (s, _) = t.surface(q[0], q[2]);
            let name = match s {
                Surface::Ground(_) => "ground".to_string(),
                other => format!("{other:?}"),
            };
            *tally.entry((sc.kind, name)).or_default() += 1;
        }
    }
    for ((k, s), n) in tally {
        println!("scenery kind {k:2} points on {s:9} {n}");
    }
}

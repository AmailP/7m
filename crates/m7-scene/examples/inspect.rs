//! Print a baked scene's road profiles (debug aid): `cargo run --example inspect -- FILE`.
use m7_physics::Terrain;
fn main() {
    let path = std::env::args().nth(1).unwrap_or("assets/scenes/tusa-cefalu.m7scene".into());
    let scene = m7_scene::Scene::load(std::path::Path::new(&path)).expect("load");
    let t = m7_scene::SceneTerrain::new(&scene);
    for (ri, r) in scene.roads.iter().enumerate() {
        println!("road {ri} {} samples {}", r.name, r.samples.len());
        let step = if ri == 0 { 25 } else { 5 };
        for s in r.samples.iter().step_by(step) {
            let nat = t.natural(s.p[0], s.p[1]);
            println!("  s{:6.0} ({:7.1},{:6.1}) y{:6.2} nat{:6.2} g{:+5.1}% hw{:4.1}/{:4.1} med{:3.1} cr{:.3} sl{:+.3} f{}", s.s, s.p[0], s.p[1], s.y, nat, 100.0 * s.dy, s.hw[0], s.hw[1], s.median, s.crown, s.slope, s.flags);
        }
    }
    let _ = t.height(0.0, 0.0);
}

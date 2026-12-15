//! Debug aid: heights along a ribbon. `cargo run --release -p m7-scene --example probe -- ROAD S0 S1 [D]`.
use m7_physics::Terrain;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let scene = m7_scene::Scene::load(std::path::Path::new("assets/scenes/tusa-cefalu.m7scene")).expect("load");
    let t = m7_scene::SceneTerrain::new(&scene);
    let r: usize = a[1].parse().unwrap();
    let (s0, s1): (f64, f64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let d: f64 = a.get(4).map(|x| x.parse().unwrap()).unwrap_or(1.5);
    let mut s = s0;
    while s <= s1 {
        let (p, _, lvl) = t.road_point(r, s, d);
        let des = t.design_y(r, s, d);
        println!("s {s:6.1} p ({:7.1},{:7.1}) design {des:7.2} near {:7.2} top {:7.2} ground {:7.2} nat {:7.2} road_point {lvl:7.2}", p[0], p[1], t.height_near(p[0], p[1], des + 0.3), t.height(p[0], p[1]), t.ground_at(p[0], p[1]), t.natural(p[0], p[1]));
        s += 2.0;
    }
}

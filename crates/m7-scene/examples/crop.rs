//! Debug aid: orthophoto crop with the baked ribbons' asphalt edges (yellow / cyan),
//! islands (magenta), buildings (orange), walls (red) and structures (blue); with
//! `M7_CROP_TREES` set also the trees (red rings, white for bushes).
//! `cargo run --release -p m7-scene --example crop -- CX CZ HALF OUT.jpg` (scene file: `$M7_CROP_SCENE`, default `assets/scenes/tusa-cefalu.m7scene`).
use m7_scene::bake::{debug, input};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (cx, cz, half): (f64, f64, f64) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].parse().unwrap());
    let data = std::env::var("M7_CROP_DATA").unwrap_or("data/tusa-cefalu".into());
    let dir = std::path::Path::new(&data);
    let scene_path = std::env::var("M7_CROP_SCENE").unwrap_or("assets/scenes/tusa-cefalu.m7scene".into());
    let scene = m7_scene::Scene::load(std::path::Path::new(&scene_path)).expect("load");
    let m = input::read_manifest(dir).unwrap();
    let frame = m7_scene::geo::LocalFrame { origin: m.origin_utm, zone: m.zone };
    let ortho = input::Ortho::load(dir, &frame, &m).unwrap();
    let mut lines: Vec<(Vec<[f64; 2]>, [u8; 3])> = Vec::new();
    for r in &scene.roads {
        for (k, col) in [(0usize, [255u8, 255, 0]), (1, [0, 255, 255])] {
            let sd = if k == 0 { -1.0 } else { 1.0 };
            lines.push((r.samples.iter().map(|s| [s.p[0] + sd * s.hw[k] * s.n[0], s.p[1] + sd * s.hw[k] * s.n[1]]).collect(), col));
        }
    }
    for i in &scene.islands {
        let mut p = i.pts.clone();
        p.push(p[0]);
        lines.push((p, [255, 0, 255]));
    }
    for b in &scene.buildings {
        let mut p = b.pts.clone();
        p.push(p[0]);
        lines.push((p, [255, 128, 0]));
    }
    if std::env::var("M7_CROP_TREES").is_ok() {
        for t in &scene.trees {
            let r = (0.12 * t.height as f64).max(0.4);
            let c = [t.p[0] as f64, t.p[2] as f64];
            lines.push(((0..=8).map(|k| { let a = k as f64 * std::f64::consts::TAU / 8.0; [c[0] + r * a.cos(), c[1] + r * a.sin()] }).collect(), if t.kind == 3 { [255, 255, 255] } else { [255, 0, 0] }));
        }
    }
    for w in &scene.walls {
        lines.push((w.pts.clone(), [255, 0, 0]));
    }
    for st in &scene.structures {
        let ss = &scene.roads[st.road as usize].samples;
        let pts: Vec<[f64; 2]> = ss.iter().filter(|s| s.s >= st.s[0] && s.s <= st.s[1]).map(|s| s.p).collect();
        lines.push((pts, [0, 0, 255]));
    }
    let refs: Vec<(&[[f64; 2]], [u8; 3])> = lines.iter().map(|(l, c)| (l.as_slice(), *c)).collect();
    debug::view(std::path::Path::new(&a[4]), &ortho, [cx - half, cx + half, cz - half, cz + half], (2.0 * half / 900.0).max(0.1), &refs).unwrap();
}

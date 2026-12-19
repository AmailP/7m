//! A world area beside the scene it was baked from (the world scene's step 2 report,
//! docs/superpowers/specs/2026-12-19-world-scene-design.md, 11.1):
//!
//! `cargo run --release -p m7-scene --example world_compare -- SCENE.m7scene WORLD.m7scene`
//!
//! The two are in different frames (UTM grid metres, the world's true metres); a place
//! of one is found in the other through its latitude and longitude. Printed: the counts of
//! roads, road length, trees, buildings, walls and props; the felt ground's height at the
//! same places along the roads (on the asphalt, each road sample of the first scene) and
//! over the window (every 20 m where both have fine ground), as median, 95th centile and
//! largest difference.

use m7_physics::Terrain;
use m7_scene::geo::LocalFrame;
use m7_scene::{Scene, SceneTerrain};

fn frame_of(s: &Scene) -> LocalFrame {
    if s.name.starts_with("world-") {
        LocalFrame::tangent(s.origin_latlon[0], s.origin_latlon[1], s.zone)
    } else {
        LocalFrame::utm(s.origin_utm, s.zone)
    }
}

fn stats(mut v: Vec<f64>) -> String {
    if v.is_empty() {
        return "no points".into();
    }
    v.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    let q = |f: f64| v[((v.len() - 1) as f64 * f) as usize].abs();
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    format!("{} points: |difference| median {:.3} m, 95th centile {:.3} m, largest {:.3} m; mean (world - scene) {:+.3} m", v.len(), q(0.5), q(0.95), q(1.0), mean)
}

fn road_length(s: &Scene) -> f64 {
    s.roads.iter().map(|r| r.samples.windows(2).map(|w| (w[1].p[0] - w[0].p[0]).hypot(w[1].p[1] - w[0].p[1])).sum::<f64>()).sum()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [a, b] = [&args[0], &args[1]].map(|p| Scene::load(std::path::Path::new(p)).unwrap_or_else(|e| panic!("{e}")));
    let (fa, fb) = (frame_of(&a), frame_of(&b));
    println!("{}: {} | {}: {}", a.name, a.title, b.name, b.title);
    for (what, x, y) in [
        ("roads", a.roads.len() as f64, b.roads.len() as f64),
        ("road length [km]", road_length(&a) / 1e3, road_length(&b) / 1e3),
        ("trees", a.trees.len() as f64, b.trees.len() as f64),
        ("buildings", a.buildings.len() as f64, b.buildings.len() as f64),
        ("walls", a.walls.len() as f64, b.walls.len() as f64),
        ("props", a.props.len() as f64, b.props.len() as f64),
        ("structures", a.structures.len() as f64, b.structures.len() as f64),
        ("junction patches", a.patches.len() as f64, b.patches.len() as f64),
        ("ground tiles of 256 m", a.grid.tile_count() as f64, b.grid.tile_count() as f64),
    ] {
        println!("  {what:24} {x:10.1} {y:10.1}");
    }
    // Roads by name and kind, where the two differ (with their length in metres).
    let names = |s: &Scene| {
        let mut m: std::collections::BTreeMap<String, Vec<f64>> = std::collections::BTreeMap::new();
        for r in &s.roads {
            let len: f64 = r.samples.windows(2).map(|w| (w[1].p[0] - w[0].p[0]).hypot(w[1].p[1] - w[0].p[1])).sum();
            m.entry(format!("{} ({:?})", r.name, r.kind)).or_default().push(len.round());
        }
        m
    };
    let (na, nb) = (names(&a), names(&b));
    for k in na.keys().chain(nb.keys()).collect::<std::collections::BTreeSet<_>>() {
        let (x, y) = (na.get(k).cloned().unwrap_or_default(), nb.get(k).cloned().unwrap_or_default());
        if x.len() != y.len() {
            println!("  roads named {k}: scene {x:?} m, world {y:?} m");
        }
    }
    let (ta, tb) = (SceneTerrain::new(&a), SceneTerrain::new(&b));
    let to_b = |p: [f64; 2]| {
        let ll = fa.local_to_latlon(p);
        fb.latlon_to_local(ll[0], ll[1])
    };
    // The start, in both.
    let s = to_b([a.start[0], a.start[1]]);
    println!("  start: scene ({:.2}, {:.2}), in the world frame ({:.2}, {:.2}); world start ({:.2}, {:.2})", a.start[0], a.start[1], s[0], s[1], b.start[0], b.start[1]);
    // Along the roads: on the asphalt (the top level), at each road sample of the scene.
    let mut along = Vec::new();
    for r in &a.roads {
        for smp in r.samples.iter().filter(|s| s.flags & m7_scene::format::flags::CLOSED == 0) {
            let q = to_b(smp.p);
            let (ha, hb) = (ta.height_near(smp.p[0], smp.p[1], smp.y + 0.3), tb.height_near(q[0], q[1], smp.y + 0.3));
            if ha.is_finite() && hb.is_finite() {
                along.push(hb - ha);
            }
        }
    }
    println!("  felt height on the roads: {}", stats(along));
    // Over the window, off the roads too: where both have fine ground.
    let g = a.grid.fine.clone();
    let mut over = Vec::new();
    let mut off_road = Vec::new();
    let mut x = g.x0;
    while x <= g.x_max() {
        let mut z = g.z0;
        while z <= g.z_max() {
            let q = to_b([x, z]);
            if a.grid.fine_at(x, z) && b.grid.fine_at(q[0], q[1]) {
                let (ha, hb) = (ta.height(x, z), tb.height(q[0], q[1]));
                if ha.is_finite() && hb.is_finite() {
                    over.push(hb - ha);
                    if ta.hits(x, z).iter().all(|h| h.is_none()) {
                        off_road.push(tb.natural(q[0], q[1]) - ta.natural(x, z));
                    }
                }
            }
            z += 20.0;
        }
        x += 20.0;
    }
    println!("  felt height over the window, every 20 m: {}", stats(over));
    println!("  natural ground away from the roads: {}", stats(off_road));
}

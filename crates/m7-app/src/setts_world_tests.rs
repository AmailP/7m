//! Stone setts in the world scene, from the bricks' own records (`M7_WORLD`, a folder or a
//! zip of them; skipped without one): what a record has in stone is felt as stone and drawn
//! with the setts' pattern, at the same place of the same paving.

use crate::controls::shaping::RawInput;
use crate::feel::Feel;
use crate::place::Detail;
use crate::quality::Preset;
use crate::road_view::LAYER_SETTS;
use crate::world_bake::CHUNK_LEVEL;
use crate::world_bricks::{Bricks, BRICK_LEVEL};
use bevy::mesh::{Mesh, VertexAttributeValues};
use m7_scene::format::surf;
use m7_scene::s2cell::Cell;
use m7_scene::setts::TILE;

use m7_scene::SceneTerrain;
use std::collections::{BTreeMap, HashMap};

/// The regions of the tests' folder of bricks, if there is one.
fn regions() -> Option<(std::path::PathBuf, Vec<Bricks>)> {
    let Some(at) = std::env::var_os("M7_WORLD") else {
        eprintln!("*** SKIPPED: no bricks (M7_WORLD) ***");
        return None;
    };
    // (`M7_WORLD` holds the format's folder)
    let at = std::path::PathBuf::from(at);
    let v11 = at.join("v11");
    let root = if v11.is_dir() { v11 } else { at };
    let all = Bricks::regions_uncached(&root).unwrap();
    Some((root, all))
}

/// How far apart two places of the setts' pattern are [m], the pattern's whole tiles off.
fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    (0..2).map(|i| ((a[i] - b[i] + 0.5 * TILE[i]).rem_euclid(TILE[i]) - 0.5 * TILE[i]).abs()).fold(0.0, f64::max)
}

/// Triangles laid in setts, as drawn: corners (world) and their places on the paving [m],
/// found by the 4 m squares they touch.
#[derive(Default)]
struct Drawn(HashMap<(i32, i32), Vec<[([f64; 3], [f64; 2]); 3]>>);

impl Drawn {
    fn square(v: f64) -> i32 {
        (v / 4.0).floor() as i32
    }

    /// Takes a mesh of the setts' group, standing at `at`. It must carry the pattern.
    fn add(&mut self, m: &Mesh, at: [f64; 3]) {
        let pos = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        let Some(VertexAttributeValues::Float32x2(uv)) = m.attribute(Mesh::ATTRIBUTE_UV_0) else {
            panic!("a mesh of setts without the pattern's coordinates, at {at:?}");
        };
        assert_eq!(uv.len(), pos.len());
        for k in 0..pos.len() / 3 {
            let t: [([f64; 3], [f64; 2]); 3] = std::array::from_fn(|c| {
                let (p, u) = (pos[3 * k + c], uv[3 * k + c]);
                ([p[0] as f64 + at[0], p[1] as f64, p[2] as f64 + at[2]], [u[0] as f64 * TILE[0], u[1] as f64 * TILE[1]])
            });
            let span = |i: usize| {
                let v = t.map(|c| c.0[i]);
                Self::square(v[0].min(v[1]).min(v[2]))..=Self::square(v[0].max(v[1]).max(v[2]))
            };
            for i in span(0) {
                for j in span(2) {
                    self.0.entry((i, j)).or_default().push(t);
                }
            }
        }
    }

    /// The places on the paving of the setts drawn at (x, z), within `m` of height `y`.
    fn at(&self, x: f64, z: f64, y: f64, m: f64) -> Vec<[f64; 2]> {
        let near = self.0.get(&(Self::square(x), Self::square(z))).map_or(&[][..], |v| v);
        let hit = |t: &[([f64; 3], [f64; 2]); 3]| {
            let [a, b, c] = t.map(|c| c.0);
            let det = (b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2]);
            if det.abs() < 1e-9 {
                return None;
            }
            let u = ((x - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (z - a[2])) / det;
            let v = ((b[0] - a[0]) * (z - a[2]) - (x - a[0]) * (b[2] - a[2])) / det;
            // (a millimetre or so past an edge: the corners are rounded)
            if u < -2e-3 || v < -2e-3 || u + v > 1.002 {
                return None;
            }
            let mix = |a: f64, b: f64, c: f64| a + u * (b - a) + v * (c - a);
            ((mix(a[1], b[1], c[1]) - y).abs() < m).then(|| std::array::from_fn(|i| mix(t[0].1[i], t[1].1[i], t[2].1[i])))
        };
        near.iter().filter_map(hit).collect()
    }
}

/// Every stone street of the bricks is drawn with the setts' pattern. From the records:
/// each sample of a road laid in stone, over the length of road it stands for, at its middle
/// and half way to either edge. Where the brick's terrain has stone at such a point, the
/// pictures the game draws there, near and mid (`world_view::cut_read`) and the whole chunk
/// (`world_view::whole_read`), have a triangle of setts (inside a junction, whose paving
/// is drawn in cells, but for a few points where the stone ends), and its pattern is at the
/// place on the paving that the terrain gives the tyres. The mid pictures come in two sizes,
/// quarters of a chunk and its bricks: each has them all.
#[test]
fn every_stone_street_is_drawn_with_the_pattern() {
    let Some((_, regions)) = regions() else { return };
    /// The mid pictures among the four kinds.
    const MID: [usize; 2] = [1, 2];
    let mut wrong: Vec<String> = Vec::new();
    let (mut stone, mut stone_felt) = (0.0f64, 0.0f64);
    for b in &regions {
        let f = &b.frame;
        let mut bricks: Vec<Cell> = b.brick_cells().into_iter().filter_map(Cell::from_id).collect();
        bricks.sort();
        // Metres of stone street: in the records; felt as stone at the middle; drawn so there.
        let (mut metres, mut felt, mut drawn) = (0.0f64, 0.0f64, 0.0f64);
        let mut edges = [0usize; 4];
        let mut off_at: Vec<String> = Vec::new();
        let (mut points, mut off_place, mut worst) = ([0usize; 4], [0usize; 4], [0.0f64; 4]);
        for brick in bricks {
            let full = b.full(brick).unwrap();
            // (by chunk: the point, its share of the road's length if it is the middle)
            let mut ask: BTreeMap<Cell, Vec<([f64; 3], f64, usize)>> = BTreeMap::new();
            for (ri, r) in full.scene.roads.iter().enumerate() {
                for (k, q) in r.samples.iter().enumerate().filter(|(_, q)| q.surf == surf::STONE) {
                    if f.cell(q.p[0], q.p[1], BRICK_LEVEL) != brick {
                        continue;
                    }
                    let half = |j: Option<usize>| j.and_then(|j| r.samples.get(j)).map_or(0.0, |o| 0.5 * (o.s - q.s).abs());
                    let len = half(k.checked_sub(1)) + half(Some(k + 1));
                    for (d, len) in [(0.0, len), (-0.5 * q.hw[0], 0.0), (0.5 * q.hw[1], 0.0)] {
                        let p = [q.p[0] + d * q.n[0], q.p[1] + d * q.n[1]];
                        if f.cell(p[0], p[1], BRICK_LEVEL) == brick {
                            ask.entry(f.cell(p[0], p[1], CHUNK_LEVEL)).or_default().push(([p[0], q.y, p[1]], len, ri));
                        }
                    }
                }
            }
            if ask.is_empty() {
                continue;
            }
            let t = SceneTerrain::new(&full.scene);
            for (c, asked) in ask {
                // (a piece is drawn with the thing it belongs to, which may be filed in the
                // chunk beside: the chunks round this one too)
                let mut seen: [Drawn; 4] = Default::default();
                for c in std::iter::once(c).chain(c.neighbours().into_iter().flatten()) {
                    if !b.brick_cells().contains(&c.parent(BRICK_LEVEL).id()) {
                        continue;
                    }
                    let origin = crate::world_bake::build_origin(f, c);
                    let (_, _, at, cut) = crate::world_view::cut_read(b, c, origin, true, (Preset::Low, 0));
                    for (place, g, m, _) in cut.unwrap() {
                        if g == LAYER_SETTS {
                            let kind = match place.detail {
                                Detail::Near => 0,
                                Detail::Mid if place.within.len() > 1 => 1,
                                Detail::Mid => 2,
                            };
                            seen[kind].add(&m, at);
                        }
                    }
                    let (at, whole) = crate::world_view::whole_read(b.chunk(c, m7_scene::meshfile::Kind::ChunkFull).unwrap(), origin, "");
                    for (g, m, _, _) in whole {
                        if g == LAYER_SETTS {
                            seen[3].add(&m, at);
                        }
                    }
                }
                for (p, len, ri) in asked {
                    metres += len;
                    let y = m7_physics::Terrain::height_near(&t, p[0], p[2], p[1] + 0.3);
                    let Some(place) = t.sett_place(p[0], p[2], y + 0.3) else { continue };
                    // (a junction's paving is drawn in cells, stone or not each, 0.5 m
                    // near and up to 3 m mid: where stone ends in it, the drawn edge is not
                    // quite the felt one)
                    let in_junction = t.patch_sdf(p[0], p[2]).is_some();
                    felt += len;
                    let mut all = true;
                    for (k, what) in ["near", "mid brick", "mid quarter", "whole"].into_iter().enumerate() {
                        points[k] += 1;
                        // (`mid`'s triangles are up to 3 m long: `setts_triangles_carry_their_place`)
                        let tol = if MID.contains(&k) { 0.25 } else { 0.03 };
                        let e = seen[k].at(p[0], p[2], y, 0.5).into_iter().map(|q| apart(q, place)).fold(f64::INFINITY, f64::min);
                        if e.is_infinite() {
                            all = false;
                            if in_junction {
                                edges[k] += 1;
                                continue;
                            }
                            wrong.push(format!("{} {what}: {} at ({:.1}, {:.1})", brick.token(), full.scene.roads[ri].name, p[0], p[2]));
                        } else {
                            worst[k] = worst[k].max(e);
                            off_place[k] += (e > tol) as usize;
                            if e > tol && k == 0 {
                                off_at.push(format!("{} {} ({:.1}, {:.1}) {e:.2} m{}", brick.token(), full.scene.roads[ri].name, p[0], p[2], if in_junction { ", in a junction" } else { "" }));
                            }
                        }
                    }
                    if all {
                        drawn += len;
                    }
                }
            }
        }
        println!(
            "{}: {metres:.0} m of stone street in the records, {felt:.0} m felt as stone, {drawn:.0} m drawn with the pattern; places off by more than 30 mm (mid 0.25 m), of {points:?} points near, mid brick, mid quarter and whole: {off_place:?}, worst {worst:.3?} m; of them missed inside junctions, where stone ends: {edges:?}",
            b.face
        );
        off_at.iter().for_each(|o| println!("  off its paving: {o}"));
        (stone, stone_felt) = (stone + metres, stone_felt + felt);
        for k in 0..4 {
            // (as `stream::tests::setts_triangles_carry_their_place`: 1 % near, 3 % mid)
            let few = |n: usize| n * 100 <= points[k] * if MID.contains(&k) { 3 } else { 1 };
            if !few(off_place[k]) || !few(edges[k]) {
                wrong.push(format!("{} of {} places off their paving, {} missed inside junctions (geometry {k})", off_place[k], points[k], edges[k]));
            }
        }
    }
    // (the lot's deck, a region of its own, has no stone street. Felt as stone is all of it but
    // where another road's asphalt crosses: 98.8 % of the first set of format v11)
    assert!(stone > 0.0 && stone_felt > 0.97 * stone, "{stone_felt:.0} of {stone:.0} m of stone street felt as stone");
    println!("{} points of stone drawn without setts:", wrong.len());
    for w in wrong.iter().take(60) {
        println!("  {w}");
    }
    assert!(wrong.is_empty(), "{} points of stone street drawn without setts", wrong.len());
}

/// A stone lane of the world scene is felt as it is drawn: the roadster driven along Via
/// Sant'Anna in Arco and along an asphalt street by the same way, with the game's own
/// simulation on the bricks as it reads them. On the lane every wheel meets setts, at the
/// place on the paving that the brick's record gives; its wheel load varies more than on
/// asphalt.
#[test]
fn a_stone_lane_is_felt_from_the_same_record() {
    let Some((root, regions)) = regions() else { return };
    let xyz = m7_scene::s2cell::xyz_of_latlon(45.9190, 10.8878);
    let Some((b, p)) = regions.iter().find_map(|b| {
        let p = b.frame.local_of(xyz);
        let c = b.frame.cell(p[0], p[1], BRICK_LEVEL);
        (c == Cell::of_latlon(45.9190, 10.8878, BRICK_LEVEL) && b.brick_cells().contains(&c.id())).then_some((b, p))
    }) else {
        eprintln!("*** SKIPPED: no brick of Arco in M7_WORLD ***");
        return;
    };
    let full = b.full(b.frame.cell(p[0], p[1], BRICK_LEVEL)).unwrap();
    let t = SceneTerrain::new(&full.scene);
    // The longest run of one surface of a road, off bridges and other roads' junctions
    // counted in: its samples.
    let run = |stone: bool, named: Option<&str>| {
        let fits = |q: &m7_scene::format::RoadSample| (q.surf == surf::STONE) == stone && (stone || q.surf == surf::ASPHALT);
        let roads = full.scene.roads.iter().filter(|r| named.is_none_or(|n| r.name == n) && r.kind == m7_scene::RoadKind::Street);
        let best = roads.flat_map(|r| r.samples.chunk_by(move |a, b| fits(a) && fits(b)).filter(move |c| fits(&c[0]))).max_by(|a, b| a.len().cmp(&b.len()));
        best.expect("a street of that surface").to_vec()
    };
    let mut sds = Vec::new();
    for (stone, way) in [(true, run(true, Some("Via Sant'Anna"))), (false, run(false, None))] {
        let mut sim = crate::sim::Sim::new();
        sim.cars[0].car = m7_physics::Car::new(crate::road_eval::road_setup());
        let i0 = 5;
        let ll = m7_scene::s2cell::latlon_of_xyz(b.frame.xyz(way[i0].p[0], way[i0].p[1]));
        crate::globe_jump::start(&mut sim, &root, ll).unwrap();
        let w = sim.world.clone().unwrap();
        let t0 = std::time::Instant::now();
        while !w.ready_near(way[i0].p) {
            w.pump(way[i0].p, &mut sim.layout);
            assert!(t0.elapsed().as_secs() < 30, "the ground was not read");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (a, n) = (way[i0].p, way[i0 + 3].p);
        sim.teleport_level(0, a, -(n[1] - a[1]).atan2(n[0] - a[0]), way[i0].y);
        let hold = RawInput { brake: 1.0, direct_pedals: true, direct_steer: true, ..Default::default() };
        for _ in 0..60 {
            sim.advance(1.0 / 60.0, &hold);
        }
        let (mut at, mut load) = (i0, Vec::new());
        let (mut on, mut setts, mut compared, mut far, mut worst, mut shifted) = (0usize, 0usize, 0usize, 0usize, 0.0f64, false);
        for _ in 0..60 * 40 {
            let cg = sim.cars[0].car.cg_position();
            let d = |q: &m7_scene::format::RoadSample| (q.p[0] - cg.x).hypot(q.p[1] - cg.z);
            while at + 1 < way.len() && d(&way[at + 1]) <= d(&way[at]) {
                at += 1;
            }
            let Some(aim) = way[at..].iter().find(|q| d(q) > 5.0) else { break };
            let tl = *sim.cars[0].car.telemetry();
            if tl.gear <= 0 && !shifted {
                sim.cars[0].queue_shift(true);
                shifted = true;
            }
            let fwd = sim.cars[0].car.chassis_pose().rotation * m7_physics::nalgebra::Vector3::x();
            let rel = [aim.p[0] - cg.x, aim.p[1] - cg.z];
            let alpha = (rel[0] * fwd.z * -1.0 + rel[1] * fwd.x).atan2(rel[0] * fwd.x + rel[1] * fwd.z);
            let info = sim.cars[0].car.info().full_lock_deg.abs().to_radians();
            let delta = (2.0 * sim.cars[0].car.params().wheelbase * alpha.sin() / rel[0].hypot(rel[1])).atan();
            let e = 15.0 / 3.6 - tl.speed;
            let raw = RawInput { steer: (delta / info).clamp(-1.0, 1.0), throttle: (0.15 + 0.25 * e).clamp(0.0, 1.0), brake: (-0.25 * e - 0.2).clamp(0.0, 1.0), direct_pedals: true, direct_steer: true, ..Default::default() };
            sim.advance(1.0 / 60.0, &raw);
            if tl.speed < 3.0 {
                continue;
            }
            load.push(tl.wheels[0].fz);
            for wh in &tl.wheels {
                let c = wh.contact;
                on += 1;
                if crate::feel::at(&sim, c.x, c.z, c.y) == Feel::Setts {
                    setts += 1;
                    // (the ground the wheels meet is a tile of its own: the same paving)
                    let own = w.terrain.tile_at(c.x, c.z).and_then(|t| t.terrain.sett_place(c.x, c.z, c.y + 0.3));
                    if let (Some(a), Some(b)) = (own, t.sett_place(c.x, c.z, c.y + 0.3)) {
                        compared += 1;
                        worst = worst.max(apart(a, b));
                        far += (apart(a, b) > 0.001) as usize;
                    }
                }
            }
        }
        assert!(sim.cars[0].fault.is_none(), "{:?}", sim.cars[0].fault);
        let mean = load.iter().sum::<f64>() / load.len() as f64;
        let sd = (load.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / load.len() as f64).sqrt();
        println!(
            "stone {stone}: {:.0} m of road, {} frames, {setts} of {on} wheel contacts on setts, front left load sd {sd:.0} N; the tile's place against the record's: worst {:.2} mm, {far} over 1 mm",
            way[at].s - way[i0].s,
            load.len(),
            worst * 1e3
        );
        assert!(load.len() > 120, "driven for {} frames", load.len());
        if stone {
            assert!(setts * 100 >= on * 98 && compared == setts && far == 0, "{setts} of {on} on setts, {compared} compared, {far} off their place");
        } else {
            assert!(setts * 100 <= on * 5, "{setts} of {on} on setts");
        }
        sds.push(sd);
    }
    assert!(sds[0] > sds[1], "{sds:?}");
}

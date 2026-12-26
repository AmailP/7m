//! Drive the physics car along 3 km of the baked `tusa-cefalu` scene at about 50 km/h with
//! a path follower (pure pursuit on the right-hand lane centre). Reads
//! `assets/scenes/tusa-cefalu.m7scene` (or `$M7_SCENES/`); skipped without it.

use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarParams, Controls, Terrain};
use m7_scene::shapes::lane_offset;
use m7_scene::format::{flags, StructKind};
use m7_scene::{Scene, SceneTerrain};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

const DT: f64 = 0.001;

fn scene() -> Option<&'static Scene> {
    static S: OnceLock<Option<Scene>> = OnceLock::new();
    S.get_or_init(|| {
        // (`M7_SCENES=DIR`: the scene in DIR instead, as the game reads it.)
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path = std::env::var_os("M7_SCENES").filter(|v| !v.is_empty()).map_or_else(|| root.join("assets/scenes"), PathBuf::from).join("tusa-cefalu.m7scene");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("{} not found: drive test skipped", path.display());
            return None;
        };
        Some(Scene::from_bytes(&bytes).expect("read scene"))
    })
    .as_ref()
}

/// A surface of its own for each test (they set the roughness).
fn terrain() -> Option<Arc<SceneTerrain>> {
    scene().map(|s| Arc::new(SceneTerrain::new(s)))
}

/// The 3 km of the route these tests drive: round the junction towards the motorway at
/// s 23209 (38.0114 N, 14.2173 E), with its slip roads and the one through a short tunnel.
const STRETCH: [f64; 2] = [21709.0, 24709.0];
const JUNCTION_S: f64 = 23209.0;

fn heading(car: &Car) -> [f64; 2] {
    let f = car.chassis_pose().rotation * Vector3::x();
    let h = f.x.hypot(f.z).max(1e-9);
    [f.x / h, f.z / h]
}

/// Road-wheel angle per unit `steer` (from a standstill calibration).
fn steer_gain(t: Arc<dyn Terrain>, x: f64, z: f64, yaw: f64) -> f64 {
    let mut car = Car::new(CarParams::scheggia());
    car.set_terrain(t);
    car.reset(Vector3::new(x, 0.05, z), yaw);
    for _ in 0..800 {
        car.step(DT, &Controls { steer: 0.2, brake: 1.0, ..Default::default() });
    }
    // Magnitude only: `steer` > 0 is to the right whatever the telemetry sign.
    (car.telemetry().road_wheel_angle / 0.2).abs()
}

struct Run {
    metres: f64,
    max_dev: f64,
    min_margin: f64,
    vert_g: [f64; 2],
    max_lat_g: f64,
    max_under: f64,
    steps: usize,
    secs: f64,
    /// Vertical g: count, sum, sum of squares; per wheel normal load: sum, sum of squares.
    vg: (f64, f64, f64),
    fz: [(f64, f64); 4],
}

impl Run {
    /// Standard deviation of the vertical acceleration [g] and the largest deviation from
    /// its mean.
    fn vert_rms(&self) -> f64 {
        let (n, a, b) = self.vg;
        (b / n - (a / n).powi(2)).max(0.0).sqrt()
    }
    /// Dynamic wheel load coefficient (std / mean of Fz), worst wheel.
    fn load_cv(&self) -> f64 {
        let n = self.vg.0;
        self.fz.iter().map(|&(a, b)| (b / n - (a / n).powi(2)).max(0.0).sqrt() / (a / n)).fold(0.0, f64::max)
    }
}

/// Follow road `ri` from `s0` to `s1` (s1 < s0: driving against the road direction, in
/// that direction's right lane) at `kmh`.
fn drive(t: &Arc<SceneTerrain>, ri: usize, s0: f64, s1: f64, kmh: f64) -> Run {
    drive_from(t, ri, s0, s1, kmh, false)
}

/// As `drive`; with `flying` the car starts at `kmh` in fifth gear.
fn drive_from(t: &Arc<SceneTerrain>, ri: usize, s0: f64, s1: f64, kmh: f64, flying: bool) -> Run {
    let dir = if s1 > s0 { 1.0 } else { -1.0 };
    let ss = t.samples(ri);
    let lane = |s: f64| {
        let i = (s.round().max(0.0) as usize).min(ss.len() - 1);
        dir * lane_offset(&ss[i]).max(1.5)
    };
    let (p0, yaw0, _) = t.road_point(ri, s0, lane(s0));
    let yaw0 = if dir > 0.0 { yaw0 } else { yaw0 + std::f64::consts::PI };
    let dyn_t: Arc<dyn Terrain> = t.clone();
    let gain = steer_gain(dyn_t.clone(), p0[0], p0[1], yaw0);
    assert!(gain.abs() > 0.01, "steering does not move the wheels: {gain}");
    let mut car = Car::new(CarParams::scheggia());
    car.set_terrain(dyn_t);
    car.reset(Vector3::new(p0[0], 0.05, p0[1]), yaw0);
    if flying {
        for k in 0..4000 {
            car.step(DT, &Controls { brake: 1.0, shift_up: k % 800 == 0 && car.gear() < 5, ..Default::default() });
        }
        car.set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
    }
    let wb = car.params().wheelbase;
    let v_set = kmh / 3.6;
    let (mut ie, mut s, mut steps) = (0.0, s0, 0usize);
    let mut run = Run { metres: 0.0, max_dev: 0.0, min_margin: f64::INFINITY, vert_g: [f64::INFINITY, f64::NEG_INFINITY], max_lat_g: 0.0, max_under: 0.0, steps: 0, secs: 0.0, vg: (0.0, 0.0, 0.0), fz: [(0.0, 0.0); 4] };
    let mut last_shift = -1.0;
    let t0 = Instant::now();
    let mut seg_hint = s0;
    while (s1 - s) * dir > 0.0 {
        let cg = car.cg_position();
        // Where we are along the road (search near the last value).
        let mut best = (f64::INFINITY, seg_hint);
        let mut k = seg_hint - 6.0;
        while k <= seg_hint + 6.0 {
            let (p, _, _) = t.road_point(ri, k, lane(k));
            let d2 = (p[0] - cg.x).powi(2) + (p[1] - cg.z).powi(2);
            if d2 < best.0 {
                best = (d2, k);
            }
            k += 0.25;
        }
        seg_hint = best.1;
        s = best.1;
        let v = car.telemetry().speed;
        let look = (0.9 * v).max(7.0);
        let (tp, _, _) = t.road_point(ri, s + dir * look, lane(s + dir * look));
        let f = heading(&car);
        let rel = [tp[0] - cg.x, tp[1] - cg.z];
        let right = [-f[1], f[0]];
        let alpha = (rel[0] * right[0] + rel[1] * right[1]).atan2(rel[0] * f[0] + rel[1] * f[1]);
        let delta = (2.0 * wb * alpha.sin() / look).atan();
        let steer = (delta / gain).clamp(-1.0, 1.0);
        let e = v_set - v;
        ie = (ie + e * DT).clamp(-5.0, 5.0);
        let u = 0.25 * e + 0.08 * ie;
        let mut c = Controls { steer, throttle: (0.15 + u).clamp(0.0, 1.0), brake: (-u - 0.3).clamp(0.0, 1.0), ..Default::default() };
        let tl = car.telemetry();
        let tm = car.time();
        if tm - last_shift > 1.0 && !flying {
            if tl.rpm > 5500.0 && car.gear() >= 1 && car.gear() < 5 {
                c.shift_up = true;
                last_shift = tm;
            } else if tl.rpm < 1800.0 && car.gear() > 1 {
                c.shift_down = true;
                last_shift = tm;
            }
        }
        car.step(DT, &c);
        steps += 1;
        assert!(car.state().iter().all(|x| x.is_finite()), "NaN at s = {s:.1}");
        let tl = car.telemetry();
        if tm > if flying { 5.5 } else { 3.0 } {
            // Deviation from the lane centre and margin to the asphalt edge.
            let Some(h) = t.locate(ri, cg.x, cg.z) else {
                panic!("left the road's reach at s = {s:.1}, t = {tm:.1} s, cg ({:.1}, {:.1}, {:.1}), speed {:.1}, gear {}, steer {steer:.2}, gain {gain:.3}", cg.x, cg.y, cg.z, tl.speed, car.gear());
            };
            let i = (h.s.round() as usize).min(ss.len() - 1);
            run.max_dev = run.max_dev.max((h.d - lane(h.s)).abs());
            for w in &tl.wheels {
                if let Some(hw) = t.locate(ri, w.contact.x, w.contact.z) {
                    let edge = if hw.d < 0.0 { ss[i].hw[0] } else { ss[i].hw[1] };
                    run.min_margin = run.min_margin.min(edge - hw.d.abs());
                }
            }
            run.vert_g = [run.vert_g[0].min(tl.vert_g), run.vert_g[1].max(tl.vert_g)];
            run.max_lat_g = run.max_lat_g.max(tl.lat_g.abs());
            run.max_under = run.max_under.max(tl.underbody_force);
            run.vg = (run.vg.0 + 1.0, run.vg.1 + tl.vert_g, run.vg.2 + tl.vert_g * tl.vert_g);
            for (k, w) in tl.wheels.iter().enumerate() {
                run.fz[k] = (run.fz[k].0 + w.fz, run.fz[k].1 + w.fz * w.fz);
            }
        }
        assert!(car.time() < 600.0, "too slow: stuck at s = {s:.1}");
    }
    run.metres = (s - s0).abs();
    run.steps = steps;
    run.secs = t0.elapsed().as_secs_f64();
    run
}

#[test]
fn drive_the_stretch_at_50() {
    let Some(t) = terrain() else { return };
    let (a, b) = (STRETCH[0] + 15.0, STRETCH[1] - 15.0);
    for (name, s0, s1) in [("eastbound", a, b), ("westbound", b, a)] {
        let r = drive(&t, 0, s0, s1, 50.0);
        println!(
            "{name}: {:.0} m, max deviation from the lane centre {:.2} m, smallest wheel margin to the asphalt edge {:.2} m, vertical g {:.2} .. {:.2} (rms {:.3}), wheel load variation {:.1} %, max lateral g {:.2}, max underbody force {:.0} N; {} steps in {:.2} s = {:.0} steps/s",
            r.metres, r.max_dev, r.min_margin, r.vert_g[0], r.vert_g[1], r.vert_rms(), 100.0 * r.load_cv(), r.max_lat_g, r.max_under, r.steps, r.secs, r.steps as f64 / r.secs
        );
        assert!(r.min_margin > 0.0, "a wheel left the asphalt");
        assert!(r.max_under < 1.0, "underbody touched: {} N", r.max_under);
        assert!(r.vert_g[0] > 0.5 && r.vert_g[1] < 1.6, "vertical g {:?}", r.vert_g);
    }
    // The slip road through the tunnel at the junction, up to its barrier.
    let sc = scene().unwrap();
    let tunnelled = (1..t.road_count()).find(|&ri| {
        sc.structures.iter().any(|st| st.road as usize == ri && st.kind == StructKind::Tunnel)
            && t.samples(ri).iter().any(|q| t.nearest_on(0, q.p[0], q.p[1]).is_some_and(|o| (o.0 - JUNCTION_S).abs() < 200.0))
    });
    let ri = tunnelled.expect("the slip road through the tunnel at the junction");
    let side_end = t.samples(ri).iter().filter(|s| s.flags & flags::CLOSED == 0).map(|s| s.s).fold(0.0, f64::max);
    let r = drive(&t, ri, 50.0, side_end - 15.0, 40.0);
    println!(
        "slip road (road {ri}, through the tunnel) up: {:.0} m, max deviation {:.2} m, wheel margin {:.2} m, vertical g {:.2} .. {:.2}, underbody {:.0} N",
        r.metres, r.max_dev, r.min_margin, r.vert_g[0], r.vert_g[1], r.max_under
    );
    assert!(r.min_margin > 0.0 && r.max_under < 1.0);
}

/// The straight of the stretch (s 21933-22128, plan radius over 1 km) at 130 km/h, flying
/// start in fifth gear: ride on the rough surface, and the same on glass.
#[test]
fn straight_at_130() {
    let Some(t) = terrain() else { return };
    for k in [1.0, 0.0] {
        t.set_roughness(k);
        let r = drive_from(&t, 0, 21875.0, 22125.0, 130.0, true);
        println!(
            "130 km/h, roughness x{k}: {:.0} m, vertical g {:.3} .. {:.3} (rms {:.4}), wheel load variation (std / mean, worst wheel) {:.1} %, max underbody force {:.0} N, smallest wheel margin {:.2} m",
            r.metres, r.vert_g[0], r.vert_g[1], r.vert_rms(), 100.0 * r.load_cv(), r.max_under, r.min_margin
        );
        assert!(r.max_under < 1.0, "underbody touched at 130 km/h: {} N", r.max_under);
        assert!(r.min_margin > 0.0);
        assert!(r.vert_g[0] > 0.5 && r.vert_g[1] < 1.5, "vertical g {:?}", r.vert_g);
    }
    t.set_roughness(1.0);
}

#[test]
fn physics_throughput_road_vs_flat() {
    let Some(t) = terrain() else { return };
    let run = |terrain: Option<Arc<dyn Terrain>>, x: f64, z: f64, yaw: f64| {
        let mut car = Car::new(CarParams::scheggia());
        if let Some(tt) = terrain {
            car.set_terrain(tt);
        }
        car.reset(Vector3::new(x, 0.05, z), yaw);
        // Rolling at ~30 km/h on a gentle steer for 10 s of simulated time.
        let t0 = Instant::now();
        for i in 0..10_000 {
            let thr = if car.telemetry().speed < 8.0 { 0.4 } else { 0.1 };
            car.step(DT, &Controls { throttle: thr, steer: 0.02 * (i as f64 * 1e-3).sin(), ..Default::default() });
        }
        10_000.0 / t0.elapsed().as_secs_f64()
    };
    let ss = t.samples(0);
    let o = &ss[JUNCTION_S as usize];
    let (p, yaw, _) = t.road_point(0, o.s, lane_offset(o));
    let road = run(Some(t.clone()), p[0], p[1], yaw);
    let flat = run(None, 0.0, 0.0, 0.0);
    // Raw lookup cost.
    let n = 200_000;
    let t0 = Instant::now();
    let mut acc = 0.0;
    for k in 0..n {
        let f = k as f64 / n as f64;
        acc += t.height(p[0] + 30.0 * f, p[1] + 3.0 * (f * 40.0).sin());
    }
    let ns = t0.elapsed().as_secs_f64() / n as f64 * 1e9;
    println!("physics steps/s: {road:.0} on the route, {flat:.0} on flat default ground; height lookup {ns:.0} ns ({acc:.0})");
    // (Asserted only with M7_PERF_ASSERT set, on an idle machine: a timing.)
    if std::env::var_os("M7_PERF_ASSERT").is_some() {
        assert!(road > 1500.0, "under 1.5x real time: {road}");
    }
}

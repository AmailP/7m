//! The hole detector's survey (see `M7_HOLE_CHECK` in the app): prints a shot list for
//! `7m --shots FILE`. Every camera is placed here from scene data (`look` shots: a world
//! eye and target), so a shot is the same picture on every run, and checked: at least
//! 1.2 m over the ground, road or deck under it, outside every building, wall, deck and the
//! railway's clearance, and the first 3 m towards the target clear of all of them; when
//! the wanted eye fails, nearby eyes are tried (turned about the target, higher, nearer or
//! farther, in a fixed order) and a shot with no valid eye is left out (counted on stderr).
//! Covered: the route every `STEP` m (chase, and from 10 m either side at 1.5 m over the
//! ground there), overviews every 300 m (25 m over the road, the hillsides 120 m off), the other roads every 150 m, the streets near a town every 40 m, every
//! structure's ends from both sides, the railway every 100 m from both sides (1.5 m over
//! the ground 9 m off the track, looking at the bed), every railway / road deck in the
//! scenery (viaducts, girder, arch and street decks) from both sides and from a road
//! passing under it.
//! `cargo run --release -p m7-scene --example hole_shots -- SCENE.m7scene OUTDIR [STEP] [TOWN] > shots.txt`
use m7_scene::format::{flags, scenery, wall, Scene};
use m7_scene::SceneTerrain;
use std::collections::HashMap;

const CELL: f64 = 16.0;

fn key(x: f64, z: f64) -> (i32, i32) {
    ((x / CELL).floor() as i32, (z / CELL).floor() as i32)
}

/// Solids the camera must stay out of, in a 16 m hash grid.
struct World<'a> {
    t: &'a SceneTerrain,
    scene: &'a Scene,
    /// Buildings by index.
    bld: HashMap<(i32, i32), Vec<u32>>,
    /// Wall segments: (wall, segment).
    wal: HashMap<(i32, i32), Vec<(u32, u32)>>,
    /// Railway segments: (line, segment).
    rail: HashMap<(i32, i32), Vec<(u32, u32)>>,
    /// Deck scenery segments: (scenery, segment).
    deck: HashMap<(i32, i32), Vec<(u32, u32)>>,
    /// The scene's walls and the derived ones (portal and taper walls).
    walls: Vec<m7_scene::format::Wall>,
    /// Tunnel portal blocks (the road tunnels' headwalls with their wings, the scenery
    /// portals' headwalls): centre (x, z), unit tangent out of the hill, unit normal,
    /// across [lo, hi], along [lo, hi] (out of the hill positive), height [lo, hi].
    portals: Vec<([f64; 2], [f64; 2], [f64; 2], [f64; 2], [f64; 2], [f64; 2])>,
    /// The village core's place point (`scenery_view::in_core`: houses drawn up to two
    /// storeys taller there).
    core: Option<[f64; 2]>,
}

fn seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l2 = (dx * dx + dz * dz).max(1e-12);
    let u = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
    ((p[0] - a[0] - u * dx).hypot(p[1] - a[1] - u * dz), u)
}

fn inside(pts: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut c = false;
    let n = pts.len();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            c = !c;
        }
    }
    c
}

fn add_box<T: Copy>(m: &mut HashMap<(i32, i32), Vec<T>>, x0: f64, z0: f64, x1: f64, z1: f64, v: T) {
    let (a, b) = (key(x0, z0), key(x1, z1));
    for i in a.0..=b.0 {
        for j in a.1..=b.1 {
            m.entry((i, j)).or_default().push(v);
        }
    }
}

impl<'a> World<'a> {
    fn new(scene: &'a Scene, t: &'a SceneTerrain) -> World<'a> {
        let mut w = World { t, scene, bld: HashMap::new(), wal: HashMap::new(), rail: HashMap::new(), deck: HashMap::new(), walls: Vec::new(), portals: Vec::new(), core: scene.places.iter().find(|p| p.name == "Castel di Tusa").map(|p| p.p) };
        // (the headwalls as drawn: `structures_view::portal`, wings 5.5 m beside the bore,
        // 0.4 m into the hill and 0.6 m out, to the hill just inside or 0.7 m over the crown;
        // `portal_scenery`: 3 m beside the bore, 0.5 m out and 3 m in, up to 5 m over the
        // crown)
        for st in scene.structures.iter().filter(|s| s.kind == m7_scene::format::StructKind::Tunnel) {
            let ri = st.road as usize;
            for (sp, out) in [(st.s[0], -1.0), (st.s[1], 1.0)] {
                let (p, yaw, y0) = t.road_point(ri, sp, 0.0);
                let tng = [out * yaw.cos(), -out * yaw.sin()];
                let n = [-tng[1], tng[0]];
                let q = [p[0] - 1.5 * tng[0], p[1] - 1.5 * tng[1]];
                let top = t.ground_at(q[0], q[1]).max(y0 + st.height + 0.7) + 0.3;
                w.portals.push((p, tng, n, [-st.half[0].max(st.half[1]) - 5.5, st.half[0].max(st.half[1]) + 5.5], [-0.4, 0.6], [y0 - 0.6, top]));
            }
        }
        for s in scene.scenery.iter().filter(|s| s.kind == scenery::PORTAL && s.pts.len() >= 2) {
            let (f, i) = (s.pts[0], s.pts[1]);
            let l = (i[0] - f[0]).hypot(i[2] - f[2]).max(1e-9);
            let tng = [-(i[0] - f[0]) / l, -(i[2] - f[2]) / l];
            let n = [-tng[1], tng[0]];
            w.portals.push(([f[0], f[2]], tng, n, [-s.half - 3.0, s.half + 3.0], [-3.0, 0.5], [f[1] - 1.5, f[1] + s.height + 5.3]));
        }
        for (k, b) in scene.buildings.iter().enumerate() {
            let (mut x0, mut z0, mut x1, mut z1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for p in &b.pts {
                (x0, z0, x1, z1) = (x0.min(p[0]), z0.min(p[1]), x1.max(p[0]), z1.max(p[1]));
            }
            add_box(&mut w.bld, x0 - 2.0, z0 - 2.0, x1 + 2.0, z1 + 2.0, k as u32);
        }
        let mut walls = scene.walls.clone();
        walls.extend(t.portal_walls());
        walls.extend(t.taper_walls());
        for (k, wl) in walls.iter().enumerate() {
            if wl.kind == wall::BORE || wl.kind == wall::KERB {
                continue;
            }
            for i in 0..wl.pts.len().saturating_sub(1) {
                let (a, b) = (wl.pts[i], wl.pts[i + 1]);
                let r = wl.thick + 2.0;
                add_box(&mut w.wal, a[0].min(b[0]) - r, a[1].min(b[1]) - r, a[0].max(b[0]) + r, a[1].max(b[1]) + r, (k as u32, i as u32));
            }
        }
        for (k, l) in scene.railway.iter().enumerate() {
            for i in 0..l.pts.len().saturating_sub(1) {
                let (a, b) = (l.pts[i], l.pts[i + 1]);
                add_box(&mut w.rail, a[0].min(b[0]) - 5.0, a[2].min(b[2]) - 5.0, a[0].max(b[0]) + 5.0, a[2].max(b[2]) + 5.0, (k as u32, i as u32));
            }
        }
        for (k, s) in scene.scenery.iter().enumerate() {
            if s.kind == scenery::PORTAL {
                continue;
            }
            for i in 0..s.pts.len().saturating_sub(1) {
                let (a, b) = (s.pts[i], s.pts[i + 1]);
                let r = s.half + 3.0;
                add_box(&mut w.deck, a[0].min(b[0]) - r, a[2].min(b[2]) - r, a[0].max(b[0]) + r, a[2].max(b[2]) + r, (k as u32, i as u32));
            }
        }
        w.walls = walls;
        w
    }

    /// The surface a camera at height `y` stands on (ground, road, deck: the highest level
    /// at or under `y`).
    fn floor(&self, x: f64, z: f64, y: f64) -> f64 {
        self.t.level_height(x, z, y)
    }

    /// Whether point `p` is inside (or within `pad` of) the ground, a deck, a building, a
    /// wall, a deck of the scenery or the railway's clearance.
    fn solid(&self, p: [f64; 3], pad: f64) -> bool {
        let (x, y, z) = (p[0], p[1], p[2]);
        let t = self.t;
        // Ground or a road level under the point, and a deck or hill just over it.
        let fl = self.floor(x, z, y);
        if y < fl + pad {
            return true;
        }
        // Inside the hill (the drawn ground over the point), unless in a tunnel's bore (a
        // level well under the ground, the point less than 4.5 m over it).
        let g = t.ground_at(x, z);
        if y < g + pad && !(fl < g - 1.0 && y < fl + 4.5) {
            return true;
        }
        let over = t.level_height(x, z, y + 2.5 + pad);
        if over > y - 0.05 && over < y + 2.5 + pad {
            return true;
        }
        let k = key(x, z);
        if let Some(v) = self.bld.get(&k) {
            for &i in v {
                let b = &self.scene.buildings[i as usize];
                // (as drawn: long blocks' fronts up to 0.8 m higher, houses in the village
                // core up to two storeys taller)
                let core = self.core.is_some_and(|c| (b.pts[0][0] - c[0]).hypot(b.pts[0][1] - c[1]) < 340.0);
                let top = b.floor + b.height + b.roof_h.max(0.0) + pad + if core { 7.0 } else { 1.0 };
                if y > top || y < b.foot - 1.0 {
                    continue;
                }
                if inside(&b.pts, [x, z]) {
                    return true;
                }
                let n = b.pts.len();
                if (0..n).any(|j| seg_dist([x, z], b.pts[j], b.pts[(j + 1) % n]).0 < pad + 0.3) {
                    return true;
                }
            }
        }
        for &(c, tng, n, across, along, ys) in &self.portals {
            let (dx, dz) = (x - c[0], z - c[1]);
            let (a, d) = (dx * tng[0] + dz * tng[1], dx * n[0] + dz * n[1]);
            if a > along[0] - pad && a < along[1] + pad && d > across[0] - pad && d < across[1] + pad && y > ys[0] - pad && y < ys[1] + pad {
                return true;
            }
        }
        if let Some(v) = self.wal.get(&k) {
            let hit = v.iter().any(|&(wi, si)| {
                    let wl = &self.walls[wi as usize];
                    let (i, j) = (si as usize, si as usize + 1);
                    let (d, u) = seg_dist([x, z], wl.pts[i], wl.pts[j]);
                    let top = wl.top[i] + u * (wl.top[j] - wl.top[i]);
                    let foot = wl.foot[i] + u * (wl.foot[j] - wl.foot[i]);
                    d < 0.5 * wl.thick + pad + 0.2 && y < top + pad && y > foot - 2.0
            });
            if hit {
                return true;
            }
        }
        if let Some(v) = self.rail.get(&k) {
            for &(li, si) in v {
                let l = &self.scene.railway[li as usize].pts;
                let (a, b) = (l[si as usize], l[si as usize + 1]);
                let (d, u) = seg_dist([x, z], [a[0], a[2]], [b[0], b[2]]);
                let ry = a[1] + u * (b[1] - a[1]);
                // (ballast, masts, the contact wire: 3 m either side, 6.6 m up; under a bed
                // standing over the ground its skirts close the bank down to the ground, up to
                // 15 m)
                let drop = (ry - self.t.ground_at(x, z)).clamp(0.0, 15.0);
                if d < 3.0 + pad && y > ry - 1.0 - drop && y < ry + 6.6 + pad {
                    return true;
                }
            }
        }
        if let Some(v) = self.deck.get(&k) {
            for &(di, si) in v {
                let s = &self.scene.scenery[di as usize];
                let (a, b) = (s.pts[si as usize], s.pts[si as usize + 1]);
                let (d, u) = seg_dist([x, z], [a[0], a[2]], [b[0], b[2]]);
                let top = a[1] + u * (b[1] - a[1]);
                let depth = s.height.max(0.5);
                // (the deck and its parapets; under it piers and arches: the column under
                // the deck is solid for a camera)
                if d < s.half + pad && y < top + 1.5 + pad && y > top - depth - pad - 0.5 {
                    return true;
                }
                if d < s.half + pad && y <= top - depth - 0.5 && (s.kind == scenery::RAIL_ARCH || s.kind == scenery::VIADUCT) {
                    // (piers stand under arch viaducts and road viaducts: no camera
                    // within the deck's width beneath them)
                    return true;
                }
            }
        }
        false
    }

    /// Whether an eye is valid for target `tg`: 1.2 m over its floor, not in a solid
    /// (0.5 m pad), the first 3 m towards the target clear (0.25 m pad).
    fn valid(&self, e: [f64; 3], tg: [f64; 3]) -> bool {
        if e[1] < self.floor(e[0], e[2], e[1]) + 1.2 || self.solid(e, 0.5) {
            return false;
        }
        // (the drawn ground is a 2-16 m lattice: no lattice vertex 2 m away above the eye)
        let fl = self.floor(e[0], e[2], e[1]);
        for (dx, dz) in [(2.0, 0.0), (-2.0, 0.0), (0.0, 2.0), (0.0, -2.0)] {
            let g = self.t.ground_at(e[0] + dx, e[2] + dz);
            if g > e[1] - 0.5 && !(fl < g - 1.0 && e[1] < fl + 4.5) {
                return false;
            }
        }
        let d = [tg[0] - e[0], tg[1] - e[1], tg[2] - e[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if len < 3.5 {
            return false;
        }
        let mut s = 0.25;
        while s <= 3.0 + 1e-9 {
            let f = s / len;
            if self.solid([e[0] + d[0] * f, e[1] + d[1] * f, e[2] + d[2] * f], 0.25) {
                return false;
            }
            s += 0.25;
        }
        true
    }

    /// The share of the line from the eye to 1.5 m short of the target that is clear.
    fn sight(&self, e: [f64; 3], tg: [f64; 3]) -> f64 {
        let d = [tg[0] - e[0], tg[1] - e[1], tg[2] - e[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let n = ((len - 1.5) / 0.5).max(1.0) as usize;
        for k in 1..=n {
            let f = (k as f64 * 0.5).min(len - 1.5) / len;
            if self.solid([e[0] + d[0] * f, e[1] + d[1] * f, e[2] + d[2] * f], 0.0) {
                return k as f64 / n as f64;
            }
        }
        1.0
    }

    /// An eye looking at `tg` from the horizontal direction `yaw` (radians, x = cos,
    /// z = sin), `dist` m away, `h` m over the surface there at or under `hint` (`None`:
    /// the target's height + 3 m): the wanted eye if valid with a clear line, else the
    /// first valid one of the variants with a clear line, else the valid one seeing
    /// farthest, else none.
    fn eye(&self, tg: [f64; 3], yaw: f64, dist: f64, h: f64, hint: Option<f64>) -> Option<[f64; 3]> {
        let mut best: Option<([f64; 3], f64)> = None;
        for dh in [0.0, 1.0, 2.5, 4.5, 7.0] {
            for dy in [0.0f64, 20.0, -20.0, 40.0, -40.0, 65.0, -65.0] {
                for fd in [1.0, 0.7, 1.4, 0.45] {
                    let a = yaw + dy.to_radians();
                    let (x, z) = (tg[0] + a.cos() * dist * fd, tg[2] + a.sin() * dist * fd);
                    let base = self.floor(x, z, hint.unwrap_or(tg[1] + 3.0));
                    let e = [x, base + h + dh, z];
                    if !self.valid(e, tg) {
                        continue;
                    }
                    let s = self.sight(e, tg);
                    if s >= 1.0 {
                        return Some(e);
                    }
                    if best.is_none_or(|b| s > b.1 + 1e-9) {
                        best = Some((e, s));
                    }
                }
            }
        }
        best.map(|b| b.0)
    }
}

struct Out<'a> {
    dir: &'a str,
    n: usize,
    skipped: Vec<String>,
}

impl Out<'_> {
    fn shot(&mut self, name: &str, e: Option<[f64; 3]>, tg: [f64; 3]) {
        match e {
            Some(e) => {
                println!(
                    "{}/{name}.png {:.1},{:.1},0,free look {:.2},{:.2},{:.2},{:.2},{:.2},{:.2}",
                    self.dir, tg[0], tg[2], e[0], e[1], e[2], tg[0], tg[1], tg[2]
                );
                self.n += 1;
            }
            None => self.skipped.push(name.to_string()),
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let scene = m7_scene::Scene::load(std::path::Path::new(&a[1])).expect("load");
    let step: f64 = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(150.0);
    let town = a.get(4).cloned().unwrap_or_else(|| "Castel di Tusa".into());
    let t = SceneTerrain::new(&scene);
    let w = World::new(&scene, &t);
    let mut out = Out { dir: &a[2], n: 0, skipped: Vec::new() };
    let open = |ri: usize| {
        let ss = t.samples(ri);
        let o: Vec<f64> = ss.iter().filter(|q| q.flags & flags::CLOSED == 0).map(|q| q.s).collect();
        (o.first().copied().unwrap_or(0.0), o.last().copied().unwrap_or(0.0))
    };
    // A point on road `ri` at `s`: (x, y, z) on the surface and the heading as a unit
    // vector (x, z).
    let road = |ri: usize, s: f64| {
        let (p, yaw, y) = t.road_point(ri, s.clamp(0.0, t.road_length(ri)), 0.0);
        ([p[0], y, p[1]], [yaw.cos(), -yaw.sin()])
    };
    // Chase: 6 m back along the road, 2.1 m up, looking 2 m ahead of the car at 0.7 m.
    let chase = |out: &mut Out, name: String, ri: usize, s: f64| {
        let (p, f) = road(ri, s);
        let (b, _) = road(ri, s - 6.0);
        let tg = [p[0] + 2.0 * f[0], p[1] + 0.7, p[2] + 2.0 * f[1]];
        let e = [b[0], w.floor(b[0], b[2], b[1] + 0.5) + 2.1, b[2]];
        let e = if w.valid(e, tg) { Some(e) } else { w.eye(tg, (b[2] - tg[2]).atan2(b[0] - tg[0]), 8.0, 2.1, Some(p[1] + 0.5)) };
        out.shot(&name, e, tg);
    };
    // From either side of the road: 10 m off, 1.5 m over the ground there.
    let side = |out: &mut Out, name: String, ri: usize, s: f64, left: bool, dist: f64| {
        let (p, f) = road(ri, s);
        let n = if left { [f[1], -f[0]] } else { [-f[1], f[0]] };
        let tg = [p[0], p[1] + 0.8, p[2]];
        out.shot(&name, w.eye(tg, n[1].atan2(n[0]), dist, 1.5, None), tg);
    };

    // The route.
    let (s0, s1) = open(0);
    let tunnels: Vec<[f64; 2]> = t.gaps(0).iter().filter(|g| g.kind == m7_scene::format::StructKind::Tunnel).map(|g| g.s).collect();
    let mut s = s0 + 20.0;
    while s < s1 {
        chase(&mut out, format!("r0_{s:05.0}_chase"), 0, s);
        if !tunnels.iter().any(|g| s > g[0] - 15.0 && s < g[1] + 15.0) {
            side(&mut out, format!("r0_{s:05.0}_left"), 0, s, true, 10.0);
            side(&mut out, format!("r0_{s:05.0}_right"), 0, s, false, 10.0);
        }
        s += step;
    }
    // Overviews every 300 m: from 25 m over the road, the hillsides 120 m off either side
    // (cracks in the ground, the near / far terrain seam).
    let mut s = s0 + 70.0;
    while s < s1 {
        let (p, f) = road(0, s);
        for (sd, sgn) in [("l", 1.0), ("r", -1.0)] {
            let n = [f[1] * sgn, -f[0] * sgn];
            let (x, z) = (p[0] + 120.0 * n[0], p[2] + 120.0 * n[1]);
            let tg = [x, t.ground_at(x, z), z];
            if tg[1] < t.sea_level() + 0.5 {
                continue;
            }
            // (the eye over the road, 25 m up, or failing that nearby)
            let e = [p[0] - 10.0 * n[0], p[1] + 25.0, p[2] - 10.0 * n[1]];
            let e = if w.valid(e, tg) { Some(e) } else { w.eye(tg, (-n[1]).atan2(-n[0]), 130.0, 25.0, Some(p[1] + 1.0)) };
            out.shot(&format!("ov_{s:05.0}_{sd}"), e, tg);
        }
        s += 300.0;
    }
    // The town's streets every 40 m, the other roads every 150 m.
    let tp = scene.places.iter().find(|p| p.name == town).map(|p| p.p);
    for ri in 1..t.road_count() {
        let (a0, a1) = open(ri);
        let street = t.is_street(ri);
        let st = if street { 40.0 } else { 150.0 };
        let mut s = a0 + 5.0_f64.min(0.5 * (a1 - a0));
        while s <= a1 {
            let (p, _) = road(ri, s);
            if !street || tp.is_some_and(|q| (p[0] - q[0]).hypot(p[2] - q[1]) < 900.0) {
                chase(&mut out, format!("road{ri}_{s:05.0}_chase"), ri, s);
            }
            s += st;
        }
    }
    // Every structure's ends, from both sides.
    for (k, st) in scene.structures.iter().enumerate() {
        let ri = st.road as usize;
        for (e, s) in [(0, st.s[0] - 6.0), (1, st.s[1] + 6.0)] {
            side(&mut out, format!("struct{k}_{e}_left"), ri, s, true, 14.0);
            side(&mut out, format!("struct{k}_{e}_right"), ri, s, false, 14.0);
        }
    }
    // The railway every 100 m from both sides: 9 m off the track, 1.5 m over the ground,
    // looking at the bed.
    let mut n = 0;
    for (li, l) in scene.railway.iter().enumerate() {
        let mut acc = 50.0;
        for wd in l.pts.windows(2) {
            let (p, q) = (wd[0], wd[1]);
            let len = (q[0] - p[0]).hypot(q[2] - p[2]);
            if len < 1e-6 {
                continue;
            }
            let (ux, uz) = ((q[0] - p[0]) / len, (q[2] - p[2]) / len);
            let mut u = 100.0 - acc;
            while u < len {
                let f = u / len;
                let tg = [p[0] + ux * u, p[1] + f * (q[1] - p[1]) + 0.1, p[2] + uz * u];
                for (sd, sgn) in [("a", 1.0), ("b", -1.0)] {
                    let (nx, nz) = (-uz * sgn, ux * sgn);
                    // (the eye on the ground beside the track: under the bed's level)
                    out.shot(&format!("rail{li}_{n:03}{sd}"), w.eye(tg, nz.atan2(nx), 9.0, 1.5, Some(tg[1] + 1.0)), tg);
                }
                n += 1;
                u += 100.0;
            }
            acc = (acc + len) % 100.0;
        }
    }
    // Decks in the scenery (viaducts, railway bridges, street decks): their middle and
    // ends from both sides 15 m off at 1.5 m over the ground under the deck, and from
    // under it: on a road passing beneath, 14 m from the crossing, looking at its soffit.
    for (k, sc) in scene.scenery.iter().enumerate() {
        if sc.kind == scenery::PORTAL || sc.pts.len() < 2 {
            continue;
        }
        let pts = &sc.pts;
        let total: f64 = pts.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][2] - p[0][2])).sum();
        let at = |u: f64| {
            let mut acc = 0.0;
            for p in pts.windows(2) {
                let l = (p[1][0] - p[0][0]).hypot(p[1][2] - p[0][2]);
                if acc + l >= u || std::ptr::eq(p, pts.windows(2).last().unwrap()) {
                    let f = ((u - acc) / l.max(1e-9)).clamp(0.0, 1.0);
                    let d = [(p[1][0] - p[0][0]) / l.max(1e-9), (p[1][2] - p[0][2]) / l.max(1e-9)];
                    return ([p[0][0] + f * (p[1][0] - p[0][0]), p[0][1] + f * (p[1][1] - p[0][1]), p[0][2] + f * (p[1][2] - p[0][2])], d);
                }
                acc += l;
            }
            (pts[0], [1.0, 0.0])
        };
        let depth = sc.height.max(0.5);
        for (tag, u) in [("m", 0.5 * total), ("e0", 2.0f64.min(0.5 * total)), ("e1", (total - 2.0).max(0.5 * total))] {
            let (c, d) = at(u);
            let tg = [c[0], c[1] - depth - 0.3, c[2]];
            for (sd, sgn) in [("a", 1.0), ("b", -1.0)] {
                let (nx, nz) = (-d[1] * sgn, d[0] * sgn);
                let g = t.ground_at(c[0] + nx * 15.0, c[2] + nz * 15.0);
                out.shot(&format!("deck{k}_{tag}{sd}"), w.eye(tg, nz.atan2(nx), 15.0, 1.5, Some(g.min(tg[1]) + 0.5)), tg);
            }
        }
        // A road under the middle part of the deck.
        let (c, _) = at(0.5 * total);
        if let Some((ri, s, _, _)) = t.nearest_section(c[0], c[2]) {
            let (p, f) = road(ri, s);
            if (p[0] - c[0]).hypot(p[2] - c[2]) < sc.half + 25.0 && p[1] < c[1] - depth - 2.0 {
                for (sd, sgn) in [("a", 1.0), ("b", -1.0)] {
                    let (b, _) = road(ri, s - 14.0 * sgn);
                    let tg = [p[0], c[1] - depth - 0.2, p[2]];
                    let e = [b[0], w.floor(b[0], b[2], p[1] + 0.5) + 1.5, b[2]];
                    let e = if w.valid(e, tg) { Some(e) } else { w.eye(tg, (-f[1] * sgn).atan2(-f[0] * sgn), 14.0, 1.5, Some(p[1] + 0.5)) };
                    out.shot(&format!("deck{k}_under{sd}"), e, tg);
                }
            }
        }
    }
    eprintln!("{} shots; {} without a valid camera: {}", out.n, out.skipped.len(), out.skipped.join(" "));
}

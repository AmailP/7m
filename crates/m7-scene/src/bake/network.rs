//! The road network of a scene from OSM: the route (one continuous ribbon along the ways
//! carrying the scene's road number, dual carriageways merged onto their midline) and the
//! links and side roads connected to it within a path distance (each its own ribbon).
//!
//! Ways are split at every vertex they share with another considered way (OSM node
//! identity = equal coordinates in the projected data) and joined again into ribbons at
//! nodes where nothing else meets them, or along the same OSM way.

use super::input::Way;
use super::line::{self, dist, P2};
use std::collections::{BinaryHeap, HashMap};

/// Highway classes that become drivable ribbons when connected to the route.
pub fn is_link_class(hwy: &str) -> bool {
    matches!(
        hwy,
        "motorway" | "trunk" | "primary" | "secondary" | "tertiary" | "motorway_link" | "trunk_link" | "primary_link" | "secondary_link" | "tertiary_link"
    )
}

/// Street classes made drivable inside a drivable area (`spec::Area`): residential, living
/// street, unclassified, plain road, service (not driveways), pedestrian open to motor
/// vehicles; never private or closed to motor vehicles, and never a passage through a
/// building (`tunnel=building_passage`), though cars may use one: no opening is drawn in
/// the house, and the street was built through its walls (Cefalù's Via Pierre).
pub fn is_street(w: &Way) -> bool {
    let ok = match w.tag("highway").unwrap_or("") {
        "residential" | "living_street" | "unclassified" | "road" => true,
        "service" => !matches!(w.tag("service"), Some("driveway") | Some("emergency_access")),
        "pedestrian" => matches!(w.tag("motor_vehicle").or(w.tag("vehicle")), Some("yes") | Some("destination") | Some("permissive")),
        _ => false,
    };
    ok && w.tag("area").is_none()
        && w.tag("tunnel") != Some("building_passage")
        && !matches!(w.tag("access"), Some("private") | Some("no"))
        && !matches!(w.tag("motor_vehicle"), Some("no") | Some("private"))
}

/// One-way streets whose only way in is a passage through a building
/// (`tunnel=building_passage`, which is not built, `is_street`), by way id: with the
/// passage left out, their only way in would be against their one-way, from their far
/// end, so they are not made driven streets (drawn as the ground between the houses). A
/// street split in several ways is followed: a one-way piece entered only from a piece
/// already left out is left out too. A way in is any other street or road (`is_street`,
/// `is_link_class`) touching the piece's entry node (its first point, its last for
/// `oneway=-1`). Cefalù's Via Pierre (OSM 759596217, 2 m wide, entered through a house at
/// 3 m headroom): built as a dead end from its far end it was 24% steep with a right-angle
/// bend barely wider than a car, and the street drive could not get through it either
/// way. (The owner's default, awaiting their word; their other options: its corner's real
/// splay measured from the lidar, or the passage built through the house.)
pub fn behind_passages(ways: &[Way]) -> std::collections::HashSet<u64> {
    let entry = |w: &Way| -> Option<(i64, i64)> {
        match w.tag("oneway") {
            Some("yes") | Some("1") | Some("true") => w.pts.first().map(|p| key(*p)),
            Some("-1") => w.pts.last().map(|p| key(*p)),
            _ => None,
        }
    };
    let passage = |o: &Way| o.tag("tunnel") == Some("building_passage") && is_street_but_passage(o);
    let road = |o: &Way| is_street(o) || o.tag("highway").is_some_and(is_link_class);
    // (the one-way streets and their entry nodes, then the ways touching each such node,
    // found once: the loop below looks only at those)
    let cands: Vec<(&Way, (i64, i64))> = ways
        .iter()
        .filter(|w| is_street(w))
        .filter_map(|w| entry(w).map(|n| (w, n)))
        .collect();
    let mut touching: std::collections::HashMap<(i64, i64), Vec<&Way>> =
        cands.iter().map(|c| (c.1, Vec::new())).collect();
    for o in ways {
        let mut seen = std::collections::HashSet::new();
        for p in &o.pts {
            let k = key(*p);
            if seen.insert(k) {
                if let Some(v) = touching.get_mut(&k) {
                    v.push(o);
                }
            }
        }
    }
    let mut out = std::collections::HashSet::new();
    loop {
        let mut grew = false;
        for &(w, n) in &cands {
            if out.contains(&w.id) {
                continue;
            }
            let near = || touching[&n].iter().copied().filter(|o| o.id != w.id);
            let fed = near().any(|o| passage(o) || out.contains(&o.id));
            let other = near().any(|o| road(o) && !out.contains(&o.id));
            if fed && !other {
                out.insert(w.id);
                grew = true;
            }
        }
        if !grew {
            return out;
        }
    }
}

/// `is_street` apart from the passage through a building.
fn is_street_but_passage(w: &Way) -> bool {
    let mut tags = w.tags.clone();
    tags.retain(|t| t.0 != "tunnel");
    is_street(&Way { id: w.id, tags, pts: Vec::new() })
}

/// A drivable area's outline: the `landuse=residential` polygons coming within `radius` of
/// a place, grown by `grow`.
pub struct AreaShape {
    pub name: String,
    pub polys: Vec<(Vec<P2>, [f64; 4])>,
    edges: super::index::SegIndex,
    grow: f64,
}

impl AreaShape {
    /// The area of a place: the residential polygons within `radius` of `centre`, or the
    /// drawn `outline` (local frame) when it has points; grown by `grow`.
    pub fn new(
        ways: &[Way],
        name: &str,
        centre: P2,
        radius: f64,
        grow: f64,
        outline: &[P2],
    ) -> AreaShape {
        let mut polys = Vec::new();
        if outline.len() >= 3 {
            let bb = outline.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
            polys.push((outline.to_vec(), bb));
        }
        for w in ways.iter().filter(|_| outline.len() < 3) {
            if w.tag("landuse") != Some("residential") || w.pts.len() < 4 || dist(w.pts[0], w.pts[w.pts.len() - 1]) > 0.01 {
                continue;
            }
            let ring = w.pts[..w.pts.len() - 1].to_vec();
            if !ring.iter().any(|p| dist(*p, centre) < radius) && !super::features::inside(&ring, centre) {
                continue;
            }
            let bb = ring.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
            polys.push((ring, bb));
        }
        let edges = super::index::SegIndex::new(
            polys
                .iter()
                .map(|(r, _)| {
                    let mut c = r.clone();
                    c.push(r[0]);
                    c
                })
                .collect(),
            32.0,
        );
        AreaShape { name: name.to_string(), polys, edges, grow }
    }

    /// A circle of `radius` round `centre` (a 72-sided polygon inscribed in it), for a
    /// town with no land-use polygons (`spec::Outline::Circle`).
    pub fn circle(name: &str, centre: P2, radius: f64, grow: f64) -> AreaShape {
        let ring: Vec<P2> = (0..72)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / 72.0;
                [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
            })
            .collect();
        let bb = [centre[0] - radius, centre[0] + radius, centre[1] - radius, centre[1] + radius];
        let mut closed = ring.clone();
        closed.push(ring[0]);
        let edges = super::index::SegIndex::new(vec![closed], 32.0);
        AreaShape { name: name.to_string(), polys: vec![(ring, bb)], edges, grow }
    }

    pub fn contains(&self, p: P2) -> bool {
        self.polys.iter().any(|(r, bb)| p[0] >= bb[0] && p[0] <= bb[1] && p[1] >= bb[2] && p[1] <= bb[3] && super::features::inside(r, p)) || self.edges.within(p, self.grow)
    }
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub way: usize,
    pub a: usize,
    pub b: usize,
    pub pts: Vec<P2>,
    pub len: f64,
    /// 1: one-way a -> b, -1: one-way b -> a, 0: two-way.
    pub oneway: i8,
}

pub struct Net {
    pub nodes: Vec<P2>,
    pub edges: Vec<Edge>,
    /// Per node: incident edge indices.
    pub adj: Vec<Vec<usize>>,
}

pub fn key(p: P2) -> (i64, i64) {
    ((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64)
}

pub fn oneway_of(w: &Way) -> i8 {
    match w.tag("oneway") {
        Some("yes") | Some("true") | Some("1") => 1,
        Some("-1") | Some("reverse") => -1,
        _ => {
            if matches!(w.tag("highway"), Some("motorway")) || w.tag("junction") == Some("roundabout") {
                1
            } else {
                0
            }
        }
    }
}

impl Net {
    /// Graph of the given ways, split at shared vertices.
    pub fn new(ways: &[Way], pick: &[usize]) -> Net {
        let mut count: HashMap<(i64, i64), usize> = HashMap::new();
        for &wi in pick {
            let w = &ways[wi];
            for (i, p) in w.pts.iter().enumerate() {
                let c = count.entry(key(*p)).or_insert(0);
                *c += if i == 0 || i + 1 == w.pts.len() { 2 } else { 1 };
            }
        }
        let mut nodes = Vec::new();
        let mut ids: HashMap<(i64, i64), usize> = HashMap::new();
        let mut node = |p: P2, nodes: &mut Vec<P2>| *ids.entry(key(p)).or_insert_with(|| {
            nodes.push(p);
            nodes.len() - 1
        });
        let mut edges = Vec::new();
        for &wi in pick {
            let w = &ways[wi];
            let ow = oneway_of(w);
            let mut cur: Vec<P2> = vec![w.pts[0]];
            let mut a = node(w.pts[0], &mut nodes);
            for (i, p) in w.pts.iter().enumerate().skip(1) {
                cur.push(*p);
                if i + 1 == w.pts.len() || count[&key(*p)] >= 2 {
                    let b = node(*p, &mut nodes);
                    let len = line::length(&cur);
                    if len > 0.01 {
                        edges.push(Edge { way: wi, a, b, pts: std::mem::take(&mut cur), len, oneway: ow });
                    }
                    cur = vec![*p];
                    a = b;
                }
            }
        }
        let mut adj = vec![Vec::new(); nodes.len()];
        for (ei, e) in edges.iter().enumerate() {
            adj[e.a].push(ei);
            adj[e.b].push(ei);
        }
        Net { nodes, edges, adj }
    }

    pub fn node_at(&self, p: P2) -> Option<usize> {
        self.nodes.iter().position(|q| dist(*q, p) < 0.02)
    }

    /// Shortest paths from `src` over edges accepted by `ok(edge, forward)`: (distance,
    /// previous edge) per node.
    pub fn dijkstra(&self, src: usize, ok: &dyn Fn(usize, bool) -> bool) -> (Vec<f64>, Vec<Option<usize>>) {
        let n = self.nodes.len();
        let mut d = vec![f64::INFINITY; n];
        let mut prev = vec![None; n];
        #[derive(PartialEq)]
        struct Q(f64, usize);
        impl Eq for Q {}
        impl PartialOrd for Q {
            fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for Q {
            fn cmp(&self, o: &Self) -> std::cmp::Ordering {
                o.0.total_cmp(&self.0)
            }
        }
        let mut h = BinaryHeap::new();
        d[src] = 0.0;
        h.push(Q(0.0, src));
        while let Some(Q(dd, u)) = h.pop() {
            if dd > d[u] {
                continue;
            }
            for &ei in &self.adj[u] {
                let e = &self.edges[ei];
                let (v, fwd) = if e.a == u { (e.b, true) } else { (e.a, false) };
                if !ok(ei, fwd) {
                    continue;
                }
                let nd = dd + e.len;
                if nd < d[v] {
                    d[v] = nd;
                    prev[v] = Some(ei);
                    h.push(Q(nd, v));
                }
            }
        }
        (d, prev)
    }

    /// Polyline of the path to `dst` from the `prev` tree.
    pub fn path(&self, prev: &[Option<usize>], dst: usize) -> (Vec<P2>, Vec<usize>) {
        let mut out: Vec<P2> = Vec::new();
        let mut used = Vec::new();
        let mut v = dst;
        while let Some(ei) = prev[v] {
            let e = &self.edges[ei];
            used.push(ei);
            let mut seg = e.pts.clone();
            if e.a == v {
                // We arrived at v from b: walking back means b -> a reversed.
            } else {
                seg.reverse();
            }
            // seg now runs from v backwards to the previous node.
            if out.is_empty() {
                out.extend(seg);
            } else {
                out.extend(seg.into_iter().skip(1));
            }
            v = if e.a == v { e.b } else { e.a };
        }
        out.reverse();
        used.reverse();
        (out, used)
    }
}

/// The route: (forward polyline A -> B, backward polyline B -> A reversed to run A -> B,
/// route edges, the net).
pub struct Route {
    pub fwd: Vec<P2>,
    pub bwd: Vec<P2>,
    pub net: Net,
    pub edges: Vec<usize>,
    pub ways: Vec<u64>,
    /// The ways the route net was built from (`net.edges[e].way` indexes this).
    pub pieces: Vec<Way>,
}

/// Station ranges along `centre` (1 m samples, station = index) of the route's ways tagged
/// tunnel (or covered) and bridge, merged where they overlap. A structure keeps its way's
/// name only when that name is not also the name of the road itself (of an untagged way
/// of the route).
pub fn route_tagged(r: &Route, centre: &[P2]) -> (Vec<(f64, f64, String)>, Vec<(f64, f64, String)>) {
    let idx = super::index::SegIndex::new(vec![centre.to_vec()], 16.0);
    let station = |p: P2| idx.nearest(p, 40.0).map(|h| h.seg as f64 + h.t);
    let is = |w: &Way, k: &str| w.tag(k).is_some_and(|v| v != "no");
    let road_names: Vec<&str> = r.edges.iter().map(|&e| &r.pieces[r.net.edges[e].way]).filter(|w| !is(w, "bridge") && !is(w, "tunnel") && !is(w, "covered")).filter_map(|w| w.tag("name")).collect();
    let mut out: (Vec<(f64, f64, String)>, Vec<(f64, f64, String)>) = (Vec::new(), Vec::new());
    for (kind, list) in [(0, &mut out.0), (1, &mut out.1)] {
        let mut v: Vec<(f64, f64, String)> = Vec::new();
        for &e in &r.edges {
            let w = &r.pieces[r.net.edges[e].way];
            let hit = if kind == 0 { is(w, "tunnel") || is(w, "covered") } else { is(w, "bridge") };
            if !hit {
                continue;
            }
            let pts = &r.net.edges[e].pts;
            let (Some(a), Some(b)) = (station(pts[0]), station(*pts.last().unwrap())) else { continue };
            let name = w.tag("name").filter(|n| !road_names.contains(n)).unwrap_or("").to_string();
            v.push((a.min(b), a.max(b), name));
        }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (a, b, n) in v {
            match list.last_mut() {
                Some(l) if a <= l.1 + 1.0 => {
                    l.1 = l.1.max(b);
                    if l.2.is_empty() {
                        l.2 = n;
                    }
                }
                _ => list.push((a, b, n)),
            }
        }
    }
    out
}

/// Heading [rad] of a polyline leaving its first point (over its first `look` metres).
fn heading_out(pts: &[P2], look: f64) -> f64 {
    let p0 = pts[0];
    let mut q = *pts.last().unwrap();
    let mut acc = 0.0;
    for w in pts.windows(2) {
        acc += dist(w[0], w[1]);
        if acc >= look {
            q = w[1];
            break;
        }
    }
    (q[1] - p0[1]).atan2(q[0] - p0[0])
}

fn turn(a: f64, b: f64) -> f64 {
    let mut d = (b - a) % std::f64::consts::TAU;
    if d > std::f64::consts::PI {
        d -= std::f64::consts::TAU;
    } else if d < -std::f64::consts::PI {
        d += std::f64::consts::TAU;
    }
    d.abs()
}

/// A gap in the route's road number, bridged.
pub struct Gap {
    pub from: P2,
    pub to: P2,
    pub edges: Vec<usize>,
    pub len: f64,
    pub roundabouts: usize,
    pub names: Vec<String>,
}

/// Where the ways carrying the road number break off (the number is missing on a bridge,
/// or the road runs through a town under street names), continue from each loose end
/// along the same highway class, at every node taking the way with the smallest heading
/// change (through a roundabout: around it, out by the exit closest to the heading it was
/// entered with), within the one-way rules, until a way with the number is reached again.
/// Loose ends whose number leaves the node walk against the traffic, so both directions
/// of a one-way pair are found. Returns the network of all candidate ways and the walks.
pub fn bridge_gaps(ways: &[Way], route_ref: &str, skip: &[u64]) -> (Net, Vec<Gap>) {
    let pick: Vec<usize> = (0..ways.len()).filter(|&i| ways[i].tag("highway").is_some_and(is_link_class) && ways[i].tag("area").is_none()).collect();
    let net = Net::new(ways, &pick);
    let is_ref = |ei: usize| ways[net.edges[ei].way].tag("ref") == Some(route_ref) && !skip.contains(&ways[net.edges[ei].way].id);
    let is_ring = |ei: usize| ways[net.edges[ei].way].tag("junction").is_some_and(|j| j == "roundabout" || j == "circular");
    // Components of the numbered network.
    let n = net.nodes.len();
    let mut comp = vec![usize::MAX; n];
    let mut nc = 0;
    for v0 in 0..n {
        if comp[v0] != usize::MAX || !net.adj[v0].iter().any(|&e| is_ref(e)) {
            continue;
        }
        let mut stack = vec![v0];
        comp[v0] = nc;
        while let Some(u) = stack.pop() {
            for &e in &net.adj[u] {
                if !is_ref(e) {
                    continue;
                }
                let v = if net.edges[e].a == u { net.edges[e].b } else { net.edges[e].a };
                if comp[v] == usize::MAX {
                    comp[v] = nc;
                    stack.push(v);
                }
            }
        }
        nc += 1;
    }
    // Can traffic go along edge e from node u to its other end?
    let can = |e: usize, u: usize| {
        let ed = &net.edges[e];
        ed.oneway == 0 || (ed.oneway == 1) == (ed.a == u)
    };
    // Points of edge e oriented from node u.
    let from = |e: usize, u: usize| {
        let mut p = net.edges[e].pts.clone();
        if net.edges[e].a != u {
            p.reverse();
        }
        p
    };
    let other = |e: usize, u: usize| if net.edges[e].a == u { net.edges[e].b } else { net.edges[e].a };
    let mut gaps: Vec<Gap> = Vec::new();
    for v0 in 0..n {
        let refs: Vec<usize> = net.adj[v0].iter().copied().filter(|&e| is_ref(e)).collect();
        if refs.len() != 1 {
            continue;
        }
        let e0 = refs[0];
        let class = ways[net.edges[e0].way].tag("highway").unwrap_or("").to_string();
        let start_comp = comp[v0];
        // rev = false: arrive at v0 with the traffic and go on; true: walk against it.
        for rev in [false, true] {
            let u0 = other(e0, v0);
            let ok_in = if rev { can(e0, v0) } else { can(e0, u0) };
            if !ok_in {
                continue;
            }
            // Walking direction ok for edge e from node u (forward: traffic u -> other;
            // backward: traffic other -> u).
            let step_ok = |e: usize, u: usize| if rev { can(e, other(e, u)) } else { can(e, u) };
            let mut p_in = from(e0, u0);
            let mut v = v0;
            let mut last = e0;
            let mut h = {
                p_in.reverse();
                heading_out(&p_in, 15.0) + std::f64::consts::PI
            };
            let mut path: Vec<usize> = Vec::new();
            let mut len = 0.0;
            let mut rings = 0;
            let mut done = false;
            let mut seen = vec![v0];
            while len < 8000.0 && path.len() < 400 {
                let cand: Vec<usize> = net.adj[v].iter().copied().filter(|&e| e != last && step_ok(e, v)).collect();
                if comp[v] != usize::MAX && v != v0 {
                    done = comp[v] != start_comp;
                    break;
                }
                let same: Vec<usize> = cand.iter().copied().filter(|&e| !is_ref(e) && (ways[net.edges[e].way].tag("highway") == Some(class.as_str()) || is_ring(e))).collect();
                let Some(&best) = same.iter().min_by(|&&a, &&b| turn(h, heading_out(&from(a, v), 15.0)).total_cmp(&turn(h, heading_out(&from(b, v), 15.0))).then(a.cmp(&b))) else { break };
                if is_ring(best) {
                    // Around the ring (in the walking direction) to the best exit.
                    let mut ring: Vec<(usize, usize)> = Vec::new(); // (ring edge, node after it)
                    let mut u = v;
                    let mut r = best;
                    let mut exits: Vec<(f64, usize, usize)> = Vec::new(); // (turn, ring index, exit edge)
                    while ring.len() < 64 {
                        let w = other(r, u);
                        ring.push((r, w));
                        if w == v {
                            break;
                        }
                        for &e in &net.adj[w] {
                            if !is_ring(e) && step_ok(e, w) && (ways[net.edges[e].way].tag("highway") == Some(class.as_str()) || is_ref(e)) {
                                exits.push((turn(h, heading_out(&from(e, w), 15.0)), ring.len(), e));
                            }
                        }
                        let Some(nx) = net.adj[w].iter().copied().find(|&e| e != r && is_ring(e) && step_ok(e, w)) else { break };
                        u = w;
                        r = nx;
                    }
                    let Some(&(_, upto, exit)) = exits.iter().min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))) else { break };
                    for &(e, _) in &ring[..upto] {
                        path.push(e);
                        len += net.edges[e].len;
                    }
                    rings += 1;
                    v = ring[upto - 1].1;
                    if is_ref(exit) {
                        done = true;
                        break;
                    }
                    let p = from(exit, v);
                    path.push(exit);
                    len += net.edges[exit].len;
                    last = exit;
                    let mut back = p.clone();
                    back.reverse();
                    h = heading_out(&back, 15.0) + std::f64::consts::PI;
                    v = other(exit, v);
                } else {
                    if turn(h, heading_out(&from(best, v), 15.0)) > 1.75 {
                        break;
                    }
                    let mut back = from(best, v);
                    path.push(best);
                    len += net.edges[best].len;
                    back.reverse();
                    h = heading_out(&back, 15.0) + std::f64::consts::PI;
                    last = best;
                    v = other(best, v);
                }
                if seen.contains(&v) {
                    break;
                }
                seen.push(v);
            }
            let mut key: Vec<usize> = path.clone();
            key.sort();
            if done && !path.is_empty() && !gaps.iter().any(|g| {
                let mut k = g.edges.clone();
                k.sort();
                k == key
            }) {
                let mut names: Vec<String> = Vec::new();
                for &e in &path {
                    let w = &ways[net.edges[e].way];
                    let nm = w.tag("name").map(str::to_string).unwrap_or_else(|| format!("way {}", w.id));
                    if names.last() != Some(&nm) {
                        names.push(nm);
                    }
                }
                gaps.push(Gap { from: net.nodes[v0], to: net.nodes[v], edges: path, len, roundabouts: rings, names });
            }
        }
    }
    (net, gaps)
}

/// Find the route along the ways tagged `ref = route_ref` (and the walks bridging its gaps,
/// see [`bridge_gaps`]): the two ends farthest apart, joined by the shortest path allowed by
/// the one-way tags in each direction. Ways in `skip` (`Spec::route_skip`) do not count as
/// carrying the number.
pub fn route(ways: &[Way], route_ref: &str, skip: &[u64]) -> Result<(Route, Vec<Gap>), String> {
    let refs: Vec<usize> = (0..ways.len()).filter(|&i| ways[i].tag("ref") == Some(route_ref) && ways[i].tag("highway").is_some() && !skip.contains(&ways[i].id)).collect();
    if refs.is_empty() {
        return Err(format!("no OSM ways with ref={route_ref}"));
    }
    let (full, gaps) = bridge_gaps(ways, route_ref, skip);
    // The numbered ways plus the bridging pieces (cut to the walked edges).
    let mut pieces: Vec<Way> = refs.iter().map(|&i| ways[i].clone()).collect();
    let mut seen = std::collections::BTreeSet::new();
    for g in &gaps {
        for &e in &g.edges {
            if seen.insert(e) {
                let mut w = ways[full.edges[e].way].clone();
                w.pts = full.edges[e].pts.clone();
                pieces.push(w);
            }
        }
    }
    let pick: Vec<usize> = (0..pieces.len()).collect();
    let net = Net::new(&pieces, &pick);
    let any = |_: usize, _: bool| true;
    // Double sweep for the farthest pair (in the largest component).
    let (d0, _) = net.dijkstra(net.edges[0].a, &any);
    let a = (0..net.nodes.len()).filter(|&i| d0[i].is_finite()).max_by(|&i, &j| d0[i].total_cmp(&d0[j])).unwrap();
    let (d1, _) = net.dijkstra(a, &any);
    let b = (0..net.nodes.len()).filter(|&i| d1[i].is_finite()).max_by(|&i, &j| d1[i].total_cmp(&d1[j])).unwrap();
    // Orient west -> east (increasing x).
    let (a, b) = if net.nodes[a][0] <= net.nodes[b][0] { (a, b) } else { (b, a) };
    let dir_ok = |ei: usize, fwd: bool| {
        let e = &net.edges[ei];
        e.oneway == 0 || (e.oneway == 1) == fwd
    };
    let (_, pf) = net.dijkstra(a, &dir_ok);
    let (_, pb) = net.dijkstra(b, &dir_ok);
    let (fwd, ef) = if pf[b].is_some() { net.path(&pf, b) } else { net.path(&net.dijkstra(a, &any).1, b) };
    let (mut bwd, eb) = if pb[a].is_some() { net.path(&pb, a) } else { net.path(&net.dijkstra(b, &any).1, a) };
    bwd.reverse();
    let mut edges = ef;
    for e in eb {
        if !edges.contains(&e) {
            edges.push(e);
        }
    }
    let mut ids: Vec<u64> = edges.iter().map(|&e| pieces[net.edges[e].way].id).collect();
    ids.sort();
    ids.dedup();
    Ok((Route { fwd, bwd, net, edges, ways: ids, pieces }, gaps))
}

/// Centre line of the route: the midline of the two directions where they run apart (a
/// dual carriageway, up to 30 m apart), with the separation there.
pub fn route_centre(r: &Route) -> (Vec<P2>, Vec<f64>) {
    let f = line::resample(&r.fwd, 1.0);
    let bwd = super::index::SegIndex::new(vec![r.bwd.clone()], 16.0);
    let mut mid = Vec::with_capacity(f.len());
    let mut sep = Vec::with_capacity(f.len());
    for p in &f {
        let q = bwd.nearest(*p, 30.0).map_or(*p, |h| h.p);
        let d = if bwd.within(*p, 30.0) { dist(*p, q) } else { f64::INFINITY };
        if d < 30.0 {
            mid.push([(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5]);
            sep.push(d);
        } else {
            mid.push(*p);
            sep.push(0.0);
        }
    }
    (mid, sep)
}

/// A link or side road ribbon as found in OSM.
#[derive(Clone, Debug)]
pub struct LinkLine {
    pub pts: Vec<P2>,
    pub ways: Vec<u64>,
    pub lanes: u8,
    pub oneway: bool,
    pub class: String,
    /// OSM name of the first way (empty if none).
    pub name: String,
    /// `overtaking=no` on the first way.
    pub no_overtaking: bool,
    /// Station ranges (along `pts`) tagged tunnel / bridge in OSM.
    pub tunnels: Vec<(f64, f64, String)>,
    pub bridges: Vec<(f64, f64, String)>,
    /// Path distance from the route at the first point.
    pub from_route: f64,
    /// Where the line was cut at the reach (a barrier goes there), along `pts`.
    pub cut: Option<f64>,
    /// A street of a drivable area (most of it inside the area, or of a street class).
    pub street: bool,
    /// Path distance from the route along the real lengths (build order of the streets).
    pub order: f64,
    /// Length of the line on an arm (`ArmBox`) [m].
    pub arm: f64,
    /// Station ranges along `pts` and the index (into the `ways` given) of their OSM way.
    pub parts: Vec<(f64, f64, usize)>,
    /// Steepest gradient its profile may have (`None`: the street default): the ways named
    /// in the spec, lanes to a site, are kept drivable.
    pub max_grade: Option<f64>,
}

/// A numbered road built whole between two places (`spec::Arm`): the stretch of the ways
/// carrying its number between the places is followed whatever its distance from the route.
pub struct ArmEnds {
    pub name: String,
    pub road_ref: String,
    /// The two places, in the local frame.
    pub ends: [P2; 2],
}

/// An edge lies between an arm's two places when going through it lengthens the way from
/// one to the other, along the numbered ways only, by no more than this [m]: the other
/// carriageway of a divided stretch and the far half of a roundabout are part of the arm.
const ARM_SLACK: f64 = 150.0;

impl ArmEnds {
    fn carries(&self, w: &Way) -> bool {
        w.tag("ref").is_some_and(|r| r.split(';').any(|x| x.trim() == self.road_ref))
    }

    /// The edges of `net` on the arm: those of the ways carrying its number (alone or in a
    /// `;` list) that lie between the numbered nodes nearest its two places (see
    /// `ARM_SLACK`). None when the number does not run from one to the other.
    pub fn edges(&self, net: &Net, ways: &[Way]) -> Option<Vec<bool>> {
        let on: Vec<bool> = net.edges.iter().map(|e| self.carries(&ways[e.way])).collect();
        let nearest = |p: P2| (0..net.nodes.len()).filter(|&v| net.adj[v].iter().any(|&e| on[e])).min_by(|&a, &b| dist(net.nodes[a], p).total_cmp(&dist(net.nodes[b], p)));
        let (a, b) = (nearest(self.ends[0])?, nearest(self.ends[1])?);
        let along = |e: usize, _: bool| on[e];
        let (da, _) = net.dijkstra(a, &along);
        let (db, _) = net.dijkstra(b, &along);
        if !da[b].is_finite() {
            return None;
        }
        Some((0..net.edges.len()).map(|ei| {
            let e = &net.edges[ei];
            on[ei] && (da[e.a] + e.len + db[e.b]).min(da[e.b] + e.len + db[e.a]) <= da[b] + ARM_SLACK
        }).collect())
    }
}

/// Steepest gradient of a way named in the spec (`Spec::streets`).
pub const NAMED_MAX_GRADE: f64 = 0.12;

/// Links and side roads connected to the route near `centre` (within `near` of it),
/// followed up to path distance `reach` from the route.
pub fn links(ways: &[Way], route: &Route, centre: &[P2], near: f64, reach: f64, areas: &[AreaShape], extra: &[u64], arms: &[ArmEnds]) -> Result<Vec<LinkLine>, String> {
    let route_ids: Vec<u64> = route.ways.clone();
    let in_area = |p: P2| areas.iter().any(|a| a.contains(p));
    // Streets inside an area, then streets sharing a node with those (leaving the area).
    let mut street_way = vec![false; ways.len()];
    let behind = behind_passages(ways);
    if !areas.is_empty() {
        let mut keys = std::collections::HashSet::new();
        for (i, w) in ways.iter().enumerate() {
            if is_street(w) && !behind.contains(&w.id) && w.pts.iter().any(|p| in_area(*p)) {
                street_way[i] = true;
                keys.extend(w.pts.iter().map(|p| key(*p)));
            }
        }
        for (i, w) in ways.iter().enumerate() {
            if !street_way[i] && is_street(w) && !behind.contains(&w.id) && w.pts.iter().any(|p| keys.contains(&key(*p))) {
                street_way[i] = true;
            }
        }
    }
    // Ways named in the spec (`Spec::streets`): streets wherever they are.
    let named: Vec<bool> = ways.iter().map(|w| extra.contains(&w.id)).collect();
    for (i, n) in named.iter().enumerate() {
        street_way[i] |= *n;
    }
    let pick: Vec<usize> = (0..ways.len())
        .filter(|&i| {
            let w = &ways[i];
            route_ids.contains(&w.id) || (w.tag("highway").is_some_and(is_link_class) && w.tag("area").is_none()) || street_way[i]
        })
        .collect();
    let net = Net::new(ways, &pick);
    let is_route = |ei: usize| route_ids.contains(&ways[net.edges[ei].way].id);
    // Edges inside an area (by their middle point) cost nothing: the area's network is
    // built whole; the reach counts from its edge.
    let ins: Vec<bool> = net
        .edges
        .iter()
        .map(|e| {
            if areas.is_empty() {
                return false;
            }
            let half = line::resample_n(&e.pts, 2);
            in_area(half[1])
        })
        .collect();
    let inside_node: Vec<bool> = (0..net.nodes.len()).map(|v| net.adj[v].iter().any(|&e| ins[e] && !is_route(e))).collect();
    // Edges of an arm, and edges that cost nothing: inside an area or on an arm (the reach
    // counts from an arm as it does from the route).
    let mut arm = vec![false; net.edges.len()];
    for a in arms {
        let on = a.edges(&net, ways).ok_or(format!("arm {} {}: no ways with that number run from one of its places to the other", a.road_ref, a.name))?;
        for (x, y) in arm.iter_mut().zip(on) {
            *x |= y;
        }
    }
    let free: Vec<bool> = (0..net.edges.len()).map(|e| ins[e] || arm[e]).collect();
    let route_node: Vec<bool> = (0..net.nodes.len()).map(|v| net.adj[v].iter().any(|&e| is_route(e))).collect();
    // Multi-source Dijkstra from route nodes near the centre line, over link edges.
    let close = |p: P2| centre.iter().step_by(4).any(|q| dist(*q, p) < near);
    let n = net.nodes.len();
    let mut d = vec![f64::INFINITY; n];
    let mut heap: Vec<(f64, usize)> = Vec::new();
    for v in 0..n {
        if route_node[v] && close(net.nodes[v]) && net.adj[v].iter().any(|&e| !is_route(e)) {
            d[v] = 0.0;
            heap.push((0.0, v));
        }
    }
    while let Some(k) = (0..heap.len()).min_by(|&i, &j| heap[i].0.total_cmp(&heap[j].0)) {
        let (dd, u) = heap.swap_remove(k);
        if dd > d[u] {
            continue;
        }
        for &ei in &net.adj[u] {
            if is_route(ei) {
                continue;
            }
            let e = &net.edges[ei];
            let v = if e.a == u { e.b } else { e.a };
            let nd = dd + if free[ei] { 0.0 } else { e.len };
            if nd < d[v] && !route_node[v] {
                d[v] = nd;
                heap.push((nd, v));
            }
        }
    }
    // The same over the real lengths (the order the streets are built in).
    let d_real: Vec<f64> = if areas.is_empty() {
        d.clone()
    } else {
        let mut dr = vec![f64::INFINITY; n];
        let mut heap: Vec<(f64, usize)> = Vec::new();
        for v in 0..n {
            if d[v] == 0.0 && route_node[v] {
                dr[v] = 0.0;
                heap.push((0.0, v));
            }
        }
        while let Some(k) = (0..heap.len()).min_by(|&i, &j| heap[i].0.total_cmp(&heap[j].0)) {
            let (dd, u) = heap.swap_remove(k);
            if dd > dr[u] {
                continue;
            }
            for &ei in &net.adj[u] {
                let e = &net.edges[ei];
                let v = if e.a == u { e.b } else { e.a };
                if !is_route(ei) && dd + e.len < dr[v] && !route_node[v] {
                    dr[v] = dd + e.len;
                    heap.push((dd + e.len, v));
                }
            }
        }
        dr
    };
    // Kept link edges: those starting within the reach; streets only inside an area or
    // leaving it from a node of its network (up to their next junction).
    let is_street_edge = |ei: usize| street_way[net.edges[ei].way] && !ways[net.edges[ei].way].tag("highway").is_some_and(is_link_class);
    let kept: Vec<usize> = (0..net.edges.len())
        .filter(|&ei| {
            let e = &net.edges[ei];
            !is_route(ei) && d[e.a].min(d[e.b]) < reach && (!is_street_edge(ei) || ins[ei] || inside_node[e.a] || inside_node[e.b] || named[e.way])
        })
        .collect();
    // A street edge running between two different nodes of kept streets is kept too: the
    // rule above stops each street leaving an area at its next junction, and would leave
    // out a single edge joining two of them outside the area (a gap in the network: the
    // lane from the station's parking to the street beside it at Castel di Tusa). One
    // pass, one edge: a stretch split in two (at a node of another way in the network, or
    // mapped as two ways meeting end to end) stays out.
    let kept: Vec<usize> = {
        let mut on = vec![false; net.nodes.len()];
        let mut was = vec![false; net.edges.len()];
        for &ei in &kept {
            was[ei] = true;
            if is_street_edge(ei) {
                on[net.edges[ei].a] = true;
                on[net.edges[ei].b] = true;
            }
        }
        let mut k = kept;
        k.extend((0..net.edges.len()).filter(|&ei| {
            let e = &net.edges[ei];
            !was[ei] && !is_route(ei) && is_street_edge(ei) && e.a != e.b && on[e.a] && on[e.b] && d[e.a].min(d[e.b]) < reach
        }));
        k
    };
    let kept_b: Vec<bool> = {
        let mut v = vec![false; net.edges.len()];
        for &e in &kept {
            v[e] = true;
        }
        v
    };
    let mut used = vec![false; net.edges.len()];
    let deg = |v: usize| net.adj[v].iter().filter(|&&e| kept_b[e]).count() + net.adj[v].iter().filter(|&&e| is_route(e)).count();
    let mut out = Vec::new();
    // Start chains from edges whose near end is closest to the route.
    let mut order = kept.clone();
    order.sort_by(|&x, &y| d[net.edges[x].a].min(d[net.edges[x].b]).total_cmp(&d[net.edges[y].a].min(d[net.edges[y].b])));
    for &e0 in &order {
        if used[e0] {
            continue;
        }
        // Grow both ways while the next edge continues (only two edges meet, or the same
        // OSM way goes on), with the same one-way kind; two one-way edges only where the
        // traffic goes on through the node (one arrives at it, the other leaves it: two
        // one-way streets both leaving a node are not one street).
        let arrives = |ei: usize, v: usize| {
            let x = &net.edges[ei];
            (x.oneway == 1 && x.b == v) || (x.oneway == -1 && x.a == v)
        };
        let mut chain: Vec<(usize, bool)> = vec![(e0, true)];
        used[e0] = true;
        for back in [false, true] {
            loop {
                let (le, lf) = if back { chain[0] } else { *chain.last().unwrap() };
                let e = &net.edges[le];
                // The node at the growing end.
                let v = if back == lf { e.a } else { e.b };
                let cand: Vec<usize> = net.adj[v].iter().copied().filter(|&x| x != le && kept_b[x]).collect();
                let pick = if !route_node[v] && deg(v) == 2 && cand.len() == 1 {
                    Some(cand[0])
                } else {
                    cand.iter().copied().find(|&x| net.edges[x].way == e.way)
                };
                let Some(nx) = pick else { break };
                if used[nx] || (net.edges[nx].oneway != 0) != (e.oneway != 0) || (e.oneway != 0 && arrives(le, v) == arrives(nx, v)) {
                    break;
                }
                let ne = &net.edges[nx];
                // Orientation of nx in chain order.
                let nf = if back { ne.b == v } else { ne.a == v };
                used[nx] = true;
                if back {
                    chain.insert(0, (nx, nf));
                } else {
                    chain.push((nx, nf));
                }
            }
        }
        // Assemble, then orient: one-way in travel direction, two-way away from the route.
        let mut pts: Vec<P2> = Vec::new();
        let mut segs: Vec<(usize, f64, f64)> = Vec::new();
        for &(ei, f) in &chain {
            let mut p = net.edges[ei].pts.clone();
            if !f {
                p.reverse();
            }
            let s0 = line::length(&pts);
            if pts.is_empty() {
                pts.extend(p);
            } else {
                pts.extend(p.into_iter().skip(1));
            }
            segs.push((ei, s0, line::length(&pts)));
        }
        let first = &net.edges[chain[0].0];
        let (start_node, end_node) = {
            let (e, f) = chain[0];
            let a = if f { net.edges[e].a } else { net.edges[e].b };
            let (e2, f2) = *chain.last().unwrap();
            let b = if f2 { net.edges[e2].b } else { net.edges[e2].a };
            (a, b)
        };
        let ow = first.oneway != 0;
        let reverse = if ow {
            // Travel direction of the first edge vs chain order.
            let (e, f) = chain[0];
            (net.edges[e].oneway == 1) != f
        } else {
            d[end_node] < d[start_node]
        };
        let total = line::length(&pts);
        if reverse {
            pts.reverse();
            segs = segs.into_iter().rev().map(|(e, a, b)| (e, total - b, total - a)).collect();
        }
        let d_start = if reverse { d[end_node] } else { d[start_node] };
        let order = if reverse { d_real[end_node] } else { d_real[start_node] };
        if total < 10.0 {
            continue;
        }
        let inside_len: f64 = segs.iter().filter(|s| ins[s.0]).map(|s| s.2 - s.1).sum();
        let street = segs.iter().any(|s| is_street_edge(s.0)) || inside_len > 0.5 * total;
        let mut wids: Vec<u64> = segs.iter().map(|s| ways[net.edges[s.0].way].id).collect();
        wids.dedup();
        let w0 = &ways[net.edges[segs[0].0].way];
        let lanes = w0.tag("lanes").and_then(|l| l.parse::<u8>().ok()).unwrap_or(if ow { 1 } else { 2 });
        let ranges = |k: &str| -> Vec<(f64, f64, String)> {
            let mut r: Vec<(f64, f64, String)> = Vec::new();
            for &(ei, a, b) in &segs {
                let w = &ways[net.edges[ei].way];
                if w.tag(k).is_some_and(|v| v != "no") {
                    let name = w.tag("name").unwrap_or("").to_string();
                    match r.last_mut() {
                        Some(l) if (l.1 - a).abs() < 0.5 && l.2 == name => l.1 = b,
                        _ => r.push((a, b, name)),
                    }
                }
            }
            r
        };
        let tunnels = ranges("tunnel");
        let bridges = ranges("bridge");
        // Cut at the reach; inside a tunnel or on a bridge move the cut to 10 m before the
        // structure's far end (a barrier inside a tunnel, near the far portal).
        let mut cut = None;
        // Along the line, the inside of an area costs nothing.
        let cost_end = d_start + segs.iter().filter(|s| !free[s.0]).map(|s| s.2 - s.1).sum::<f64>();
        // (a way named in the spec is built whole)
        let named_chain = segs.iter().all(|s| named[net.edges[s.0].way]);
        if cost_end > reach && !named_chain {
            let mut c = reach - d_start;
            if segs.iter().any(|s| free[s.0]) {
                let mut acc = d_start;
                for &(ei, a, b) in &segs {
                    if free[ei] {
                        continue;
                    }
                    if acc + (b - a) > reach {
                        c = a + (reach - acc);
                        break;
                    }
                    acc += b - a;
                }
            }
            for st in tunnels.iter().chain(&bridges) {
                if c > st.0 && c < st.1 {
                    c = (st.1 - 10.0).max(c);
                }
            }
            if c < total - 1.0 {
                cut = Some(c.max(10.0));
            }
        }
        out.push(LinkLine {
            pts,
            ways: wids,
            lanes,
            oneway: ow,
            class: w0.tag("highway").unwrap_or("").to_string(),
            name: w0.tag("name").unwrap_or("").to_string(),
            no_overtaking: w0.tag("overtaking") == Some("no"),
            tunnels,
            bridges,
            from_route: d_start,
            cut,
            street,
            order,
            arm: segs.iter().filter(|s| arm[s.0]).map(|s| s.2 - s.1).sum(),
            parts: segs.iter().map(|&(ei, a, b)| (a, b, net.edges[ei].way)).collect(),
            max_grade: named_chain.then_some(NAMED_MAX_GRADE),
        });
    }
    // Priority: two-way roads first, then by lanes and length; then the streets, nearest
    // the route first (each is pinned to the ribbons before it).
    out.sort_by(|a, b| {
        a.street.cmp(&b.street).then_with(|| {
            if a.street {
                a.order.total_cmp(&b.order).then(line::length(&b.pts).total_cmp(&line::length(&a.pts)))
            } else {
                (a.oneway, std::cmp::Reverse(a.lanes)).cmp(&(b.oneway, std::cmp::Reverse(b.lanes))).then(line::length(&b.pts).total_cmp(&line::length(&a.pts)))
            }
        })
    });
    Ok(out)
}

#[cfg(test)]
mod arm_tests {
    use super::*;

    /// An arm is the numbered road between its two places: both carriageways of a divided
    /// stretch, not the road beyond the places, not a road with another number.
    #[test]
    fn an_arm_is_its_road_between_its_places() {
        let way = |id: u64, r: &str, pts: &[P2]| Way { id, tags: vec![("highway".into(), "primary".into()), ("ref".into(), r.into())], pts: pts.to_vec() };
        let ways = vec![
            // West of the first place, the stretch between the places (bowing 400 m north,
            // with a divided part), east of the second place.
            way(1, "SS240", &[[-500.0, 0.0], [0.0, 0.0]]),
            way(2, "SS240", &[[0.0, 0.0], [300.0, -400.0], [600.0, 0.0]]),
            way(3, "SS240;SS249", &[[600.0, 0.0], [700.0, -8.0], [800.0, 0.0]]),
            way(4, "SS249; SS240", &[[600.0, 0.0], [700.0, 8.0], [800.0, 0.0]]),
            way(5, "SS240", &[[800.0, 0.0], [1000.0, 0.0]]),
            way(6, "SS240", &[[1000.0, 0.0], [1500.0, 0.0]]),
            // Other numbers leaving it.
            way(7, "SS240dir", &[[300.0, -400.0], [300.0, -900.0]]),
            way(8, "SS249", &[[800.0, 0.0], [800.0, 500.0]]),
        ];
        let pick: Vec<usize> = (0..ways.len()).collect();
        let net = Net::new(&ways, &pick);
        let arm = ArmEnds { name: "a".into(), road_ref: "SS240".into(), ends: [[5.0, 10.0], [995.0, -10.0]] };
        let on = arm.edges(&net, &ways).unwrap();
        let ids: std::collections::BTreeSet<u64> = (0..net.edges.len()).filter(|&e| on[e]).map(|e| ways[net.edges[e].way].id).collect();
        assert_eq!(ids.into_iter().collect::<Vec<_>>(), [2, 3, 4, 5]);
        // A number that does not join the two places.
        let none = ArmEnds { name: "n".into(), road_ref: "SS240dir".into(), ends: [[0.0, 0.0], [1000.0, 0.0]] };
        assert!(none.edges(&net, &ways).is_some_and(|on| on.iter().filter(|x| **x).count() <= 1));
        let gone = ArmEnds { name: "g".into(), road_ref: "SS1".into(), ends: [[0.0, 0.0], [1000.0, 0.0]] };
        assert!(gone.edges(&net, &ways).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(id: u64, tags: &[(&str, &str)], pts: &[P2]) -> Way {
        Way { id, tags: tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), pts: pts.to_vec() }
    }

    /// Two drivable areas on a route, a street leaving each, and a street outside both
    /// joining the ends of those two: the joining street is built (it was left out, a gap
    /// between two drivable streets, at Castel di Tusa's station).
    #[test]
    fn a_street_joining_two_kept_streets_is_kept() {
        let res = [("highway", "residential")];
        let square = |x0: f64| vec![[x0, 10.0], [x0 + 100.0, 10.0], [x0 + 100.0, 100.0], [x0, 100.0], [x0, 10.0]];
        let ways = vec![
            way(1, &[("highway", "primary"), ("ref", "SS1")], &[[-100.0, 0.0], [50.0, 0.0], [550.0, 0.0], [700.0, 0.0]]),
            way(2, &[("landuse", "residential")], &square(0.0)),
            way(3, &[("landuse", "residential")], &square(500.0)),
            // into each area from the route
            way(10, &res, &[[50.0, 0.0], [50.0, 60.0]]),
            way(11, &res, &[[550.0, 0.0], [550.0, 60.0]]),
            // leaving each area, up to their next junction
            way(20, &res, &[[50.0, 60.0], [150.0, 60.0], [250.0, 60.0]]),
            way(21, &res, &[[550.0, 60.0], [450.0, 60.0], [350.0, 60.0]]),
            // the street joining them, outside both areas
            way(30, &res, &[[250.0, 60.0], [300.0, 60.0], [350.0, 60.0]]),
            // a street leaving a kept street's end to nowhere stays out
            way(31, &res, &[[250.0, 60.0], [250.0, 160.0]]),
        ];
        let (route, _) = route(&ways, "SS1", &[]).unwrap();
        let centre: Vec<P2> = (0..=800).map(|i| [-100.0 + i as f64, 0.0]).collect();
        let area = AreaShape::new(&ways, "town", [300.0, 50.0], 400.0, 5.0, &[]);
        let lines = links(&ways, &route, &centre, 25.0, 1000.0, &[area], &[], &[]).unwrap();
        let built: Vec<u64> = lines.iter().flat_map(|l| l.ways.iter().copied()).collect();
        for id in [10, 11, 20, 21, 30] {
            assert!(built.contains(&id), "way {id} not built: {built:?}");
        }
        assert!(!built.contains(&31), "{built:?}");
    }

    /// Two one-way streets that both leave a node (and meet nothing else there) are two
    /// ribbons, each built in its own direction of travel, not one street.
    #[test]
    fn one_way_streets_leaving_a_node_are_not_one_ribbon() {
        let res = [("highway", "residential")];
        let one = [("highway", "residential"), ("oneway", "yes")];
        let ways = vec![
            way(1, &[("highway", "primary"), ("ref", "SS1")], &[[-100.0, 0.0], [50.0, 0.0], [200.0, 0.0]]),
            way(2, &[("landuse", "residential")], &[[0.0, 10.0], [100.0, 10.0], [100.0, 100.0], [0.0, 100.0], [0.0, 10.0]]),
            way(10, &res, &[[50.0, 0.0], [50.0, 40.0]]),
            // both leave (20, 80) and run down to (50, 40)
            way(20, &one, &[[20.0, 80.0], [20.0, 40.0], [50.0, 40.0]]),
            way(21, &one, &[[20.0, 80.0], [70.0, 80.0], [70.0, 40.0], [50.0, 40.0]]),
        ];
        let (route, _) = route(&ways, "SS1", &[]).unwrap();
        let centre: Vec<P2> = (0..=300).map(|i| [-100.0 + i as f64, 0.0]).collect();
        let area = AreaShape::new(&ways, "town", [50.0, 50.0], 200.0, 5.0, &[]);
        let lines = links(&ways, &route, &centre, 25.0, 1000.0, &[area], &[], &[]).unwrap();
        for id in [20, 21] {
            let with: Vec<&LinkLine> = lines.iter().filter(|l| l.ways.contains(&id)).collect();
            assert_eq!(with.len(), 1, "way {id}");
            assert_eq!(with[0].ways, vec![id], "way {id} joined to another");
            // built from where it starts, (20, 80)
            assert!(dist(with[0].pts[0], [20.0, 80.0]) < 0.01, "way {id} reversed: {:?}", with[0].pts);
        }
    }

    /// A street's passage through a building is no street (no way through the house is
    /// drawn); the street either side of it is.
    #[test]
    fn a_passage_through_a_building_is_not_a_street() {
        let lane = [("highway", "residential")];
        let passage = [("highway", "residential"), ("tunnel", "building_passage")];
        assert!(is_street(&way(1, &lane, &[[0.0, 0.0], [10.0, 0.0]])));
        assert!(!is_street(&way(2, &passage, &[[0.0, 0.0], [10.0, 0.0]])));
        assert!(is_street(&way(3, &[("highway", "residential"), ("tunnel", "yes")], &[[0.0, 0.0], [10.0, 0.0]])));
    }

    /// A one-way street entered only through a passage through a building is not driven,
    /// nor its continuation; with another street or road at its entry, or two-way, it is.
    #[test]
    fn a_one_way_street_behind_a_passage_is_not_driven() {
        let one = [("highway", "residential"), ("oneway", "yes")];
        let back = [("highway", "residential"), ("oneway", "-1")];
        let two = [("highway", "residential")];
        let tert = [("highway", "tertiary")];
        let passage = [("highway", "residential"), ("oneway", "yes"), ("tunnel", "building_passage")];
        let p = |id, pts: &[[f64; 2]]| way(id, &passage, pts);
        // passage 1 -> one-way 2 -> one-way 3 (split street): both left out
        let ways = vec![p(1, &[[0.0, 0.0], [10.0, 0.0]]), way(2, &one, &[[10.0, 0.0], [40.0, 0.0]]), way(3, &one, &[[40.0, 0.0], [60.0, 9.0]])];
        let b = behind_passages(&ways);
        assert!(b.contains(&2) && b.contains(&3) && !b.contains(&1), "{b:?}");
        // a two-way street at the entry: driven
        let mut w2 = ways.clone();
        w2.push(way(4, &two, &[[10.0, 0.0], [10.0, 30.0]]));
        assert!(behind_passages(&w2).is_empty());
        // a tertiary road at the entry: driven
        let mut w3 = ways.clone();
        w3.push(way(5, &tert, &[[10.0, -30.0], [10.0, 0.0], [10.0, 30.0]]));
        assert!(behind_passages(&w3).is_empty());
        // oneway=-1 drawn the other way: its entry is its last point
        let w4 = vec![p(1, &[[0.0, 0.0], [10.0, 0.0]]), way(6, &back, &[[40.0, 0.0], [10.0, 0.0]])];
        assert!(behind_passages(&w4).contains(&6));
        // a two-way street behind a passage: driven
        let w5 = vec![p(1, &[[0.0, 0.0], [10.0, 0.0]]), way(7, &two, &[[10.0, 0.0], [40.0, 0.0]])];
        assert!(behind_passages(&w5).is_empty());
    }
}

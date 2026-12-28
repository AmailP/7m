//! A landmark's model (`<key>.glb`) as the game takes it: its parts, each about its own foot, and
//! beside each the plain shapes a car hits of it
//! (docs/superpowers/specs/2026-12-28-overrides-design.md, "Models"). Any landmark is taken, by
//! what its file is: the root named by the key; `solid_<part>` and `solid_<part>_<n>` the shapes
//! of a part; the node a part names as its `m7_lighter` what is drawn of it from far; every other
//! node a part. No part may have the key's own name, which is the root's: a
//! landmark of one part still names the part for what it is (`tower`, and in it `walls`).
//!
//! The file's axes are +X east, +Y up and -Z north. Here a place is (east, up, north), or
//! (east, north) seen from above, in metres from the part's foot (`own`, the one step between).
//! Where a part's node stands in the file is for looking at the whole in Blender: the game stands
//! a part where a place's file says (`placed`), so a shape must stand with its part.

use crate::glb::axes;
use crate::model_contract::{Contract, MaterialIs};
use crate::models::{self, Node};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// The landmarks whose files are in `assets/models/landmarks/`.
#[cfg(test)]
pub(crate) const LANDMARKS: [&str; 1] = ["arco-castle"];

/// How the name of a shape begins.
const SOLID: &str = "solid_";

/// A shape a car hits: an upright convex prism about its part's foot.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Solid {
    /// Seen from above, counter-clockwise: (east, north) [m].
    pub outline: Vec<[f64; 2]>,
    /// Over the part's zero [m].
    pub foot: f64,
    pub top: f64,
}

/// A part of a landmark.
pub(crate) struct LandmarkPart {
    pub name: String,
    pub near: Drawn,
    /// What is drawn in its place from far, where the model has it.
    pub lighter: Option<Drawn>,
    pub solids: Vec<Solid>,
}

/// Triangles to draw, about a part's foot.
pub(crate) struct Drawn {
    /// Three a triangle: (east, up, north) [m].
    pub corners: Vec<[f32; 3]>,
    /// Each corner's colour, sRGB as `MeshBuilder::colour`.
    pub colours: Vec<[f32; 4]>,
}

impl LandmarkPart {
    /// What is drawn of it: from far its lighter version, where it has one.
    pub fn drawn(&self, far: bool) -> &Drawn {
        self.lighter.as_ref().filter(|_| far).unwrap_or(&self.near)
    }
}

impl Drawn {
    fn of(n: &Node) -> Drawn {
        let corner = |p: &[f32; 3]| own(*p).map(|v| v as f32);
        Drawn {
            corners: n.mesh.pos.iter().map(corner).collect(),
            colours: n.mesh.col.iter().map(|c| models::srgb(*c)).collect(),
        }
    }
}

pub(crate) struct Landmark {
    pub key: String,
    pub parts: Vec<LandmarkPart>,
}

/// A corner as the shared reader has it (in the cars' axes) as (east, up, north).
fn own(p: [f32; 3]) -> [f64; 3] {
    let [x, y, z] = axes::vector(p).map(f64::from);
    [x, y, -z]
}

/// Whether two figures are the same to a millimetre: the file has them as `f32`.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

/// Twice the area to the left of o-a-b: above 0 where a to b turns counter-clockwise about o.
fn turn(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// The corners of the convex shape round `p`, counter-clockwise (monotone chain).
fn hull(mut p: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let mut out: Vec<[f64; 2]> = Vec::new();
    for _ in 0..2 {
        let start = out.len();
        for &q in &p {
            while out.len() >= start + 2 && turn(out[out.len() - 2], out[out.len() - 1], q) <= 1e-6
            {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
        p.reverse();
    }
    out
}

impl Solid {
    /// The node as an upright convex prism; the error says what else it is.
    fn of(n: &Node) -> Result<Solid, String> {
        let all: Vec<[f64; 3]> = n.mesh.pos.iter().map(|p| own(*p)).collect();
        if all.is_empty() {
            return Err("a shape with no triangles".into());
        }
        let foot = all.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let top = all.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        if top - foot < 0.1 {
            return Err(format!("no upright prism: from {foot} to {top} m"));
        }
        let at = |y: f64| -> Vec<[f64; 2]> {
            let level = all.iter().filter(|p| same(p[1], y));
            level.map(|p| [p[0], p[2]]).collect()
        };
        let (low, high) = (at(foot), at(top));
        if low.len() + high.len() != all.len() {
            return Err("no upright prism: a corner between its foot and its top".into());
        }
        let over = |a: &[[f64; 2]], b: &[[f64; 2]]| {
            a.iter()
                .all(|p| b.iter().any(|q| same(p[0], q[0]) && same(p[1], q[1])))
        };
        if !(over(&low, &high) && over(&high, &low)) {
            return Err("no upright prism: its top is not over its foot".into());
        }
        // The shape round its top's corners, against the triangles that lie in its top.
        let outline = hull(high);
        let round: f64 = (2..outline.len())
            .map(|i| turn(outline[0], outline[i - 1], outline[i]))
            .sum();
        if round < 0.01 {
            return Err("no upright prism: it stands on no ground".into());
        }
        let seen = |p: &[f64; 3]| [p[0], p[2]];
        let lid: f64 = (all.chunks_exact(3))
            .filter(|t| t.iter().all(|p| same(p[1], top)))
            .map(|t| turn(seen(&t[0]), seen(&t[1]), seen(&t[2])).abs())
            .sum();
        if (round - lid).abs() > 0.01 {
            let (lid, round) = (0.5 * lid, 0.5 * round);
            return Err(format!(
                "not convex: a top of {lid:.2} m2 in an outline of {round:.2}"
            ));
        }
        Ok(Solid { outline, foot, top })
    }
}

/// Which of the parts the shape `solid` is of; the error says what is wrong with its name.
fn part_of(solid: &str, parts: &[&str]) -> Result<usize, String> {
    let rest = solid.strip_prefix(SOLID).unwrap_or_default();
    let number = |n: &str| n.parse::<u32>().is_ok_and(|v| v > 0 && v.to_string() == n);
    let of = |p: &&str| {
        let n = rest.strip_prefix(p);
        n.is_some_and(|n| n.is_empty() || n.strip_prefix('_').is_some_and(number))
    };
    let mut found = (0..parts.len()).filter(|&i| of(&parts[i]));
    match (found.next(), found.next()) {
        (Some(i), None) => Ok(i),
        (Some(i), Some(j)) => Err(format!(
            "a shape of \"{}\" or of \"{}\": its name says both",
            parts[i], parts[j]
        )),
        _ => Err("a shape of no part of this model".into()),
    }
}

/// What a node says is drawn in its place from far.
fn says_lighter(n: &Node) -> Option<&serde_json::Value> {
    n.extras.as_ref()?.get("m7_lighter")
}

/// For each of the nodes `drawn`, the part whose lighter version it is, where it is one: both by
/// their number. What is wrong goes to `bad`.
fn lighter_of(drawn: &[&Node], solids: &[&Node], bad: &mut Vec<String>) -> Vec<Option<usize>> {
    let mut of: Vec<Option<usize>> = vec![None; drawn.len()];
    for n in solids.iter().filter(|n| says_lighter(n).is_some()) {
        let name = &n.name;
        bad.push(format!(
            "node \"{name}\": it is never drawn, and has a lighter version"
        ));
    }
    for (i, n) in drawn.iter().enumerate() {
        let Some(says) = says_lighter(n) else {
            continue;
        };
        let found = match says.as_str() {
            None => Err(format!("its m7_lighter, {says}, is no node's name")),
            Some(l) if l == n.name => Err("it names itself as its lighter version".to_string()),
            Some(l) if solids.iter().any(|s| s.name == l) => Err(format!(
                "its lighter version is \"{l}\", a shape a car hits, which is never drawn"
            )),
            Some(l) => (drawn.iter().position(|d| d.name == l))
                .ok_or_else(|| format!("its lighter version is \"{l}\", no node of this model")),
        };
        let found = found.and_then(|k| match of[k] {
            Some(p) => Err(format!(
                "its lighter version is \"{}\", which is \"{}\"'s already",
                drawn[k].name, drawn[p].name
            )),
            None => Ok(k),
        });
        match found {
            Ok(k) => of[k] = Some(i),
            Err(e) => bad.push(format!("node \"{}\": {e}", n.name)),
        }
    }
    for (k, i) in of.iter().enumerate() {
        let Some(i) = i else { continue };
        let (light, part) = (drawn[k], &drawn[*i].name);
        if says_lighter(light).is_some() {
            bad.push(format!(
                "node \"{}\": it is the lighter version of \"{part}\", and has one itself",
                light.name
            ));
        }
        if light.at.translation.distance(drawn[*i].at.translation) > 0.001 {
            bad.push(format!(
                "node \"{}\": it stands apart from \"{part}\", whose lighter version it is, in the file",
                light.name
            ));
        }
    }
    of
}

/// `key` for as long as the program runs, as a `Contract` has its root: one copy of each, however
/// often its file is read again. (To go when `Contract` owns its root's name, which waits for the
/// change that reads the trees' models from `overrides/`: it edits `tree_models` now.)
fn kept(key: &str) -> &'static str {
    static KEYS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut keys = KEYS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = keys.get(key) {
        return k;
    }
    let k: &'static str = String::from(key).leak();
    keys.insert(k);
    k
}

/// What the shared reader holds a landmark's file to: its root's name, and no image.
fn contract(key: &str) -> Contract {
    Contract {
        root: kept(key),
        parts: vec![],
        may: vec![],
        repeats: vec![],
        also: |_| true,
        materials: |_| Ok(MaterialIs::Fixed),
    }
}

/// The model `bytes` of the landmark `key`, or everything wrong with it.
pub(crate) fn landmark(key: &str, bytes: &[u8]) -> Result<Landmark, String> {
    let file = format!("{key}.glb");
    let model = models::read(&file, bytes, &contract(key)).map_err(|mut e| {
        let twice = format!("node \"{key}\" is there twice");
        if let Some(p) = e.problems.iter_mut().find(|p| **p == twice) {
            *p += ": the root has the model's key as its name, so no part may (name it for what it is)";
        }
        e.to_string()
    })?;
    let (solids, drawn): (Vec<&Node>, Vec<&Node>) =
        (model.nodes.iter()).partition(|n| n.name.starts_with(SOLID));
    let mut bad = Vec::new();
    if drawn.is_empty() {
        bad.push("no part in it".to_string());
    }
    // (The turn of a node is not the game's: it would be lost without a word.)
    for n in &model.nodes {
        if n.at.rotation.xyz().length() > 1e-4 {
            bad.push(format!(
                "node \"{}\" is turned (apply the turn to its mesh)",
                n.name
            ));
        }
    }
    let of = lighter_of(&drawn, &solids, &mut bad);
    let mut parts = Vec::new();
    // (each part's place among `parts`, by its number among the nodes)
    let mut place = vec![0; drawn.len()];
    for (i, n) in drawn.iter().enumerate() {
        if n.mesh.pos.is_empty() {
            bad.push(format!("node \"{}\": it has no triangles", n.name));
        }
        if of[i].is_none() {
            place[i] = parts.len();
            let light = of.iter().position(|p| *p == Some(i));
            parts.push(LandmarkPart {
                name: n.name.clone(),
                near: Drawn::of(n),
                lighter: light.map(|k| Drawn::of(drawn[k])),
                solids: Vec::new(),
            });
        }
    }
    let names: Vec<&str> = drawn.iter().map(|n| n.name.as_str()).collect();
    for n in solids {
        let shape = part_of(&n.name, &names).and_then(|i| {
            if of[i].is_some() {
                return Err("a shape of a lighter version: a car hits the part's own".into());
            }
            if n.at.translation.distance(drawn[i].at.translation) > 0.001 {
                return Err("it stands apart from its part in the file".into());
            }
            Ok((place[i], Solid::of(n)?))
        });
        match shape {
            Ok((i, s)) => parts[i].solids.push(s),
            Err(e) => bad.push(format!("node \"{}\": {e}", n.name)),
        }
    }
    if bad.is_empty() {
        let key = key.to_string();
        Ok(Landmark { key, parts })
    } else {
        Err(format!("{file}: {}", bad.join("; ")))
    }
}

/// How far a place seen from above, (east, north), is outside a shape's outline [m] (0 inside).
#[cfg(test)]
impl Solid {
    pub(crate) fn outside(&self, p: [f64; 2]) -> f64 {
        let k = self.outline.len();
        let edges = || (0..k).map(|i| (self.outline[i], self.outline[(i + 1) % k]));
        if edges().all(|(a, b)| turn(a, b, p) >= 0.0) {
            return 0.0;
        }
        edges()
            .map(|(a, b)| {
                let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
                let along = (q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]);
                let s = along.clamp(0.0, 1.0);
                (q[0] - s * d[0]).hypot(q[1] - s * d[1])
            })
            .fold(f64::INFINITY, f64::min)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::glb;
    use crate::models::{tests::a_box, ModelFile};
    use std::path::PathBuf;

    const PARTS: [&str; 5] = ["keep", "summit_tower", "ring_wall", "long_wall", "palace"];
    const MATERIALS: [&str; 6] = [
        "opening",
        "rock",
        "solid",
        "stone",
        "stone_pale",
        "stone_worn",
    ];

    /// How far a drawn corner may stand outside its solid shape, seen from above [m]. (A choice:
    /// the windows' frames and dark panes stand up to 6 cm proud of a wall.)
    const PROUD: f64 = 0.3;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn bytes(path: &str) -> Vec<u8> {
        let path = root().join(path);
        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    const CASTLE: &str = "assets/models/landmarks/arco-castle.glb";

    /// Arco's castle as the game takes it.
    pub(crate) fn castle() -> Landmark {
        landmark("arco-castle", &bytes(CASTLE)).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The castle's file as the shared reader has it, its materials told apart.
    fn file() -> ModelFile {
        let known = Contract {
            materials: |m| match MATERIALS.contains(&m) {
                true => Ok(MaterialIs::Fixed),
                false => Err(format!("unknown castle material {m:?}")),
            },
            ..contract("arco-castle")
        };
        models::read("arco-castle.glb", &bytes(CASTLE), &known).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The corners of a part that are masonry, each (east, up, north): not its skirts, which are
    /// under the ground.
    pub(crate) fn masonry(part: &str) -> Vec<[f64; 3]> {
        let file = file();
        let n = file.node(part).unwrap();
        let stone = |t: usize| file.materials[n.mesh.material[t]].name != "rock";
        (0..n.mesh.pos.len())
            .filter(|i| stone(i / 3))
            .map(|i| own(n.mesh.pos[i]))
            .collect()
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() <= 0.001
    }

    #[test]
    fn repository_landmarks_are_only_the_declared_glbs() {
        let folder = root().join("assets/models/landmarks");
        let mut files: Vec<_> = std::fs::read_dir(&folder)
            .unwrap_or_else(|e| panic!("{}: {e}", folder.display()))
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != ".DS_Store")
            .collect();
        files.sort_unstable();
        assert_eq!(files, LANDMARKS.map(|key| format!("{key}.glb")));
    }

    #[test]
    fn a_solid_is_named_by_its_part() {
        let of = |n: &str| part_of(n, &PARTS).map(|i| PARTS[i]);
        assert_eq!(of("solid_keep"), Ok("keep"));
        assert_eq!(of("solid_ring_wall_12"), Ok("ring_wall"));
        for name in [
            "solid_",
            "solid_moat",
            "solid_keep_",
            "solid_keep_0",
            "solid_keep_01",
            "solid_keep_a",
            "solid_keeper",
        ] {
            let e = of(name).unwrap_err();
            assert!(e.contains("no part"), "{name}: {e}");
        }
        // A part may have a number in its name, but not so that a shape could be either's.
        assert_eq!(part_of("solid_hut_2_1", &["hut", "hut_2"]), Ok(1));
        let e = part_of("solid_hut_2", &["hut", "hut_2"]).unwrap_err();
        assert!(e.contains("\"hut\"") && e.contains("\"hut_2\""), "{e}");
    }

    #[test]
    fn the_castle_has_five_ground_seated_parts_and_no_rock_sheet() {
        let castle = file();
        let drawn = (castle.nodes.iter())
            .filter(|n| !n.name.starts_with(SOLID) && !n.name.starts_with("lighter_"));
        assert_eq!(drawn.count(), 5);
        let mut materials: Vec<_> = castle.materials.iter().map(|m| m.name.as_str()).collect();
        materials.sort_unstable();
        assert_eq!(materials, MATERIALS);

        // Preview offsets from the keep, derived from the five DTM feet in the model README.
        // Comparing to 1 mm catches a changed export without mistaking float noise for a survey change.
        for (name, count, offset) in [
            ("keep", 500, [0.0, 0.0, 0.0]),
            ("summit_tower", 104, [56.9, 52.9, 100.1]),
            ("ring_wall", 332, [53.4, 52.5, 102.9]),
            ("long_wall", 196, [-0.2, 11.1, 40.15]),
            ("palace", 344, [41.1, 11.2, -6.8]),
        ] {
            let node = castle.node(name).unwrap();
            assert!(node.parent.is_none(), "{name} is not a child of the root");
            assert_eq!(node.mesh.pos.len(), 3 * count, "{name} corners");
            assert_eq!(node.at.rotation, bevy::math::Quat::IDENTITY, "{name}");
            for (got, want) in own(node.at.translation.to_array()).into_iter().zip(offset) {
                assert!(near(got, want), "{name}: {got} should be {want}");
            }
        }
        // Highest masonry, relative to each part's own ground, not its preview offset.
        for (name, height) in [("ring_wall", 287.7 - 283.8), ("palace", 252.0 - 242.5)] {
            let highest = masonry(name).iter().map(|p| p[1]).fold(f64::NAN, f64::max);
            assert!(near(highest, height), "{name}: {highest}, not {height}");
        }
        let palace = masonry("palace");
        // The room's level top still sits at 247.0 m, 4.5 m above its part's seat.
        for (e, n) in [(-4.6, -0.2), (0.3, -4.9), (5.0, -0.2), (-0.8, 5.3)] {
            let corner = |p: &[f64; 3]| near(p[0], e) && near(p[1], 4.5) && near(p[2], n);
            assert!(palace.iter().any(corner), "palace room corner {e}, {n}");
        }
    }

    /// The castle as the game takes it: five parts, and shapes that hold all of their masonry.
    #[test]
    fn arcos_castle_is_five_parts_with_their_shapes() {
        let castle = castle();
        assert_eq!(castle.key, "arco-castle");
        let mut parts: Vec<_> = (castle.parts.iter())
            .map(|p| (p.name.as_str(), p.solids.len()))
            .collect();
        parts.sort_unstable();
        let want = [
            ("keep", 6),
            ("long_wall", 12),
            ("palace", 13),
            ("ring_wall", 20),
            ("summit_tower", 10),
        ];
        assert_eq!(parts, want);
        let corners = |p: &LandmarkPart| p.near.corners.len();
        assert_eq!(castle.parts.iter().map(corners).sum::<usize>(), 3 * 1476);
        let file = file();
        for p in &castle.parts {
            assert_eq!(p.near.colours.len(), p.near.corners.len(), "{}", p.name);
            for q in masonry(&p.name) {
                let held = p.solids.iter().any(|s| {
                    s.outside([q[0], q[2]]) <= PROUD
                        && q[1] >= s.foot - 0.001
                        && q[1] <= s.top + 0.001
                });
                assert!(held, "{}: the masonry at {q:?} is in no shape", p.name);
            }
        }
        // The shapes have a material of their own, which nothing drawn has.
        for n in &file.nodes {
            let solid = |t: &usize| file.materials[*t].name == "solid";
            let all = n.name.starts_with(SOLID);
            assert!(
                n.mesh.material.iter().all(|t| solid(t) == all),
                "{}",
                n.name
            );
        }
    }

    /// What the far view draws of the castle: every part's lighter version, which stands where
    /// the part stands and is as large.
    #[test]
    fn arcos_castle_has_a_lighter_version_of_every_part() {
        let castle = castle();
        let mut count = 0;
        for p in &castle.parts {
            let light = p.lighter.as_ref().unwrap_or_else(|| panic!("{}", p.name));
            assert!(std::ptr::eq(p.drawn(true), light) && std::ptr::eq(p.drawn(false), &p.near));
            assert_eq!(light.colours.len(), light.corners.len(), "{}", p.name);
            count += light.corners.len() / 3;
            // (a line may move by 0.5 m, by the model's README, and a mitred corner by half as
            // much again; a skirt may reach deeper, under the ground)
            for k in 0..3 {
                let ends = |d: &Drawn| {
                    let v = || d.corners.iter().map(|c| c[k]);
                    let lo = v().fold(f32::INFINITY, f32::min);
                    [lo, v().fold(f32::NEG_INFINITY, f32::max)]
                };
                let ([lo, hi], [low, high]) = (ends(&p.near), ends(light));
                let deeper = k == 1 && low < lo;
                assert!(
                    (deeper || (lo - low).abs() <= 0.75) && (hi - high).abs() <= 0.75,
                    "{}, axis {k}: {lo} to {hi}, from far {low} to {high}",
                    p.name
                );
            }
        }
        println!("the lighter castle: {count} triangles");
        assert!(4 * count < 1476, "{count} triangles");
    }

    /// The draft of the castle's place (`models/landmarks/arco-castle/place/`) names this model
    /// and its parts.
    #[test]
    fn the_castles_draft_places_the_models_parts() {
        let text = bytes("models/landmarks/arco-castle/place/arco-castle.ron");
        let draft = m7_scene::placed::of(std::str::from_utf8(&text).unwrap()).unwrap();
        assert_eq!(draft.places.len(), 1);
        assert_eq!(draft.places[0].model, "arco-castle");
        let mut nodes: Vec<_> = (draft.places[0].parts.iter())
            .map(|p| p.node.clone())
            .collect();
        let mut parts: Vec<_> = castle().parts.into_iter().map(|p| p.name).collect();
        (nodes.sort_unstable(), parts.sort_unstable());
        assert_eq!(nodes, parts);
    }

    type Mesh = (Vec<[f32; 3]>, Vec<[f32; 3]>);

    /// A model put together here: a root `hut` and under it a node for each name, at its place
    /// and with its triangles, both in the file's axes (east, up, south).
    fn model(nodes: &[(&str, [f32; 3], Mesh)]) -> glb::Scene {
        let mut s = glb::Scene::default();
        s.nodes.push(glb::Node::new("hut", None));
        s.materials.push(glb::Material {
            name: "stone".into(),
            colour: [0.5, 0.25, 0.125, 1.0],
            roughness: 1.0,
            blend: false,
            double_sided: false,
            extras: None,
        });
        for (name, at, (pos, nor)) in nodes {
            let mut n = glb::Node::new(name, Some(0));
            n.translation = *at;
            if !pos.is_empty() {
                n.mesh = Some(s.meshes.len());
                s.meshes.push(glb::Mesh {
                    name: name.to_string(),
                    primitives: vec![glb::Primitive {
                        material: 0,
                        pos: pos.clone(),
                        nor: nor.clone(),
                        col: None,
                    }],
                });
            }
            s.nodes.push(n);
        }
        s
    }

    fn read(nodes: &[(&str, [f32; 3], Mesh)]) -> Result<Landmark, String> {
        landmark("hut", &glb::write(&model(nodes)))
    }

    const O: [f32; 3] = [0.0; 3];

    fn cube() -> Mesh {
        a_box([-1.0, 0.0, -1.0], [1.0, 2.0, 1.0])
    }

    /// What is said of a model with the walls "a" and one shape.
    fn said(name: &str, at: [f32; 3], shape: Mesh) -> String {
        let e = read(&[("a", O, cube()), (name, at, shape)]).err();
        let e = e.unwrap_or_else(|| panic!("{name} is taken"));
        assert!(e.contains(&format!("\"{name}\"")), "{name}: {e}");
        e
    }

    #[test]
    fn a_part_and_its_shape_are_east_up_and_north() {
        // 1 to 3 m east, 0 to 2 m up, 4 to 7 m north of the foot, wherever the file has the node.
        let walls = a_box([1.0, 0.0, -7.0], [3.0, 2.0, -4.0]);
        let at = [40.0, 5.0, -6.0];
        let hut = read(&[("a", at, walls.clone()), ("solid_a", at, walls)]).unwrap();
        assert_eq!((hut.key.as_str(), hut.parts.len()), ("hut", 1));
        let a = &hut.parts[0];
        assert_eq!((a.name.as_str(), a.near.corners.len()), ("a", 36));
        assert!(a.lighter.is_none() && std::ptr::eq(a.drawn(true), &a.near));
        for (k, (lo, hi)) in [(1.0, 3.0), (0.0, 2.0), (4.0, 7.0)].into_iter().enumerate() {
            let on = |v: f32| a.near.corners.iter().any(|p| p[k] == v);
            let within = a.near.corners.iter().all(|p| (lo..=hi).contains(&p[k]));
            assert!(on(lo) && on(hi) && within, "axis {k}");
        }
        // Counter-clockwise from above, from its south-west corner.
        let outline = vec![[1.0, 4.0], [3.0, 4.0], [3.0, 7.0], [1.0, 7.0]];
        let (foot, top) = (0.0, 2.0);
        assert_eq!(a.solids, [Solid { outline, foot, top }]);
        // The material's colour, as the mesh builder has colours.
        let want = models::srgb([0.5, 0.25, 0.125, 1.0]);
        let colours = &a.near.colours;
        assert!(colours.iter().all(|c| *c == want), "{:?}", colours[0]);
    }

    #[test]
    fn a_solid_of_no_part_is_refused() {
        assert!(said("solid_b", O, cube()).contains("no part"));
        assert!(said("solid_a_x", O, cube()).contains("no part"));
        // A part needs no shape, and may have many.
        assert_eq!(read(&[("a", O, cube())]).unwrap().parts[0].solids, []);
        let two = [
            ("a", O, cube()),
            ("solid_a_1", O, cube()),
            ("solid_a_2", O, cube()),
        ];
        assert_eq!(read(&two).unwrap().parts[0].solids.len(), 2);
    }

    #[test]
    fn a_solid_that_is_no_prism_is_refused() {
        let bent = |f: &dyn Fn([f32; 3]) -> [f32; 3]| {
            let (pos, nor) = cube();
            (pos.into_iter().map(f).collect::<Vec<_>>(), nor)
        };
        let leaning = bent(&|p| [p[0] + 0.5 * p[1], p[1], p[2]]);
        assert!(said("solid_a", O, leaning).contains("not over its foot"));
        let sloping = bent(&|p| [p[0], p[1] * (1.5 + 0.5 * p[0]), p[2]]);
        assert!(said("solid_a", O, sloping).contains("between its foot and its top"));
        let flat = bent(&|p| [p[0], 0.01 * p[1], p[2]]);
        assert!(said("solid_a", O, flat).contains("from 0"));
        let plate = bent(&|p| [p[0], p[1], 0.0]);
        assert!(said("solid_a", O, plate).contains("no ground"));
        // An L of two boxes.
        let (mut pos, mut nor) = cube();
        let more = a_box([1.0, 0.0, -1.0], [4.0, 2.0, 0.0]);
        (pos.extend(more.0), nor.extend(more.1));
        assert!(said("solid_a", O, (pos, nor)).contains("not convex"));
        assert!(said("solid_a", O, Mesh::default()).contains("no triangles"));
        // In the file it stands with its part, or it would stand elsewhere in the game.
        assert!(said("solid_a", [0.0, 0.0, 0.5], cube()).contains("apart from its part"));
    }

    type Nodes<'a> = [(&'a str, [f32; 3], Mesh)];

    /// A model whose nodes say what their lighter versions are, each by its number.
    fn with_lighter(
        nodes: &Nodes,
        says: &[(usize, serde_json::Value)],
    ) -> Result<Landmark, String> {
        let mut s = model(nodes);
        for (k, v) in says {
            s.nodes[*k + 1].extras = Some(serde_json::json!({ "m7_lighter": v }));
        }
        landmark("hut", &glb::write(&s))
    }

    /// A box half as high as `cube`.
    fn low() -> Mesh {
        a_box([-1.0, 0.0, -1.0], [1.0, 1.0, 1.0])
    }

    #[test]
    fn a_part_has_the_lighter_version_it_names() {
        let at = [3.0, 0.0, 1.0];
        let nodes = [
            ("far_off", at, low()),
            ("a", at, cube()),
            ("solid_a", at, cube()),
            ("b", O, cube()),
        ];
        let hut = with_lighter(&nodes, &[(1, "far_off".into())]).unwrap();
        // (the lighter node is no part, whatever its name and wherever it is in the file)
        let names: Vec<_> = hut.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
        let top = |d: &Drawn| d.corners.iter().map(|c| c[1]).fold(f32::NAN, f32::max);
        let [a, b] = [&hut.parts[0], &hut.parts[1]];
        assert_eq!((top(a.drawn(false)), top(a.drawn(true))), (2.0, 1.0));
        assert_eq!((top(b.drawn(false)), top(b.drawn(true))), (2.0, 2.0));
        assert_eq!(a.solids.len(), 1);
    }

    #[test]
    fn a_lighter_version_that_is_none_is_refused() {
        let two = [("a", O, cube()), ("b", O, low())];
        let shape = [("a", O, cube()), ("solid_a", O, cube())];
        let named = [("a", O, cube()), ("b", O, low()), ("solid_b", O, cube())];
        let four = [
            ("a", O, cube()),
            ("b", O, low()),
            ("c", O, cube()),
            ("d", O, low()),
        ];
        let apart = [("a", O, cube()), ("b", [0.0, 0.0, 0.5], low())];
        let empty = [("a", O, cube()), ("b", O, Mesh::default())];
        type Case<'a> = (
            &'a Nodes<'a>,
            &'a [(usize, serde_json::Value)],
            &'a str,
            &'a str,
        );
        let cases: [Case; 11] = [
            (&two, &[(0, 5.into())], "a", "no node's name"),
            (
                &two,
                &[(0, "z".into())],
                "a",
                "\"z\", no node of this model",
            ),
            (
                &two,
                &[(0, "hut".into())],
                "a",
                "\"hut\", no node of this model",
            ),
            (&two, &[(0, "a".into())], "a", "itself"),
            (
                &shape,
                &[(0, "solid_a".into())],
                "a",
                "\"solid_a\", a shape a car hits",
            ),
            (&shape, &[(1, "a".into())], "solid_a", "never drawn"),
            (
                &four,
                &[(0, "b".into()), (2, "b".into())],
                "c",
                "\"a\"'s already",
            ),
            (
                &four,
                &[(0, "b".into()), (1, "d".into())],
                "b",
                "has one itself",
            ),
            (&apart, &[(0, "b".into())], "b", "apart from \"a\""),
            (&empty, &[(0, "b".into())], "b", "no triangles"),
            (
                &named,
                &[(0, "b".into())],
                "solid_b",
                "of a lighter version",
            ),
        ];
        for (nodes, says, node, what) in cases {
            let e = with_lighter(nodes, says)
                .err()
                .unwrap_or_else(|| panic!("{what}"));
            assert!(e.contains(&format!("node \"{node}\"")), "{node}: {e}");
            assert!(e.contains(what), "{what}: {e}");
        }
        // Turned, as any node.
        let mut s = model(&two);
        s.nodes[1].extras = Some(serde_json::json!({ "m7_lighter": "b" }));
        s.nodes[2].rotation = [0.0, 0.6, 0.0, 0.8];
        let e = landmark("hut", &glb::write(&s)).err().unwrap();
        assert!(e.contains("node \"b\" is turned"), "{e}");
    }

    #[test]
    fn a_part_by_the_models_own_key_is_refused_and_told_why() {
        let e = read(&[("hut", O, cube()), ("solid_hut", O, cube())]);
        let e = e.err().unwrap();
        assert!(e.contains("node \"hut\" is there twice"), "{e}");
        assert!(e.contains("the root has the model's key"), "{e}");
        // (another name twice is that and no more)
        let e = read(&[("a", O, cube()), ("a", O, cube())]).err().unwrap();
        assert!(
            e.contains("\"a\" is there twice") && !e.contains("the root has"),
            "{e}"
        );
    }

    /// The made-up area's landmark (`tools/made-up-area`), whose file its script writes.
    #[test]
    fn the_made_up_tower_is_a_part_with_its_shape() {
        let file = bytes("tools/made-up-area/overrides/open/models/tower.glb");
        let tower = landmark("tower", &file).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(tower.parts.len(), 1);
        let walls = &tower.parts[0];
        assert_eq!(
            (walls.name.as_str(), walls.near.corners.len()),
            ("walls", 3 * 12)
        );
        let outline = vec![[-2.0, -2.0], [2.0, -2.0], [2.0, 2.0], [-2.0, 2.0]];
        let (foot, top) = (0.0, 9.0);
        assert_eq!(walls.solids, [Solid { outline, foot, top }]);
        // Every triangle looks out of the box: (east, up, north) is the left-handed way round.
        for t in walls.near.corners.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(bevy::math::Vec3::from);
            let out = (a + b + c) / 3.0 - bevy::math::Vec3::new(0.0, 4.5, 0.0);
            assert!((c - a).cross(b - a).dot(out) > 0.0, "{t:?}");
        }
    }

    #[test]
    fn a_part_without_triangles_or_turned_is_refused() {
        let e = read(&[("a", O, Mesh::default())]).err().unwrap();
        assert!(e.contains("\"a\"") && e.contains("no triangles"), "{e}");
        assert!(read(&[]).err().unwrap().contains("no part"));
        // Two faults, both said.
        let e = read(&[("a", O, Mesh::default()), ("solid_b", O, cube())]);
        let e = e.err().unwrap();
        assert!(e.contains("\"a\"") && e.contains("\"solid_b\""), "{e}");
        // A turn on the node is the preview's, and would be lost.
        for k in [1, 2] {
            let mut s = model(&[("a", O, cube()), ("solid_a", O, cube())]);
            s.nodes[k].rotation = [0.0, 0.6, 0.0, 0.8];
            let e = landmark("hut", &glb::write(&s)).err().unwrap();
            assert!(e.contains(&s.nodes[k].name) && e.contains("turned"), "{e}");
        }
        // Another's file, or none at all.
        let s = glb::write(&model(&[("a", O, cube())]));
        assert!(landmark("mill", &s).err().unwrap().contains("\"mill\""));
        assert!(landmark("hut", b"no model").is_err());
    }
}

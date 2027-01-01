//! A GLB file read into plain nodes, triangles and materials in the game's axes, and held to the
//! names its reader gives (`model_names::Contract`): everything wrong with it is said at once. What
//! is made of a model (a car, a tree, a landmark) is its reader's; nothing here draws. (Its tests are
//! those of the files made from it, in `models`.)

use crate::glb::axes;
use crate::model_names::{roof_part, Contract, MaterialIs};
use bevy::prelude::{Color, Quat, Transform, Vec3};
use gltf::accessor::{DataType, Dimensions};
use gltf::Semantic;
use std::collections::HashMap;
use std::fmt;

/// Everything wrong with a file.
#[derive(Debug, PartialEq)]
pub struct ModelError {
    pub file: String,
    pub problems: Vec<String>,
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.file, self.problems.join("; "))
    }
}

/// A model as its file has it.
pub struct ModelFile {
    /// The file's name, for messages.
    pub file: String,
    /// Below the root.
    pub nodes: Vec<Node>,
    pub materials: Vec<Material>,
    /// The root's custom properties (glTF's `extras`), if it has any that can be read.
    pub extras: Option<serde_json::Value>,
}

/// A node below the root.
pub struct Node {
    pub name: String,
    /// In the model frame, the game's axes (its parents' places included).
    pub at: Transform,
    /// The node it hangs on (None: the root).
    pub parent: Option<String>,
    pub mesh: Triangles,
    /// As `ModelFile::extras`.
    pub extras: Option<serde_json::Value>,
}

/// A node's triangles, three corners each, in its own frame and the game's axes.
#[derive(Clone, Default)]
pub struct Triangles {
    pub pos: Vec<[f32; 3]>,
    pub nor: Vec<[f32; 3]>,
    /// Linear: the material's colour times the corner's own.
    pub col: Vec<[f32; 4]>,
    /// The corner's own colour alone (`COLOR_0`; white where the file has none).
    pub own: Vec<[f32; 4]>,
    /// For each triangle, its material (`ModelFile::materials`).
    pub material: Vec<usize>,
    /// The node's shape keys in the file's order: the same corners elsewhere.
    pub shapes: Vec<Shape>,
}

/// Where a mesh's corners are and which way they face at a share of its way: 0 is the mesh as it is
/// written, and a shape key's name is its share.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Shape {
    pub at: f32,
    pub pos: Vec<[f32; 3]>,
    pub nor: Vec<[f32; 3]>,
}

#[derive(Clone)]
pub struct Material {
    pub name: String,
    pub is: MaterialIs,
    /// Linear.
    pub colour: [f32; 4],
    pub roughness: f32,
    /// Seen from behind too.
    pub double_sided: bool,
    /// As `ModelFile::extras`.
    pub extras: Option<serde_json::Value>,
}

impl ModelFile {
    pub fn node(&self, name: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.name == name)
    }
}

/// How far from 1 a scale may be: 0.4 mm over the longest car.
const UNIT: f32 = 1e-4;

/// The most corners a file may ask to be read, in all its meshes: a hundred times the largest
/// kind's. (Many meshes may name the same data: the file's size does not bound them.)
const CORNERS: usize = 1_000_000;

/// The file `bytes` (named `file` in messages), which must keep to `contract`.
pub fn read(file: &str, bytes: &[u8], contract: &Contract) -> Result<ModelFile, ModelError> {
    let fail = |problems| ModelError {
        file: file.into(),
        problems,
    };
    let (doc, bin) =
        parsed(bytes).map_err(|e| fail(vec![format!("not a GLB file that can be read: {e}")]))?;
    let bin = bin.as_slice();
    let mut bad: Vec<String> = Vec::new();
    let faults = data_faults(&doc, bin);
    if !faults.is_empty() {
        return Err(fail(faults));
    }
    let (images, textures) = (doc.images().count(), doc.textures().count());
    if images + textures > 0 {
        bad.push(format!(
            "{images} images and {textures} textures: a model has colours only"
        ));
    }

    let materials: Vec<Material> = doc
        .materials()
        .map(|m| {
            let name = m.name().unwrap_or_default().to_string();
            let is = (contract.materials)(&name).unwrap_or_else(|e| {
                bad.push(e);
                MaterialIs::Fixed
            });
            Material {
                name,
                is,
                colour: m.pbr_metallic_roughness().base_color_factor(),
                roughness: m.pbr_metallic_roughness().roughness_factor(),
                double_sided: m.double_sided(),
                extras: (m.extras().as_ref())
                    .and_then(|text| serde_json::from_str(text.get()).ok()),
            }
        })
        .collect();

    // Each node's parent, own place and scale.
    let count = doc.nodes().count();
    let mut parent = vec![None; count];
    let mut shared = Vec::new();
    for n in doc.nodes() {
        for c in n.children() {
            if parent[c.index()].replace(n.index()).is_some() {
                shared.push(c.index());
            }
        }
    }
    let scene = doc.default_scene().or_else(|| doc.scenes().next());
    let top: Vec<usize> = scene
        .iter()
        .flat_map(|s| s.nodes())
        .map(|n| n.index())
        .collect();
    let names: Vec<String> = doc
        .nodes()
        .map(|n| n.name().unwrap_or_default().to_string())
        .collect();
    for i in shared {
        bad.push(format!("node \"{}\" has more than one parent", names[i]));
    }
    let own: Vec<(Transform, Vec3)> = doc
        .nodes()
        .map(|n| {
            place(&n).unwrap_or_else(|e| {
                bad.push(format!("node \"{}\" {e}", names[n.index()]));
                (Transform::IDENTITY, Vec3::ONE)
            })
        })
        .collect();
    let scaled = |i: usize| (own[i].1 - Vec3::ONE).abs().max_element() > UNIT;
    let extras = |n: &gltf::Node| {
        let text = n.extras().as_ref()?;
        serde_json::from_str(text.get()).ok()
    };
    // The root by its contract's name; or, where another will do, the one node at the top.
    let tops: Vec<usize> = (0..count).filter(|i| parent[*i].is_none()).collect();
    let root_name = match tops[..] {
        [one] if contract.any_root && !contract.knows(&names[one]) => names[one].as_str(),
        _ => contract.root,
    };
    let mut root_extras = None;
    let mut nodes = Vec::new();
    let mut corners = 0;
    for n in doc.nodes() {
        let (i, name) = (n.index(), &names[n.index()]);
        if scaled(i) {
            let s = own[i].1;
            bad.push(format!(
                "node \"{name}\" is scaled {:.3} x {:.3} x {:.3} (apply the scale to its mesh)",
                s.x, s.y, s.z
            ));
        }
        if names[..i].contains(name) {
            bad.push(format!("node \"{name}\" is there twice"));
        }
        // Its place in the model frame, up to the root.
        let mut at = own[i].0;
        let mut up = parent[i];
        let mut highest = i;
        let mut steps = 0;
        while let Some(p) = up {
            steps += 1;
            if steps > count {
                bad.push(format!("node \"{name}\" is its own parent"));
                break;
            }
            if n.mesh().is_some() && scaled(p) {
                bad.push(format!(
                    "node \"{name}\" is under the scaled node \"{}\"",
                    names[p]
                ));
            }
            at = own[p].0 * at;
            highest = p;
            up = parent[p];
        }
        let root = parent[i].is_none() && name == root_name;
        if up.is_none() && !top.contains(&highest) {
            bad.push(format!("node \"{name}\" is outside the file's scene"));
        }
        if root {
            root_extras = extras(&n);
            if n.mesh().is_some() {
                bad.push(format!("the root \"{name}\" has a mesh of its own"));
            }
            continue;
        }
        if !contract.knows(name) {
            bad.push(format!("unknown node \"{name}\""));
            continue;
        }
        if parent[i].is_none() {
            bad.push(format!(
                "node \"{name}\" stands beside the root (its parent must be \"{}\")",
                root_name
            ));
        }
        nodes.push(Node {
            name: name.clone(),
            at,
            parent: (parent[i].map(|p| names[p].clone())).filter(|p| p != root_name),
            mesh: triangles(&n, bin, &materials, &mut corners, &mut bad),
            extras: extras(&n),
        });
    }
    for want in std::iter::once(&root_name).chain(&contract.parts) {
        if !names.iter().any(|n| n == want) {
            bad.push(format!("no node \"{want}\""));
        }
    }
    if bad.is_empty() {
        Ok(ModelFile {
            file: file.into(),
            nodes,
            materials,
            extras: root_extras,
        })
    } else {
        Err(fail(bad))
    }
}

/// The file's JSON, checked (required members, and that every index points at something), and
/// its data.
pub(crate) fn parsed(bytes: &[u8]) -> Result<(gltf::Document, Vec<u8>), String> {
    let glb = gltf::Glb::from_slice(bytes).map_err(|e| e.to_string())?;
    let root = gltf::json::Root::from_slice(&glb.json).map_err(|e| e.to_string())?;
    // (The parser's own check looks the positions up before it has checked their index, and
    // panics when it is wrong: `primitive_validate_hook` in `gltf-json` 1.4.1.)
    let known = |i: usize| i < root.accessors.len();
    let mut used = root
        .meshes
        .iter()
        .flat_map(|m| &m.primitives)
        .flat_map(|p| p.attributes.values());
    if !used.all(|i| known(i.value())) {
        return Err("a mesh names data that is not in the file".into());
    }
    let doc = gltf::Document::from_json(root).map_err(|e| e.to_string())?;
    Ok((doc, glb.bin.unwrap_or_default().into_owned()))
}

/// A node's own place in the game's axes, and its scale in the file's; the error is what is
/// wrong with it.
fn place(n: &gltf::Node) -> Result<(Transform, Vec3), String> {
    let transform = n.transform();
    if let gltf::scene::Transform::Matrix { matrix } = &transform {
        let [x, y, z] = [0, 1, 2].map(|k| Vec3::new(matrix[k][0], matrix[k][1], matrix[k][2]));
        let (a, b, c) = (
            x.normalize_or_zero(),
            y.normalize_or_zero(),
            z.normalize_or_zero(),
        );
        // (Written so that a figure that is no number fails too.)
        let square = a.dot(b).abs().max(b.dot(c).abs()).max(c.dot(a).abs()) <= UNIT;
        let one = [a, b, c].iter().all(|v| v.length() > 0.5);
        let end = [0, 1, 2, 3].map(|k| matrix[k][3]) == [0.0, 0.0, 0.0, 1.0];
        if !(square && one && end) {
            return Err("has a matrix that is not a turn, a scale and a move (sheared)".into());
        }
    }
    let (t, r, s) = transform.decomposed();
    let (t, r, s) = (Vec3::from(t), Quat::from_array(r), Vec3::from(s));
    if !(t.is_finite() && r.is_finite() && s.is_finite()) {
        return Err("has a place that is not a number".into());
    }
    if (r.length() - 1.0).abs() > 1e-3 {
        return Err(format!(
            "has a turn that is no turn (a quaternion {:.3} long)",
            r.length()
        ));
    }
    let at = Transform::from_translation(axes::vector_back(t.into()).into())
        .with_rotation(axes::rotation_back(r.normalize()));
    Ok((at, s))
}

/// What is wrong with where the file's data is: the parser checks only the JSON.
fn data_faults(doc: &gltf::Document, bin: &[u8]) -> Vec<String> {
    let mut bad = Vec::new();
    for b in doc.buffers() {
        if let gltf::buffer::Source::Uri(uri) = b.source() {
            bad.push(if uri.starts_with("data:") {
                "its data is text in the JSON (a data: address): export it as one GLB".into()
            } else {
                format!("its data is in another file, \"{uri}\": export it as one GLB")
            });
        }
    }
    let short = |v: gltf::buffer::View| {
        v.offset()
            .checked_add(v.length())
            .is_none_or(|end| end > bin.len())
    };
    if bad.is_empty() && doc.views().any(short) {
        bad.push("its data is cut short".into());
    }
    bad
}

/// Whether an accessor can be read as one of `kinds` (the parser reads it unchecked).
fn readable(
    a: &gltf::Accessor,
    kinds: &[(DataType, Dimensions)],
    wanted: &str,
) -> Result<(), String> {
    if a.sparse().is_some() {
        return Err("are sparse, which is not read".into());
    }
    let is = (a.data_type(), a.dimensions());
    if !kinds.contains(&is) {
        return Err(format!("are {:?} {:?}, not {wanted}", is.1, is.0));
    }
    if a.count() == 0 {
        return Err("are none".into());
    }
    let Some(v) = a.view() else {
        return Err("have no data".into());
    };
    let step = v.stride().unwrap_or(a.size());
    if step < a.size() {
        return Err(format!("overlap ({step} bytes apart, {} long)", a.size()));
    }
    let end = (a.count() - 1)
        .checked_mul(step)
        .and_then(|x| x.checked_add(a.size()))
        .and_then(|x| x.checked_add(a.offset()));
    if end.is_none_or(|end| end > v.length()) {
        return Err(format!("are cut short ({} said to be there)", a.count()));
    }
    Ok(())
}

/// A primitive's triangles, corner by corner; the error is what is wrong with it. `corners`
/// counts what the file has had read.
fn primitive(
    p: &gltf::Primitive,
    bin: &[u8],
    materials: &[Material],
    corners: &mut usize,
) -> Result<Triangles, String> {
    use DataType::{F32, U16, U32, U8};
    use Dimensions::{Scalar, Vec3 as V3, Vec4 as V4};
    if p.mode() != gltf::mesh::Mode::Triangles {
        return Err("a mesh that is not triangles".into());
    }
    let material = p.material().index().ok_or("faces without a material")?;
    let (Some(pos), Some(nor)) = (p.get(&Semantic::Positions), p.get(&Semantic::Normals)) else {
        return Err("a mesh without positions or normals".into());
    };
    let (col, idx) = (p.get(&Semantic::Colors(0)), p.indices());
    let said = |what: &str, r: Result<(), String>| r.map_err(|e| format!("its {what} {e}"));
    let floats = [(F32, V3)];
    said("positions", readable(&pos, &floats, "Vec3 F32"))?;
    said("normals", readable(&nor, &floats, "Vec3 F32"))?;
    if let Some(c) = &col {
        let kinds = [
            (U8, V3),
            (U16, V3),
            (F32, V3),
            (U8, V4),
            (U16, V4),
            (F32, V4),
        ];
        said(
            "corner colours",
            readable(c, &kinds, "Vec3 or Vec4 of U8, U16 or F32"),
        )?;
    }
    if let Some(i) = &idx {
        let kinds = [(U8, Scalar), (U16, Scalar), (U32, Scalar)];
        said("indices", readable(i, &kinds, "Scalar U8, U16 or U32"))?;
    }
    let count = pos.count();
    if nor.count() != count || col.as_ref().is_some_and(|c| c.count() != count) {
        return Err("a mesh whose positions, normals and colours are not as many".into());
    }
    let order = idx.as_ref().map_or(count, |i| i.count());
    *corners = corners.saturating_add(count.max(order));
    if *corners > CORNERS {
        return Err(format!("the file has more than {CORNERS} corners"));
    }

    let r = p.reader(|_| Some(bin));
    let unread = |what: &str| format!("its {what} cannot be read");
    let pos: Vec<_> = r
        .read_positions()
        .ok_or_else(|| unread("positions"))?
        .collect();
    let nor: Vec<_> = r.read_normals().ok_or_else(|| unread("normals"))?.collect();
    // (White and in a row only where the file has none, not where they cannot be read.)
    let own: Vec<[f32; 4]> = match col {
        Some(_) => r
            .read_colors(0)
            .ok_or_else(|| unread("corner colours"))?
            .into_rgba_f32()
            .collect(),
        None => vec![[1.0; 4]; count],
    };
    let order: Vec<usize> = match idx {
        Some(_) => r
            .read_indices()
            .ok_or_else(|| unread("indices"))?
            .into_u32()
            .map(|i| i as usize)
            .collect(),
        None => (0..count).collect(),
    };
    for (what, finite) in [
        ("positions", pos.iter().flatten().all(|x| x.is_finite())),
        ("normals", nor.iter().flatten().all(|x| x.is_finite())),
        (
            "corner colours",
            own.iter().flatten().all(|x| x.is_finite()),
        ),
    ] {
        if !finite {
            return Err(format!("some of its {what} are not numbers"));
        }
    }
    if !order.len().is_multiple_of(3) {
        return Err("a mesh whose last triangle is cut short".into());
    }
    if order.iter().any(|&i| i >= count) {
        return Err("a triangle on a corner that is not there".into());
    }
    // (A shape key says how far each corner goes from the mesh's own place.)
    let mut shapes = Vec::new();
    for key in p.morph_targets() {
        let (Some(to), Some(turn)) = (key.positions(), key.normals()) else {
            return Err("a shape key without positions or normals".into());
        };
        if to.count() != count || turn.count() != count {
            return Err("a shape key with another number of corners than its mesh".into());
        }
        said("shape keys' positions", readable(&to, &floats, "Vec3 F32"))?;
        said("shape keys' normals", readable(&turn, &floats, "Vec3 F32"))?;
    }
    // (Read once every one of them is known to be there.)
    for (to, turn, _) in r.read_morph_targets() {
        // (All of the mesh's corners are read, however few of them its faces use.)
        *corners = corners.saturating_add(order.len().max(count));
        if *corners > CORNERS {
            return Err(format!("the file has more than {CORNERS} corners"));
        }
        let (Some(to), Some(turn)) = (to, turn) else {
            return Err(unread("shape keys"));
        };
        let moved = |from: &[[f32; 3]], by: Vec<[f32; 3]>| -> Vec<Vec3> {
            from.iter().zip(by).map(|(a, b)| Vec3::from(*a) + Vec3::from(b)).collect()
        };
        let (to, turn) = (moved(&pos, to.collect()), moved(&nor, turn.collect()));
        if !to.iter().chain(&turn).all(|v| v.is_finite()) {
            return Err("a shape key that is not numbers".into());
        }
        let put = |v: Vec3| axes::vector_back(v.into());
        shapes.push(Shape {
            at: 0.0,
            pos: order.iter().map(|&i| put(to[i])).collect(),
            nor: order.iter().map(|&i| put(turn[i].normalize_or_zero())).collect(),
        });
    }
    let base = materials[material].colour;
    Ok(Triangles {
        shapes,
        pos: order.iter().map(|&i| axes::vector_back(pos[i])).collect(),
        nor: order.iter().map(|&i| axes::vector_back(nor[i])).collect(),
        col: order.iter().map(|&i| times(own[i], base)).collect(),
        own: order.iter().map(|&i| own[i]).collect(),
        material: vec![material; order.len() / 3],
    })
}

/// The shares of a mesh's shape keys, which are their names (the exporter writes them as the mesh's
/// `targetNames`).
fn shares(m: &gltf::Mesh) -> Result<Vec<f32>, &'static str> {
    #[derive(Default, serde::Deserialize)]
    struct Names {
        #[serde(default, rename = "targetNames")]
        names: Vec<String>,
    }
    let said = m.extras().as_ref().and_then(|e| serde_json::from_str::<Names>(e.get()).ok());
    let at: Vec<f32> = (said.unwrap_or_default().names.iter())
        .map(|n| n.parse().unwrap_or(f32::NAN))
        .collect();
    let goes_on = at.iter().scan(0.0, |was, &at| Some(at > std::mem::replace(was, at))).all(|on| on);
    match goes_on && at.last().is_none_or(|&at| at == 1.0) {
        true => Ok(at),
        false => Err("a shape key's name is its share of the way, each above the one before and the last 1"),
    }
}

/// A node's triangles; what is wrong with them goes to `bad`.
fn triangles(
    n: &gltf::Node,
    bin: &[u8],
    materials: &[Material],
    corners: &mut usize,
    bad: &mut Vec<String>,
) -> Triangles {
    let mut out = Triangles::default();
    let name = n.name().unwrap_or_default();
    let moves = n.mesh().is_some_and(|m| m.primitives().any(|p| p.morph_targets().len() > 0));
    if moves && !roof_part(name) {
        bad.push(format!("node \"{name}\" has shape keys: only a part of the roof moves by them"));
        return out;
    }
    let shares = n.mesh().map_or(Ok(Vec::new()), |m| shares(&m));
    for p in n.mesh().iter().flat_map(|m| m.primitives()) {
        match primitive(&p, bin, materials, corners) {
            Ok(t) if !out.pos.is_empty() && t.shapes.len() != out.shapes.len() => bad.push(format!(
                "node \"{}\": some of its faces have other shape keys than the rest",
                n.name().unwrap_or_default()
            )),
            Ok(t) => {
                if out.shapes.is_empty() {
                    match &shares {
                        Ok(at) if at.len() == t.shapes.len() => {
                            out.shapes = at.iter().map(|&at| Shape { at, ..Default::default() }).collect();
                        }
                        _ => {
                            let why = shares.as_ref().err().map_or("each shape key has a name", |e| e);
                            bad.push(format!("node \"{}\": {why}", n.name().unwrap_or_default()));
                            continue;
                        }
                    }
                }
                for (all, more) in out.shapes.iter_mut().zip(t.shapes) {
                    all.pos.extend(more.pos);
                    all.nor.extend(more.nor);
                }
                out.pos.extend(t.pos);
                out.nor.extend(t.nor);
                out.col.extend(t.col);
                out.own.extend(t.own);
                out.material.extend(t.material);
            }
            Err(e) => bad.push(format!("node \"{}\": {e}", n.name().unwrap_or_default())),
        }
    }
    out
}

impl Triangles {
    /// Those of the triangles that `keep` says.
    pub fn only(&self, keep: impl Fn(usize) -> bool) -> Triangles {
        let kept: Vec<usize> = (0..self.material.len()).filter(|&t| keep(t)).collect();
        let corners = || kept.iter().flat_map(|t| 3 * t..3 * t + 3);
        Triangles {
            pos: corners().map(|i| self.pos[i]).collect(),
            nor: corners().map(|i| self.nor[i]).collect(),
            col: corners().map(|i| self.col[i]).collect(),
            own: corners().map(|i| self.own[i]).collect(),
            shapes: (self.shapes.iter())
                .map(|s| Shape {
                    at: s.at,
                    pos: corners().map(|i| s.pos[i]).collect(),
                    nor: corners().map(|i| s.nor[i]).collect(),
                })
                .collect(),
            material: kept.iter().map(|&t| self.material[t]).collect(),
        }
    }
}

/// What of a mesh hangs together: triangles that share a corner's place, to a tenth of a
/// millimetre (a file has a corner once for each normal).
pub(crate) struct Pieces {
    /// For each corner, its place's number, and its piece's (some place in it).
    place: Vec<usize>,
    pub piece: Vec<usize>,
}

impl Pieces {
    pub fn of(pos: &[[f32; 3]]) -> Pieces {
        let mut places = HashMap::new();
        // (For each place, another of the same piece, up to one that stands for the piece.)
        let mut up: Vec<usize> = Vec::new();
        let place: Vec<usize> = (pos.iter())
            .map(|p| {
                let key = p.map(|x| (x * 1e4).round() as i32);
                *places.entry(key).or_insert_with(|| {
                    up.push(up.len());
                    up.len() - 1
                })
            })
            .collect();
        fn top(up: &mut [usize], mut i: usize) -> usize {
            while up[i] != i {
                up[i] = up[up[i]];
                i = up[i];
            }
            i
        }
        for t in place.chunks(3) {
            for w in t.windows(2) {
                let (a, b) = (top(&mut up, w[0]), top(&mut up, w[1]));
                up[a] = b;
            }
        }
        let piece = place.iter().map(|&i| top(&mut up, i)).collect();
        Pieces { place, piece }
    }

    /// For each triangle, its piece's number.
    pub fn numbers(&self) -> Vec<usize> {
        self.piece.chunks(3).map(|t| t[0]).collect()
    }

    /// For each triangle, whether its piece is a closed solid: no edge of it has a triangle on
    /// one side only.
    pub fn closed(&self) -> Vec<bool> {
        let edges = |t: &[usize]| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]];
        let mut sides: HashMap<[usize; 2], usize> = HashMap::new();
        for mut e in self.place.chunks(3).flat_map(edges) {
            e.sort_unstable();
            *sides.entry(e).or_default() += 1;
        }
        let mut closed = vec![true; self.place.len()];
        for (t, p) in self.place.chunks(3).zip(self.piece.chunks(3)) {
            for mut e in edges(t) {
                e.sort_unstable();
                closed[p[0]] &= sides[&e] > 1;
            }
        }
        self.piece.chunks(3).map(|p| closed[p[0]]).collect()
    }
}

pub(crate) fn times(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|k| a[k] * b[k])
}

pub(crate) fn linear(c: [f32; 4]) -> [f32; 4] {
    let l = Color::srgba(c[0], c[1], c[2], c[3]).to_linear();
    [l.red, l.green, l.blue, l.alpha]
}

pub(crate) fn srgb(c: [f32; 4]) -> [f32; 4] {
    let s = Color::linear_rgba(c[0], c[1], c[2], c[3]).to_srgba();
    [s.red, s.green, s.blue, s.alpha]
}

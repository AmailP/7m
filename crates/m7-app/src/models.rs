//! Car models read from GLB files (made in Blender, `models/README.md`): the
//! file's nodes in the game's axes, checked against the names of `model_contract`, and a
//! parked kind made of it (`Parked`) that takes any paint. A parked kind comes from a file of
//! its own or from the full file of the car it is (`VehicleKind::car`).
//!
//! A run of the game draws every car and every parked kind from its file: the files compiled
//! into the game (`model_files`), read once at the start (`install`), and over them those of
//! a folder given with `--models DIR` or `M7_MODELS`, the modeller's way to try a file before
//! a build. The driven cars' files are read here too and drawn by `model_car`, and with them
//! the figures' (`figure`), which are seated in the cars (`DrivenCar::seat`).
//! `vehicles::build` and `build_body` ask here first, so whoever uses them draws the file.
//! A file that is tried and has something wrong stops the run and says everything that is wrong with
//! it; a car whose own file has is left out. (The tests that read no files draw the bodies built in
//! code, `vehicles::in_code`.)
//!
//! Read on the CPU, at once: the parked cars on `low` are merged into the buildings' mesh,
//! and the checks need the triangles.

use crate::cars::CarKind;
use crate::figure;
use crate::figure_contract;
use crate::glb::axes;
use crate::meshes::MeshBuilder;
use crate::model_car::DrivenCar;
use crate::model_contract::{self as contract, Contract, MaterialIs, ParkedPart};
use crate::model_files;
use crate::vehicle_kinds::{self, VehicleKind, PALETTE};
use crate::vehicles::{self, VehicleMesh};
use bevy::prelude::*;
use gltf::accessor::{DataType, Dimensions};
use gltf::Semantic;
use std::collections::{HashMap, HashSet};
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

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
fn parsed(bytes: &[u8]) -> Result<(gltf::Document, Vec<u8>), String> {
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
        let [x, y, z] = [0, 1, 2].map(|k| Vec4::from(matrix[k]).truncate());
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

/// The most corners a file may ask to be read, in all its meshes: a hundred times the largest
/// kind's. (Many meshes may name the same data: the file's size does not bound them.)
const CORNERS: usize = 1_000_000;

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
    if moves && !crate::model_contract::roof_part(name) {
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
                            out.shapes = at.iter().map(|&at| Shape { at, ..default() }).collect();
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
    piece: Vec<usize>,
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

    /// For each triangle, whether its piece lies wholly between `lo` and `hi`. `pos`: the
    /// corners it was made of. (For the export, which finds a model's attachments by it.)
    #[cfg(test)]
    pub fn inside(&self, pos: &[[f32; 3]], lo: Vec3, hi: Vec3) -> Vec<bool> {
        let mut inside = vec![true; self.piece.len()];
        for (&i, p) in self.piece.iter().zip(pos) {
            let p = Vec3::from(*p);
            inside[i] &= p.cmpge(lo).all() && p.cmple(hi).all();
        }
        self.piece.chunks(3).map(|t| inside[t[0]]).collect()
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

fn times(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|k| a[k] * b[k])
}

pub(crate) fn linear(c: [f32; 4]) -> [f32; 4] {
    Color::srgba(c[0], c[1], c[2], c[3])
        .to_linear()
        .to_f32_array()
}

pub(crate) fn srgb(c: [f32; 4]) -> [f32; 4] {
    Color::linear_rgba(c[0], c[1], c[2], c[3])
        .to_srgba()
        .to_f32_array()
}

// ---- Painting ----------------------------------------------------------------------------

/// Triangles ready to be painted.
#[derive(Default)]
pub struct Painted {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    /// sRGB, as `MeshBuilder` has them; the painted corners' are set by `append_to`.
    col: Vec<[f32; 4]>,
    /// The painted corners: which, the share of the paint (sRGB) and the corner's own
    /// colour (linear).
    paint: Vec<(usize, f32, [f32; 4])>,
    /// Its node's shape keys. (`join` leaves them out: what is joined does not move.)
    shapes: Vec<Shape>,
}

impl Painted {
    /// A node's triangles, put where `at` says.
    pub fn new(mesh: &Triangles, materials: &[Material], at: Transform) -> Painted {
        let share = |t: usize| match materials[t].is {
            MaterialIs::Paint(share) => Some(share),
            MaterialIs::Glass | MaterialIs::Fixed => None,
        };
        let turned = at.rotation != Quat::IDENTITY;
        let turn = |v: &[f32; 3]| match turned {
            true => at.rotation * Vec3::from(*v),
            false => Vec3::from(*v),
        };
        let put = |pos: &[[f32; 3]]| -> Vec<[f32; 3]> {
            pos.iter().map(|p| (turn(p) + at.translation).to_array()).collect()
        };
        let face = |nor: &[[f32; 3]]| nor.iter().map(|v| turn(v).to_array()).collect();
        Painted {
            pos: put(&mesh.pos),
            nor: face(&mesh.nor),
            shapes: (mesh.shapes.iter())
                .map(|s| Shape { at: s.at, pos: put(&s.pos), nor: face(&s.nor) })
                .collect(),
            col: mesh.col.iter().map(|c| srgb(*c)).collect(),
            paint: (0..mesh.pos.len())
                .filter_map(|i| Some((i, share(mesh.material[i / 3])?, mesh.own[i])))
                .collect(),
        }
    }

    /// Its shapes, its own first; none: it has no shape keys.
    pub(crate) fn shapes(&self) -> Vec<Shape> {
        let own = Shape { at: 0.0, pos: self.pos.clone(), nor: self.nor.clone() };
        match self.shapes.is_empty() {
            true => Vec::new(),
            false => std::iter::once(own).chain(self.shapes.iter().cloned()).collect(),
        }
    }

    /// More triangles after these.
    pub(crate) fn join(&mut self, more: Painted) {
        self.shapes.clear();
        let first = self.pos.len();
        self.pos.extend(more.pos);
        self.nor.extend(more.nor);
        self.col.extend(more.col);
        let painted = more.paint.into_iter();
        self.paint
            .extend(painted.map(|(i, k, own)| (first + i, k, own)));
    }

    pub fn append_to(&self, b: &mut MeshBuilder, paint: [f32; 4]) {
        let first = b.col.len();
        b.pos.extend_from_slice(&self.pos);
        b.nor.extend_from_slice(&self.nor);
        b.col.extend_from_slice(&self.col);
        for &(i, k, own) in &self.paint {
            let c = [paint[0] * k, paint[1] * k, paint[2] * k, paint[3]];
            b.col[first + i] = if own == [1.0; 4] {
                c
            } else {
                srgb(times(linear(c), own))
            };
        }
    }
}

// ---- Parked kinds --------------------------------------------------------------------------

/// A parked kind from its file, checked, for any paint.
pub struct Parked {
    body: Painted,
    wheels: [Painted; 4],
    glass: Painted,
    /// What stands on the body (`contract::ATTACHMENTS`): drawn with it. What gives way (a
    /// mirror, an aerial) is no part of the vehicle's size; what lies on its surface (a plate, a
    /// trim's strip) is measured with the body.
    attached: Painted,
}

/// How far a wheel's node may stand from the kind's wheel centre [m]. An assumption, from no
/// measurement: five hundred times what a file loses on its way through Blender (1e-5 m), and
/// small beside the gap round a tyre in its arch, so a wheel moved on purpose is caught (the
/// physics and the colliders keep to the kind's centres).
pub(crate) const WHEEL_OFF: f32 = 0.005;

/// Where a file's wheels are not at the kind's wheel centres.
fn kinds_wheels_off(kind: VehicleKind, f: &ModelFile) -> Vec<String> {
    let mut bad = Vec::new();
    for (name, want) in contract::WHEELS
        .iter()
        .zip(vehicle_kinds::spec(kind).wheel_centres())
    {
        let Some(n) = f.node(name) else { continue };
        let off = (n.at.translation - want).abs();
        for (k, axis) in ["x", "y", "z"].iter().enumerate() {
            if off[k] > WHEEL_OFF {
                bad.push(format!(
                    "{name} at {axis} {:.3}, the kind's is {:.3}",
                    n.at.translation[k], want[k]
                ));
            }
        }
    }
    bad
}

/// Where a car's file stands by its own frame when it is parked: `wheels`, its car's in that
/// frame, against the kind's. (The kind's colliders keep to its figures, and the ground is the
/// frame's.)
fn frame_off(kind: VehicleKind, wheels: [Vec3; 4]) -> Option<String> {
    let its = crate::model_car::middle(wheels);
    let want = crate::model_car::middle(vehicle_kinds::spec(kind).wheel_centres());
    let off = (its - want).abs();
    // (Written so that a figure that is no number is off too.)
    let near = off.x <= WHEEL_OFF && off.y <= WHEEL_OFF;
    (!near).then(|| {
        format!(
            "the middle of the wheels at x {:.3}, y {:.3} in the file's frame, the parked {}'s is \
             at x {:.3}, y {:.3}",
            its.x,
            its.y,
            kind.name(),
            want.x,
            want.y
        )
    })
}

/// Whether the file has nodes for its door mirrors: then none is in its body.
fn has_mirrors(f: &ModelFile) -> bool {
    f.nodes.iter().any(|n| n.name.starts_with("mirror_"))
}

/// What stands on the body of a file's model.
fn attached(f: &ModelFile) -> Painted {
    joined(f, contract::attachment)
}

/// The nodes of a file that `which` takes by name, as one mesh.
fn joined(f: &ModelFile, which: fn(&str) -> bool) -> Painted {
    let mut out = Painted::default();
    for n in f.nodes.iter().filter(|n| which(&n.name)) {
        out.join(Painted::new(&n.mesh, &f.materials, n.at));
    }
    out
}

impl Parked {
    /// The model in a file of the kind's own, against the kind's figures: its size, its
    /// wheels' places and its triangles.
    pub fn new(kind: VehicleKind, f: &ModelFile) -> Result<Parked, ModelError> {
        let mut bad = kinds_wheels_off(kind, f);
        for n in f.nodes.iter().filter(|n| n.mesh.pos.is_empty()) {
            bad.push(format!("node \"{}\" has no triangles", n.name));
        }
        let part = |name: &str| match f.node(name) {
            Some(n) => Painted::new(&n.mesh, &f.materials, n.at),
            None => Painted::default(),
        };
        let made = Parked {
            body: part("body"),
            wheels: contract::WHEELS.map(part),
            glass: part("glass"),
            attached: attached(f),
        };
        let (tris, budget) = (made.triangles(), vehicles::budget(kind));
        if tris > budget {
            bad.push(format!("{tris} triangles, the kind's budget is {budget}"));
        }
        // (What lies on its surface does not give way: measured with the body, as in `unlike`.)
        let mut measured = made.bare(PALETTE[0].1, true);
        joined(f, contract::measured).append_to(&mut measured.body, PALETTE[0].1);
        bad.extend(vehicles::size_faults(kind, &measured, !has_mirrors(f)));
        if bad.is_empty() {
            Ok(made)
        } else {
            Err(ModelError {
                file: f.file.clone(),
                problems: bad,
            })
        }
    }

    /// The vehicle in palette colour `colour`, with its wheels or without
    /// (`vehicles::build`, `build_body`).
    #[cfg(test)]
    pub fn vehicle(&self, colour: usize, wheels: bool) -> VehicleMesh {
        self.painted(PALETTE[colour % PALETTE.len()].1, wheels)
    }

    /// The vehicle in this paint (sRGB), with its wheels or without.
    fn painted(&self, paint: [f32; 4], wheels: bool) -> VehicleMesh {
        let mut vm = self.bare(paint, wheels);
        self.attached.append_to(&mut vm.body, paint);
        vm
    }

    /// `vehicle` without what stands on its body.
    fn bare(&self, paint: [f32; 4], wheels: bool) -> VehicleMesh {
        let mut vm = vehicles::new_mesh();
        self.body.append_to(&mut vm.body, paint);
        #[cfg(test)]
        (vm.wheels = wheels);
        if wheels {
            for w in &self.wheels {
                w.append_to(&mut vm.body, paint);
            }
        }
        // (The colour in the file is the tint of the driven car's see-through glass. Parked,
        // glass is solid, in one colour for every kind.)
        self.glass.append_to(&mut vm.glass, paint);
        vm.glass.col.fill(vehicles::GLASS);
        vm
    }
}

// ---- A parked kind from a car's full file ----------------------------------------------------

/// How far a car's size may be from its parked kind's figures before it is said [m]: the band
/// of a kind's own file (`vehicles::size_faults`), taken for the tracks too. Said and not
/// refused, for the kind's figures may be the older ones.
const SIZE_OFF: f32 = 0.02;

/// A door mirror, for the car's width: a piece of the body (triangles joined by their corners)
/// that is shorter than this every way [m] and stands wholly in the upper half of the car. An
/// assumption, from the mirrors of the cars modelled in December 2026 (10 to 24 cm long, from
/// 64 % of the height up); a bumper, an arch, a sill or a side is longer or lower. A
/// mirror welded to its door is not found, and then counts in the width.
///
/// Only for a file without mirror nodes (`mirror_l`, `contract::ATTACHMENTS`): where a file
/// has one, its mirrors are where it says, and all of the body is the car's width.
const MIRROR: f32 = 0.30;

/// How far a wheel's node may be turned and still be stood upright on a parked car [rad]
/// (5 degrees). An assumption: the most camber or toe of the cars is 3 degrees, and a node
/// turned further was turned with its mesh the other way.
const UPRIGHT: f32 = 0.0873;

/// How deep the rim is that a parked car's glass gets where it stands off the body [m]
/// (`rim`). An assumption: twice the largest step of the models built in code, the city car's
/// rear window (10 mm).
const RIM: f32 = 0.02;

/// The triangles that the lot can still take on `low` with the game's own models, as last written
/// down (`AGENTS.md`, "Adding a challenge": 381,425 of `bench::BUDGET_TRIS_TARGET` on 25 December
/// 2026). For the line printed at the start only.
#[cfg(not(target_arch = "wasm32"))]
const LOT_ROOM: usize = 18_575;

/// The body's corners without its door mirrors' (`MIRROR`), for a car `height` high. (A kind's
/// own file has them left out by a height known for the kind: `vehicles::size_faults`.)
fn without_mirrors(body: &[[f32; 3]], height: f32) -> Vec<Vec3> {
    let piece = Pieces::of(body).piece;
    let mut size = vec![(Vec3::INFINITY, Vec3::NEG_INFINITY); piece.len()];
    for (&i, p) in piece.iter().zip(body) {
        let p = Vec3::from(*p);
        size[i] = (size[i].0.min(p), size[i].1.max(p));
    }
    let mirror = |i: usize| {
        let (lo, hi) = size[i];
        (hi - lo).max_element() < MIRROR && lo.y > 0.5 * height
    };
    let kept = piece.iter().zip(body).filter(|(i, _)| !mirror(**i));
    kept.map(|(_, p)| Vec3::from(*p)).collect()
}

/// The rim of a parked car's glass, from each open edge of a sheet of it inwards by `RIM`.
///
/// A driven car's window is an opening in the body with a sheet of glass over it, some
/// millimetres out. Parked, the glass is solid and casts the car's shadow with the body, and
/// the sun shines through that step: lines of light in the shadow, along the windows. (The
/// parked models built in code have the body going on behind their glass.) The rim closes it.
/// An edge the glass shares with the body (`body`: its corners) has no step, and a pane that
/// is a closed solid has no open edge. Of a pane made of two sheets back to back only the one
/// that faces out gets a rim, whether or not the two have their corners in common: inwards is
/// away from a sheet's front, which for the inner sheet is out of the car.
fn rim(glass: &Painted, body: &[[f32; 3]]) -> Painted {
    let key = |p: &[f32; 3]| p.map(|x| (x * 1e4).round() as i32);
    let edge = |i: usize| (i, 3 * (i / 3) + (i + 1) % 3);
    let ends = |i: usize| {
        let (a, b) = edge(i);
        let (a, b) = (key(&glass.pos[a]), key(&glass.pos[b]));
        (a.min(b), a.max(b))
    };
    let at = |i: usize| Vec3::from(glass.pos[i]);
    let front = |i: usize| {
        let i = 3 * (i / 3);
        (at(i + 1) - at(i))
            .cross(at(i + 2) - at(i))
            .normalize_or_zero()
    };
    let mut sides: HashMap<_, Vec<usize>> = HashMap::new();
    for i in 0..glass.pos.len() {
        sides.entry(ends(i)).or_default().push(i);
    }
    // (Another triangle goes on from the edge: one that is not this one's own back.)
    let goes_on = |i: usize| {
        let other = |j: &usize| j / 3 != i / 3 && front(*j).dot(front(i)) > -0.999;
        sides[&ends(i)].iter().any(other)
    };
    // What a pane faces away from: along the car the middle of its glass (a windscreen may stand
    // behind the middle of a car with a long nose), else the middle of the car.
    let of = |points: &mut dyn Iterator<Item = &[f32; 3]>| {
        let all = points.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p)))
        });
        (all.0 + all.1) / 2.0
    };
    let mut middle = of(&mut glass.pos.iter().chain(body));
    middle.x = of(&mut glass.pos.iter()).x;
    let faces_in = |i: usize| {
        let t = 3 * (i / 3);
        let to = (at(t) + at(t + 1) + at(t + 2)) / 3.0 - middle;
        front(i).dot(to) < -1e-4
    };
    let on_body: HashSet<[i32; 3]> = body.iter().map(key).collect();
    let mut out = Painted::default();
    for i in 0..glass.pos.len() {
        let (p, q) = ends(i);
        let on_the_body = on_body.contains(&p) && on_body.contains(&q);
        if p == q || on_the_body || goes_on(i) || faces_in(i) {
            continue;
        }
        let face = front(i);
        let (a, b) = edge(i);
        let (inwards, col) = (-RIM * face, glass.col[i]);
        let (a, b) = (at(a), at(b));
        let nor = (b - a).cross(face).normalize_or_zero();
        for p in [b, a, a + inwards, b, a + inwards, b + inwards] {
            out.pos.push(p.to_array());
            out.nor.push(nor.to_array());
            out.col.push(col);
        }
    }
    out
}

/// A wheel's node stood upright and straight, as the parked kinds built in code have theirs:
/// the file's carry the camber and the toe of the driven car.
fn upright(at: Transform) -> Transform {
    match at.rotation.angle_between(Quat::IDENTITY) {
        a if a <= UPRIGHT => Transform::from_translation(at.translation),
        _ => at,
    }
}

impl Parked {
    /// The parked kind in a car's full file: its body, its glass and its wheels, and none of
    /// the driven car's other parts (`contract::parked_part`); and what to print of it.
    /// `wheels`: where that car's stand (`model_car::wheel_places`; None: a kind without a
    /// car, held to its own figures). A wheel elsewhere and a part without triangles are
    /// refused. Another size and more triangles than the kind's are said, and the run goes on:
    /// the option is for trying models, and which of the figures are right, and what the parked
    /// cars may cost, is not decided by it.
    pub fn from_car(
        kind: VehicleKind,
        f: &ModelFile,
        wheels: Option<[Vec3; 4]>,
    ) -> Result<(Parked, String), ModelError> {
        let mut bad = match wheels {
            Some(want) => {
                let mut bad = crate::model_car::wheels_off(f, want);
                bad.extend(frame_off(kind, want));
                bad
            }
            None => kinds_wheels_off(kind, f),
        };
        let parts = || {
            let part = |n: &Node| contract::parked_part(&n.name);
            f.nodes.iter().filter_map(move |n| Some((part(n)?, n)))
        };
        for (_, n) in parts() {
            if n.mesh.pos.is_empty() {
                bad.push(format!("node \"{}\" has no triangles", n.name));
            }
            bad.extend(crate::model_car::faces_off(n, &f.materials));
        }
        if !bad.is_empty() {
            return Err(ModelError {
                file: f.file.clone(),
                problems: bad,
            });
        }
        let all = |part: ParkedPart| {
            let mut out = Painted::default();
            for (_, n) in parts().filter(|(is, _)| *is == part) {
                out.join(Painted::new(&n.mesh, &f.materials, n.at));
            }
            out
        };
        let wheel = |name: &str| match f.node(name) {
            Some(n) => Painted::new(&n.mesh, &f.materials, upright(n.at)),
            None => Painted::default(),
        };
        let (body, mut glass) = (all(ParkedPart::Body), all(ParkedPart::Glass));
        glass.join(rim(&glass, &body.pos));
        let made = Parked {
            body,
            wheels: contract::WHEELS.map(wheel),
            glass,
            attached: all(ParkedPart::Attachment),
        };

        let mut said = vec![format!(
            "parked as the {}: {} triangles, without a cabin",
            kind.name(),
            made.triangles()
        )];
        // (A driven car's file must have it; one put in `parked/` is asked for the parked parts.)
        let roof = "roof_fabric";
        let has_one = |car: CarKind| contract::driven(car).parts.contains(&roof);
        if kind.car().is_some_and(has_one) && f.node(roof).is_none() {
            said.push(format!(
                "WARNING: no node \"{roof}\" in the file: it is parked with an open roof"
            ));
        }
        said.extend(made.unlike(kind, f).map(|s| format!("WARNING: {s}")));
        let (tris, budget) = (made.triangles(), vehicles::budget(kind));
        if tris > budget {
            said.push(format!(
                "WARNING: {tris} triangles parked, the kind's budget is {budget}"
            ));
        }
        Ok((made, said.join("; ")))
    }

    fn triangles(&self) -> usize {
        let parts = [&self.body, &self.glass, &self.attached];
        let parts = self.wheels.iter().chain(parts);
        parts.map(|p| p.pos.len()).sum::<usize>() / 3
    }

    /// Where the car is not the size of the kind's figures, or does not stand as they do: all
    /// of the figures, the kind's beside them. What gives way on the body and has a node of its
    /// own (a mirror, an aerial) is no part of its size, and what lies on it is; a mirror
    /// inside the body is looked for by its size (`MIRROR`) only in a file without mirror
    /// nodes.
    fn unlike(&self, kind: VehicleKind, f: &ModelFile) -> Option<String> {
        let sp = vehicle_kinds::spec(kind);
        let bounds = |points: &mut dyn Iterator<Item = Vec3>| {
            points.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p), hi.max(p))
            })
        };
        // (What lies on its surface does not give way: it is measured with the body.)
        let lies_on = f.nodes.iter().filter(|n| contract::measured(&n.name));
        let lies_on: Vec<Vec3> = (lies_on
            .flat_map(|n| n.mesh.pos.iter().map(|p| n.at.transform_point((*p).into()))))
        .collect();
        let every = self.wheels.iter().chain([&self.body, &self.glass]);
        let every = every.flat_map(|p| &p.pos).map(|p| Vec3::from(*p));
        let (low, high) = bounds(&mut every.chain(lies_on.iter().copied()));
        let rest = self.wheels.iter().chain([&self.glass]);
        let rest = rest
            .flat_map(|p| &p.pos)
            .map(|p| Vec3::from(*p))
            .chain(lies_on.iter().copied());
        let body = match has_mirrors(f) {
            true => self.body.pos.iter().map(|p| Vec3::from(*p)).collect(),
            false => without_mirrors(&self.body.pos, high.y - low.y),
        };
        // (The mirrors are left out of the width alone.)
        let (narrow, wide) = bounds(&mut body.into_iter().chain(rest));
        let lo = Vec3::new(low.x, low.y, narrow.z);
        let hi = Vec3::new(high.x, high.y, wide.z);
        let size = hi - lo;
        let z = |i: usize| {
            f.node(contract::WHEELS[i])
                .map_or(0.0, |n| n.at.translation.z)
        };
        let figures = [
            ("length", size.x, sp.length),
            ("height", size.y, sp.height),
            ("width without door mirrors", size.z, sp.width),
            ("front track", z(1) - z(0), sp.track[0]),
            ("rear track", z(3) - z(2), sp.track[1]),
        ];
        let mut said = Vec::new();
        if figures.iter().any(|(_, a, b)| (a - b).abs() > SIZE_OFF) {
            let list = figures.map(|(what, a, b)| format!("{what} {a:.3} ({b:.3})"));
            said.push(format!(
                "not the size of the kind's figures (in brackets): {}",
                list.join(", ")
            ));
        }
        said.extend(vehicles::place_faults(lo, hi));
        (!said.is_empty()).then(|| said.join("; "))
    }
}

/// The parked cars of the lot with these models: how many, and their triangles.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn lot_triangles(files: &Registry) -> (usize, usize) {
    let parked = crate::layout::Layout::parking_lot().parked;
    let of = |files: &Registry, k: VehicleKind| {
        let it = files.parked.iter().find(|(kind, _)| *kind == k);
        it.map(|(_, p)| p.triangles())
    };
    // (A folder's models alone, as the tests read them, are not every kind's.)
    let each = |k| of(files, k).or_else(|| of(own().ok()?, k)).unwrap_or(0);
    (parked.len(), parked.iter().map(|p| each(p.kind)).sum())
}

/// What the parked cars of the lot cost with models that are tried, one of them over its kind's
/// budget. (`low` draws them all with their real bodies.)
#[cfg(not(target_arch = "wasm32"))]
fn lot_said(files: &Registry) -> Option<String> {
    let over = |(k, p): &(VehicleKind, Parked)| p.triangles() > vehicles::budget(*k);
    if !files.parked.iter().any(over) {
        return None;
    }
    // (Only to compare with: a file refused here may have had its place taken by a tried one.)
    let (parked, cars, people) = game_files();
    let own = quietly(|| read_all(parked, cars, people, Vec::new())).ok()?.0;
    let ((cars, now), (_, games)) = (lot_triangles(files), lot_triangles(&own));
    let more = now as i64 - games as i64;
    Some(format!(
        "{}the lot's {cars} parked cars have {now} triangles with these models, {games} with the \
         game's own: {more:+}, and the lot has room for {LOT_ROOM} more on `low` (of {}, on 25 \
         December 2026)",
        if more > LOT_ROOM as i64 {
            "WARNING: "
        } else {
            ""
        },
        crate::bench::BUDGET_TRIS_TARGET
    ))
}

// ---- Where the files come from ---------------------------------------------------------------

/// The models read from files.
#[derive(Default)]
pub struct Registry {
    parked: Vec<(VehicleKind, Parked)>,
    cars: Vec<DrivenCar>,
    /// The cars whose file is one of a folder's, on trial.
    tried: Vec<CarKind>,
}

impl Registry {
    #[cfg(test)]
    pub(crate) fn of(car: DrivenCar) -> Registry {
        Registry {
            cars: vec![car],
            ..Default::default()
        }
    }

    /// The vehicle from its file, if there is one for the kind.
    pub fn vehicle(&self, kind: VehicleKind, colour: usize, wheels: bool) -> Option<VehicleMesh> {
        let (_, p) = self.parked.iter().find(|(k, _)| *k == kind)?;
        Some(p.painted(kind.paint(colour), wheels))
    }

    /// Whether the car's file is one on trial (`--models`), not the game's own.
    pub fn tried(&self, kind: CarKind) -> bool {
        self.tried.contains(&kind)
    }

    /// The driven car from its file, if there is one for it (`car_view`).
    pub fn car(&self, kind: CarKind) -> Option<&DrivenCar> {
        self.cars.iter().find(|c| c.kind == kind)
    }
}

/// This run's. Set once, before anything is drawn; a test that does not set it builds every kind in
/// code (`vehicles::in_code`).
static FROM_FILES: OnceLock<Registry> = OnceLock::new();

/// This run's models from files, if it has any (`vehicles::assemble`, `car_view::DrawnAs`).
pub fn in_use() -> Option<&'static Registry> {
    FROM_FILES.get()
}

/// The models that the parked vehicles are drawn from: the run's, or the game's own where it has
/// installed none (`check_own`).
#[cfg(not(test))]
pub fn of_this_run() -> &'static Registry {
    in_use().unwrap_or_else(|| own().unwrap_or_else(|e| panic!("{e}")))
}

/// How the files compiled into the game (`model_files`) are called in the run's lines.
pub const BUILT_IN: &str = "builtin";

/// A folder of models to try in this run over the game's own: `--models DIR`, else
/// `M7_MODELS`.
pub fn source(args: &[String]) -> Option<String> {
    crate::cli::value(args, "--models")
        .or_else(|| std::env::var("M7_MODELS").ok())
        .filter(|d| !d.is_empty())
}

/// The names in a folder that end in `.glb`, sorted (a broken link's too; none if there is no
/// such folder).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn glb_names(dir: &Path) -> Result<Vec<String>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut names = Vec::new();
    for e in entries {
        let e = e.map_err(|e| format!("{}: {e}", dir.display()))?;
        let name = e.file_name().to_string_lossy().into_owned();
        // (macOS leaves `._NAME` files beside others on some disks.)
        if name.to_lowercase().ends_with(".glb") && !name.starts_with('.') {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// A file to read.
struct Found {
    /// Which of the kinds, or of the cars, it is of.
    index: usize,
    /// For messages.
    name: String,
    bytes: Bytes,
}

enum Bytes {
    /// (Not in a browser, which has no folders.)
    #[cfg(not(target_arch = "wasm32"))]
    In(PathBuf),
    Here(&'static [u8]),
}

impl Bytes {
    /// Whether they are a file of a folder that is tried, not one of the game's own.
    fn tried(&self) -> bool {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Bytes::In(_) => true,
            Bytes::Here(_) => false,
        }
    }
}

/// The files of a folder, each of which must be named in `names`.
#[cfg(not(target_arch = "wasm32"))]
fn found_in(dir: &Path, names: &[&str], wrong: &mut Vec<String>) -> Vec<Found> {
    let mut found = Vec::new();
    let files = glb_names(dir).unwrap_or_else(|e| {
        wrong.push(e);
        Vec::new()
    });
    for file in files {
        let path = dir.join(&file);
        let name = path.display().to_string();
        // (Compared as listed: a disk that takes `Paciosa.glb` for `paciosa.glb` is not asked.)
        let Some(index) = names.iter().position(|n| file == format!("{n}.glb")) else {
            wrong.push(format!(
                "{name}: not a name of a model here (NAME.glb, NAME one of {})",
                names.join(", ")
            ));
            continue;
        };
        let bytes = Bytes::In(path);
        found.push(Found { index, name, bytes });
    }
    found
}

/// The files, read and checked by `make`: it is given the index, the file's name and its
/// bytes, and says what to print of it. (Each on a thread of its own: a car's file is checked
/// against the car's physics, built for it. The web build has one thread: one after another.)
fn load_each<T: Send>(
    found: Vec<Found>,
    wrong: &mut dyn FnMut(&Found, String),
    make: impl Fn(usize, &str, &[u8]) -> Result<(T, String), ModelError> + Sync,
) -> Vec<T> {
    let mut out = Vec::new();
    let one = |f: &Found| {
        let start = bevy::platform::time::Instant::now();
        let name = &f.name;
        #[cfg(not(target_arch = "wasm32"))]
        let read;
        let bytes = match &f.bytes {
            Bytes::Here(bytes) => bytes,
            #[cfg(not(target_arch = "wasm32"))]
            Bytes::In(path) => {
                read = std::fs::read(path).map_err(|e| format!("{name}: cannot be read: {e}"))?;
                read.as_slice()
            }
        };
        let (made, said) = make(f.index, name, bytes).map_err(|e| e.to_string())?;
        let ms = start.elapsed().as_secs_f64() * 1e3;
        Ok((
            made,
            format!("{name}: {said}, read and checked in {ms:.2} ms"),
        ))
    };
    #[cfg(target_arch = "wasm32")]
    let all: Vec<Result<(T, String), String>> = found.iter().map(one).collect();
    #[cfg(not(target_arch = "wasm32"))]
    let all: Vec<Result<(T, String), String>> = std::thread::scope(|s| {
        let one = &one;
        let each: Vec<_> = found.iter().map(|f| s.spawn(move || one(f))).collect();
        each.into_iter()
            .zip(&found)
            // (A panic has said its own reason: the file is wrong like any other.)
            .map(|(t, f)| t.join().unwrap_or_else(|_| Err(format!("{}: its check broke off", f.name))))
            .collect()
    });
    for (f, made) in found.iter().zip(all) {
        match made {
            Ok((made, line)) => {
                say(&line);
                out.push(made);
            }
            Err(e) => wrong(f, e),
        }
    }
    out
}

/// Whether the lines of the files read are left out (the self-test, whose lines are its own).
static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The game's own models read and checked as a run reads them (`own`): how many
/// cars and parked kinds, or everything that is wrong with a file (`selftest`).
pub fn check_game_files() -> Result<(usize, usize), String> {
    let models = own()?;
    Ok((models.cars.len(), models.parked.len()))
}

/// Print a line. (In the browser, where standard output goes nowhere, to its console: the
/// models are read before the app is made, and its log with it.)
fn say(line: &str) {
    if QUIET.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    web_sys::console::log_1(&format!("7m: {line}").into());
    #[cfg(not(target_arch = "wasm32"))]
    println!("{line}");
}

/// A file of `DIR/parked`: the kind's own, held to all its figures (`Parked::new`), or a
/// car's full file (`contract::full`, `Parked::from_car`).
fn parked_from(
    kind: VehicleKind,
    name: &str,
    bytes: &[u8],
    tried: bool,
) -> Result<(Parked, String), ModelError> {
    // (As in `car_from`: in the vehicle's own folder the file is that vehicle's, whatever its root.)
    let rooted = |c: contract::Contract| contract::Contract { any_root: !tried, ..c };
    // (A file that cannot be parsed has no names: `read` says what is wrong with it.)
    let nodes = parsed(bytes).map(|(doc, _)| {
        let names = doc.nodes().map(|n| n.name().unwrap_or_default().into());
        names.collect::<Vec<String>>()
    });
    if let Some(full) = contract::full(kind, &nodes.unwrap_or_default()) {
        let f = read(name, bytes, &rooted(full))?;
        let wheels = kind.car().map(|c| crate::model_car::wheel_places(c, &f));
        return Parked::from_car(kind, &f, wheels.transpose()?);
    }
    let p = Parked::new(kind, &read(name, bytes, &rooted(contract::parked(kind)))?)?;
    let said = format!("{} triangles", p.triangles());
    Ok((p, said))
}

/// A folder's models alone, as the tests read one (a run reads it over the game's own,
/// `load_over`): `DIR/parked/KIND.glb` and `DIR/cars/CAR.glb` for every kind and every car that has
/// one, a line printed for each. A kind without a file is drawn from its car's, if that is
/// there (`VehicleKind::car`). Any other `.glb` there, or in `DIR` itself, is an error: it
/// would be left out unnoticed. `DIR/people` as in a run (`people_over`).
#[cfg(all(test, not(target_arch = "wasm32")))]
pub fn load(dir: &Path) -> Result<Registry, String> {
    let (parked, cars) = (dir.join("parked"), dir.join("cars"));
    let folders = format!("{} and {}", parked.display(), cars.display());
    let mut wrong: Vec<String> = glb_names(dir)?
        .iter()
        .map(|n| format!("{}: models are read from {folders}", dir.join(n).display()))
        .collect();
    let kinds: Vec<&str> = VehicleKind::read().map(|k| k.name()).collect();
    let all: Vec<CarKind> = CarKind::all().collect();
    let keys: Vec<&str> = all.iter().map(|k| k.key()).collect();
    let parked = found_in(&parked, &kinds, &mut wrong);
    let cars = found_in(&cars, &keys, &mut wrong);
    if wrong.is_empty() && parked.is_empty() && cars.is_empty() {
        return Err(format!(
            "no model in {folders} (parked: {}; cars: {})",
            kinds.join(", "),
            keys.join(", ")
        ));
    }
    let (people, _) = people_over(dir, &mut wrong);
    registry(parked, cars, people, wrong)
}

/// The run's own files: those of the kinds that are only parked (each found by its place in
/// `VehicleKind::read`), the cars' (by its place in `CarKind::all`) and the figures'.
fn game_files() -> (Vec<Found>, Vec<Found>, Vec<Found>) {
    let here = |index: usize, name: String, bytes: &'static [u8]| Found {
        index,
        name: format!("{BUILT_IN}/{name}"),
        bytes: Bytes::Here(bytes),
    };
    let cars = CarKind::all().enumerate();
    let parked = VehicleKind::all().filter_map(|k| {
        let (name, bytes) = k.folder().model.as_ref()?;
        Some(Found { index: k.index(), name: name.clone(), bytes: Bytes::Here(bytes) })
    });
    let cars = cars.map(|(index, k)| Found {
        index,
        name: k.folder().model_name.clone(),
        bytes: Bytes::Here(model_files::car(k)),
    });
    let people = (model_files::PEOPLE.into_iter())
        .map(|(name, bytes)| here(0, format!("{}/{name}", figure_contract::FOLDER), bytes));
    (parked.collect(), cars.collect(), people.collect())
}

/// The game's own models, every kind and every car.
pub fn built_in() -> Result<Registry, String> {
    let (parked, cars, people) = game_files();
    registry(parked, cars, people, Vec::new())
}

/// `built_in`, read once and kept, nothing printed.
fn own() -> Result<&'static Registry, String> {
    static OWN: OnceLock<Result<Registry, String>> = OnceLock::new();
    OWN.get_or_init(|| quietly(built_in)).as_ref().map_err(String::clone)
}

/// What `read` reads, its lines (`say`) not printed.
fn quietly<T>(read: impl FnOnce() -> T) -> T {
    use std::sync::atomic::Ordering::Relaxed;
    QUIET.store(true, Relaxed);
    let read = read();
    QUIET.store(false, Relaxed);
    read
}

/// Read the game's own models, for a run that installs none: a car whose model does not fit it is
/// left out before one is chosen.
pub fn check_own() -> Result<(), String> {
    own().map(|_| ())
}

/// A car from the game's own files where the run has installed none (the self-test, tests, and
/// the car the export puts down). A car whose own file is refused is left out before one is
/// chosen, so every car of the run has one.
pub(crate) fn own_car(kind: CarKind) -> &'static DrivenCar {
    let all = own().unwrap_or_else(|e| panic!("{e}"));
    all.car(kind).expect("a file for every car")
}

/// The figures of a run with the folder `dir`: every `DIR/people/NAME.glb`, over the game's own
/// of that name or beside them; and how many are the folder's. (Any name is a figure's: a
/// seat's marker calls it.)
#[cfg(not(target_arch = "wasm32"))]
fn people_over(dir: &Path, wrong: &mut Vec<String>) -> (Vec<Found>, usize) {
    let files = figure::files(dir).unwrap_or_else(|e| {
        wrong.push(e);
        Vec::new()
    });
    let own = files.into_iter().map(|path| Found {
        index: 0,
        name: path.display().to_string(),
        bytes: Bytes::In(path),
    });
    let mut people: Vec<Found> = own.collect();
    let count = people.len();
    let (_, _, game) = game_files();
    let called = |f: &Found| figure::stem(&f.name).to_string();
    let names: Vec<String> = people.iter().map(called).collect();
    people.extend(game.into_iter().filter(|g| !names.contains(&called(g))));
    (people, count)
}

/// The game's models with those of the folder `dir` in their place: `DIR/cars/CAR.glb` for a
/// car's, `DIR/parked/KIND.glb` for a parked kind's (which wins over the car's file for that
/// kind, the game's car file too), and its figures (`people_over`). Every other model is the
/// game's. A folder that is not there or holds no model, and any `.glb` in it that is no
/// model's name, stop the run.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_over(dir: &Path) -> Result<Registry, String> {
    if !dir.is_dir() {
        return Err(format!("{}: no such folder of models", dir.display()));
    }
    let (parked, cars) = (dir.join("parked"), dir.join("cars"));
    let folders = format!("{} and {}", parked.display(), cars.display());
    let mut wrong: Vec<String> = glb_names(dir)?
        .iter()
        .map(|n| format!("{}: models are read from {folders}", dir.join(n).display()))
        .collect();
    let kinds: Vec<&str> = VehicleKind::read().map(|k| k.name()).collect();
    let all: Vec<CarKind> = CarKind::all().collect();
    let keys: Vec<&str> = all.iter().map(|k| k.key()).collect();
    let mut parked = found_in(&parked, &kinds, &mut wrong);
    let mut cars = found_in(&cars, &keys, &mut wrong);
    let (people, own) = people_over(dir, &mut wrong);
    if wrong.is_empty() && parked.is_empty() && cars.is_empty() && own == 0 {
        return Err(format!(
            "no model in {folders} (parked: {}; cars: {}), and no figure in people",
            kinds.join(", "),
            keys.join(", ")
        ));
    }
    let (game_parked, game_cars, _) = game_files();
    // (A kind whose car's file is the folder's is parked from that file, as in the game.)
    let tried = |k: usize| {
        let car = VehicleKind::read().nth(k).and_then(|k| k.car());
        cars.iter().any(|f| Some(all[f.index]) == car)
    };
    let more: Vec<Found> = game_parked
        .into_iter()
        .filter(|g| !parked.iter().any(|f| f.index == g.index) && !tried(g.index))
        .collect();
    parked.extend(more);
    let more: Vec<Found> = game_cars
        .into_iter()
        .filter(|g| !cars.iter().any(|f| f.index == g.index))
        .collect();
    cars.extend(more);
    registry(parked, cars, people, wrong)
}

/// The most triangles a driven car's file may have, the driver apart, before the run says so at
/// its start: one figure for every car, a little over the most of the five plain cars in the game
/// (`model_files::tests::a_driven_car_is_within_its_triangles`, which holds the game's own files
/// to it and has the one exception). An assumption, to find a model that grows unseen: no frame
/// rate was measured for it.
pub(crate) const DRIVEN_BUDGET: usize = 3000;

/// What is said of a driven car's file with more triangles than `DRIVEN_BUDGET`; it is drawn all
/// the same.
fn over_budget(f: &ModelFile) -> Option<String> {
    let all: usize = f.nodes.iter().map(|n| n.mesh.pos.len() / 3).sum();
    (all > DRIVEN_BUDGET)
        .then(|| format!("WARNING: {all} triangles, a driven car's budget is {DRIVEN_BUDGET}"))
}

/// A car's file: the driven car, the kinds that are parked from it (not those of `own`, which
/// have files of their own), and what to print of it. `tried`: the file is one of a folder, whose
/// triangles are held to the budget (`over_budget`).
#[allow(clippy::type_complexity)]
fn car_from(
    car: CarKind,
    name: &str,
    bytes: &[u8],
    own: &[VehicleKind],
    tried: bool,
) -> Result<((DrivenCar, Vec<(VehicleKind, Parked)>), String), ModelError> {
    // (A file that is tried is told apart by its root; one in a car's own folder is that car's.)
    let nodes = contract::Contract { any_root: !tried, ..contract::driven(car) };
    let f = read(name, bytes, &nodes)?;
    let (driven, mut said) = driven_from(car, &f)?;
    if let Some(over) = over_budget(&f).filter(|_| tried) {
        said += &format!("; {over}");
    }
    let mut as_parked = Vec::new();
    let is_it = |k: &VehicleKind| k.car() == Some(car) && !own.contains(k);
    for kind in VehicleKind::all().filter(is_it) {
        let (p, more) = Parked::from_car(kind, &f, Some(driven.wheels))?;
        said += &format!("; {more}");
        as_parked.push((kind, p));
    }
    Ok(((driven, as_parked), said))
}

/// A driven car's file, `f`. It says where its driver sits: a car is never drawn with nobody at
/// the wheel. (Asked here and not in `DrivenCar::new`, which reads whatever seats a file has, none
/// too: the tests of the markers put their own into a car without any.)
fn driven_from(kind: CarKind, f: &ModelFile) -> Result<(DrivenCar, String), ModelError> {
    let made = DrivenCar::new(kind, f);
    let seat = figure_contract::seat(figure_contract::DRIVER);
    if f.node(&seat).is_some() {
        return made;
    }
    let mut refused = made.err().unwrap_or_else(|| ModelError {
        file: f.file.clone(),
        problems: Vec::new(),
    });
    refused.problems.push(format!(
        "no node \"{seat}\": a driven car's file says where its driver sits (a node without \
         faces, see models/README.md)"
    ));
    Err(refused)
}

/// `read_all`, and what it refused of the game's or the player's own folders left out of the run.
fn registry(
    parked: Vec<Found>,
    cars: Vec<Found>,
    people: Vec<Found>,
    wrong: Vec<String>,
) -> Result<Registry, String> {
    let (out, refused) = read_all(parked, cars, people, wrong)?;
    for (kind, why) in refused.cars {
        crate::car_files::leave_out(kind, &why);
    }
    for (kind, why) in refused.parked {
        crate::car_files::leave_out_parked(kind, &why);
    }
    if CarKind::all().next().is_none() {
        return Err("no car to drive: the model of every car is wrong".into());
    }
    Ok(out)
}

/// The cars and the parked vehicles whose own file is wrong, and why.
struct Refused {
    cars: Vec<(CarKind, String)>,
    parked: Vec<(VehicleKind, String)>,
}

/// The models of these files, a figure in every car; `wrong`: what was wrong with where they
/// are.
fn read_all(
    parked: Vec<Found>,
    cars: Vec<Found>,
    people: Vec<Found>,
    mut wrong: Vec<String>,
) -> Result<(Registry, Refused), String> {
    let kinds: Vec<VehicleKind> = VehicleKind::read().collect();
    // (A file that is tried stops the run; a vehicle or a car whose own file is wrong is left out.)
    let mut no_kind = Vec::new();
    let mut refused_parked = |f: &Found, e: String| match f.bytes.tried() {
        true => wrong.push(e),
        false => no_kind.push((kinds[f.index], e)),
    };
    let tried_parked: Vec<usize> = (parked.iter().filter(|f| f.bytes.tried()))
        .map(|f| f.index)
        .collect();
    let mut out = Registry {
        parked: load_each(parked, &mut refused_parked, |i, name, bytes| {
            let kind = kinds[i];
            let (p, said) = parked_from(kind, name, bytes, tried_parked.contains(&i))?;
            Ok(((kind, p), said))
        }),
        ..Default::default()
    };
    let mut own: Vec<VehicleKind> = out.parked.iter().map(|(k, _)| *k).collect();
    own.extend(no_kind.iter().map(|(k, _)| *k));
    let all: Vec<CarKind> = CarKind::all().collect();
    let tried: Vec<usize> = (cars.iter().filter(|f| f.bytes.tried()))
        .map(|f| f.index)
        .collect();
    out.tried = tried.iter().map(|i| all[*i]).collect();
    let mut out_of_it = Vec::new();
    let mut refused = |f: &Found, e: String| match f.bytes.tried() {
        true => wrong.push(e),
        false => out_of_it.push((all[f.index], e)),
    };
    let both = load_each(cars, &mut refused, |i, name, bytes| {
        car_from(all[i], name, bytes, &own, tried.contains(&i))
    });
    let read = |_: usize, name: &str, bytes: &[u8]| figure::read(name, bytes);
    let mut people = load_each(people, &mut |_, e| wrong.push(e), read);
    people.sort_by(|a, b| a.name.cmp(&b.name));
    if !wrong.is_empty() {
        return Err(wrong.join("\n"));
    }
    if !both.is_empty() {
        say(crate::model_car::STAYS_CODE);
    }
    for (mut car, as_parked) in both {
        match car.seat(&people) {
            Ok(lines) => {
                for line in lines {
                    say(&format!("{}: {line}", car.kind.key()));
                }
                out.cars.push(car);
                out.parked.extend(as_parked);
            }
            Err(e) if tried.iter().any(|i| all[*i] == car.kind) => wrong.push(e.to_string()),
            Err(e) => out_of_it.push((car.kind, e.to_string())),
        }
    }
    if !wrong.is_empty() {
        return Err(wrong.join("\n"));
    }
    Ok((out, Refused { cars: out_of_it, parked: no_kind }))
}

/// Read the models for the rest of the run: the game's, and over them those of the folder
/// `over` (`source()`). Every car of the run has its model then; a car of the game's or the
/// player's own whose model does not fit it is left out, and so is a vehicle that is only parked.
pub fn install(over: Option<&str>) -> Result<(), String> {
    let models = match over {
        None => built_in()?,
        #[cfg(not(target_arch = "wasm32"))]
        Some(dir) => {
            let models = load_over(Path::new(dir))?;
            if let Some(line) = lot_said(&models) {
                say(&line);
            }
            models
        }
        // (`web::args_from_query` passes no folder on.)
        #[cfg(target_arch = "wasm32")]
        Some(_) => return Err("a browser has no folder of models".into()),
    };
    FROM_FILES
        .set(models)
        .map_err(|_| "the models are already read".to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::glb;
    use crate::model_export::{driven_scene, parked_scene};
    use serde_json::{json, Value};

    /// How far a colour may be from the code's [sRGB]: the file keeps the linear colour in
    /// f32, and going there and back (and a shade found as a share of the paint) loses some
    /// of the last bits. A 2000th of a step of an 8-bit picture.
    const COLOUR: f32 = 2e-6;

    fn parked_file(kind: VehicleKind, colour: usize) -> Parked {
        let bytes = glb::write(&parked_scene(kind, colour));
        let f = read("test.glb", &bytes, &contract::parked(kind)).unwrap_or_else(|e| panic!("{e}"));
        Parked::new(kind, &f).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The same triangles in any order: places and normals to the bit, colours within
    /// `COLOUR`. The largest difference in colour.
    pub(crate) fn same(a: &MeshBuilder, b: &MeshBuilder, what: &str) -> f32 {
        type Key = Vec<(u32, u32, u32)>;
        let sorted = |m: &MeshBuilder| {
            let mut v: Vec<(Key, Vec<i32>, usize)> = (0..m.pos.len() / 3)
                .map(|t| {
                    let r = 3 * t..3 * t + 3;
                    // (+ 0: a -0 is a 0.)
                    let bits = |v: &[f32; 3]| {
                        let [x, y, z] = v.map(|x| (x + 0.0).to_bits());
                        (x, y, z)
                    };
                    let key = m.pos[r.clone()].iter().chain(&m.nor[r.clone()]).map(bits);
                    // (Two triangles in one place: told apart by their colours.)
                    let col = m.col[r].iter().flatten().map(|c| (c * 1e3).round() as i32);
                    (key.collect(), col.collect(), t)
                })
                .collect();
            v.sort_unstable();
            v
        };
        let (x, y) = (sorted(a), sorted(b));
        assert_eq!(x.len(), y.len(), "{what}: triangles");
        let mut most = 0.0f32;
        for ((k, _, s), (l, _, t)) in x.iter().zip(&y) {
            assert!(k == l, "{what}: a triangle at {:?}", &a.pos[3 * s]);
            for i in 0..3 {
                let d = Vec4::from(a.col[3 * s + i]) - Vec4::from(b.col[3 * t + i]);
                most = most.max(d.abs().max_element());
            }
        }
        assert!(most <= COLOUR, "{what}: a colour {most} off");
        most
    }

    fn same_vehicle(a: &VehicleMesh, b: &VehicleMesh, what: &str) -> f32 {
        assert_eq!(a.wheels, b.wheels);
        same(&a.body, &b.body, &format!("{what} body")).max(same(
            &a.glass,
            &b.glass,
            &format!("{what} glass"),
        ))
    }

    /// The kinds whose size is still that of the body built in code: la Lepre's is of her model
    /// file, which was drawn anew when she became a driven car.
    fn as_in_code() -> impl Iterator<Item = VehicleKind> {
        (VehicleKind::ALL.into_iter()).filter(|&k| k != VehicleKind::Lepre)
    }

    /// Written and read, every kind in every paint is the one built in code, with its
    /// wheels and without.
    #[test]
    fn files_are_the_vehicles_built_in_code() {
        let mut most = 0.0f32;
        for kind in as_in_code() {
            for colour in 0..PALETTE.len() {
                let p = parked_file(kind, colour);
                let n = format!("{} {}", kind.name(), PALETTE[colour].0);
                most = most
                    .max(same_vehicle(
                        &p.vehicle(colour, true),
                        &vehicles::build(kind, colour),
                        &n,
                    ))
                    .max(same_vehicle(
                        &p.vehicle(colour, false),
                        &vehicles::build_body(kind, colour),
                        &n,
                    ));
            }
        }
        println!("largest difference in colour {most:e} (sRGB)");
    }

    /// What of a kind follows the colour's number in code, beside the paint: a file has the
    /// one it was written with.
    fn variant(kind: VehicleKind, colour: usize) -> Vec<bool> {
        match kind {
            VehicleKind::Piera => {
                let (a, b, c) = vehicles::piera_variant(colour);
                vec![a, b, c]
            }
            VehicleKind::Paciosa => vec![vehicles::vinyl_roof(kind, colour)],
            VehicleKind::Codamozza | VehicleKind::Camoscio => {
                let (a, b, c) = vehicles::hatch_variant(colour);
                vec![a, b, c]
            }
            VehicleKind::Peperina => {
                let (front, first, _) = vehicles::peperina_livery(colour);
                vec![front, first == PALETTE[colour].1]
            }
            VehicleKind::Bus => Vec::new(),
            _ => unreachable!("{kind:?} is none of the game's"),
        }
    }

    /// One file in every paint: written in one colour and painted in another of the same
    /// variant, it is the vehicle built in that one.
    #[test]
    fn one_file_takes_every_paint() {
        let mut most = 0.0f32;
        for kind in as_in_code() {
            let mut pairs = 0;
            for a in 0..PALETTE.len() {
                let p = parked_file(kind, a);
                for b in (0..PALETTE.len()).filter(|&b| b != a) {
                    if variant(kind, a) != variant(kind, b) {
                        continue;
                    }
                    let n = format!("{} {} as {}", kind.name(), PALETTE[a].0, PALETTE[b].0);
                    most = most.max(same_vehicle(
                        &p.vehicle(b, true),
                        &vehicles::build(kind, b),
                        &n,
                    ));
                    pairs += 1;
                }
            }
            println!("{}: {pairs} pairs of paints", kind.name());
            assert!(pairs > 0, "{}", kind.name());
        }
        println!("largest difference in colour {most:e} (sRGB)");
    }

    /// The colours of the paint materials in the file are a preview: another colour on any
    /// of them, or on all, changes nothing in the game.
    #[test]
    fn paint_colours_in_the_file_change_nothing() {
        let kind = VehicleKind::Paciosa;
        let mut s = parked_scene(kind, 0);
        let painted = |m: &glb::Material| m.name.starts_with("paint");
        assert!(s.materials.iter().filter(|m| painted(m)).count() > 1);
        for only in ["paint", ""] {
            for m in s.materials.iter_mut().filter(|m| painted(m)) {
                if only.is_empty() || m.name == only {
                    m.colour = [0.9, 0.01, 0.4, 1.0];
                }
            }
            let f = read("t.glb", &glb::write(&s), &contract::parked(kind)).unwrap();
            let p = Parked::new(kind, &f).unwrap();
            same_vehicle(&p.vehicle(6, true), &vehicles::build(kind, 6), "recoloured");
        }
    }

    /// The shares the models built in code use, and that every colour of every file is
    /// within glTF's range.
    #[test]
    fn shares_of_the_paint() {
        let mut names = std::collections::BTreeSet::new();
        for kind in VehicleKind::ALL {
            for colour in 0..PALETTE.len() {
                for m in parked_scene(kind, colour).materials {
                    let n = format!("{} {}: {}", kind.name(), PALETTE[colour].0, m.name);
                    assert!(m.colour.iter().all(|x| (0.0..=1.0).contains(x)), "{n}");
                    if m.name.starts_with("paint") {
                        names.insert(m.name);
                    }
                }
            }
        }
        println!("parked: {names:?}");
        let longest = names.iter().map(|n| n.len()).max();
        assert_eq!(longest, Some("paint_000".len()), "{names:?}");
    }

    /// The driven cars' files keep to the contract too.
    #[test]
    fn driven_files_keep_to_the_contract() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for kind in CarKind::ALL {
            let bytes = glb::write(&driven_scene(kind));
            if let Err(e) = read(kind.key(), &bytes, &contract::driven(kind)) {
                panic!("{e}");
            }
        }
    }

    /// What reading and checking `s` as `kind` says.
    fn refused(kind: VehicleKind, bytes: &[u8]) -> String {
        read("paciosa.glb", bytes, &contract::parked(kind))
            .and_then(|f| Parked::new(kind, &f))
            .err()
            .expect("refused")
            .to_string()
    }

    /// The file with its JSON changed.
    fn with_json(bytes: &[u8], edit: impl FnOnce(&mut Value)) -> Vec<u8> {
        let size = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let mut v: Value = serde_json::from_slice(&bytes[20..20 + size]).unwrap();
        edit(&mut v);
        let mut text = serde_json::to_vec(&v).unwrap();
        text.resize(text.len().next_multiple_of(4), b' ');
        let rest = &bytes[20 + size..];
        let mut out = b"glTF\x02\0\0\0".to_vec();
        out.extend(((20 + text.len() + rest.len()) as u32).to_le_bytes());
        out.extend((text.len() as u32).to_le_bytes());
        out.extend(b"JSON");
        out.extend(&text);
        out.extend(rest);
        out
    }

    /// Each refusal and its message.
    #[test]
    fn wrong_files_say_what_is_wrong() {
        let kind = VehicleKind::Paciosa;
        type Edit = fn(&mut glb::Scene);
        fn node(s: &mut glb::Scene, n: &str) -> usize {
            s.nodes.iter().position(|x| x.name == n).unwrap()
        }
        let cases: [(&str, Edit, &[&str]); 12] = [
            (
                "a wheel renamed",
                |s| {
                    let i = node(s, "wheel_rl");
                    s.nodes[i].name = "Cube.001".into();
                },
                &[
                    "paciosa.glb: ",
                    "no node \"wheel_rl\"",
                    "unknown node \"Cube.001\"",
                ],
            ),
            (
                "a wheel moved 15 mm back and 6 mm up",
                |s| {
                    // (glTF's axes: up is Y and forward is Z)
                    let i = node(s, "wheel_fl");
                    s.nodes[i].translation[2] -= 0.015;
                    s.nodes[i].translation[1] += 0.006;
                },
                &[
                    "wheel_fl at x 1.385, the kind's is 1.400",
                    "wheel_fl at y 0.301, the kind's is 0.295",
                ],
            ),
            (
                "too long",
                |s| {
                    for p in &mut s.meshes[0].primitives {
                        p.pos.iter_mut().for_each(|v| v[2] *= 1.02);
                    }
                },
                &["length 4.430, the kind's is 4.340"],
            ),
            (
                "too many triangles",
                |s| {
                    let p = &mut s.meshes[0].primitives[0];
                    for _ in 0..20 {
                        p.pos.extend_from_within(..30);
                        p.nor.extend_from_within(..30);
                    }
                },
                &["1602 triangles, the kind's budget is 1500"],
            ),
            (
                "a material of Blender's",
                |s| s.materials[1].name = "Material".into(),
                &["material \"Material\" is not in the contract"],
            ),
            (
                "a scaled part",
                |s| {
                    let i = node(s, "body");
                    s.nodes[i].scale = [1.0, 1.1, 1.0];
                },
                &["node \"body\" is scaled 1.000 x 1.100 x 1.000"],
            ),
            (
                "a scaled root",
                |s| s.nodes[0].scale = [2.0; 3],
                &[
                    "node \"paciosa\" is scaled 2.000",
                    "node \"glass\" is under the scaled node \"paciosa\"",
                ],
            ),
            (
                "another root",
                |s| s.nodes[0].name = "Scene".into(),
                &["unknown node \"Scene\"", "no node \"paciosa\""],
            ),
            (
                "a part twice",
                |s| {
                    let i = node(s, "wheel_rr");
                    s.nodes[i].name = "wheel_rl".into();
                },
                &["node \"wheel_rl\" is there twice", "no node \"wheel_rr\""],
            ),
            (
                "a part without a mesh",
                |s| {
                    let i = node(s, "glass");
                    s.nodes[i].mesh = None;
                },
                &["node \"glass\" has no triangles"],
            ),
            (
                "raised",
                |s| s.nodes[0].translation[1] = 0.004,
                // (Under the limits of the ground and the wheels.)
                &[],
            ),
            (
                "raised more",
                |s| s.nodes[0].translation[1] = 0.03,
                &["wheel_rr at y 0.325", "stands 0.030 m from the ground"],
            ),
        ];
        for (what, edit, want) in cases {
            let mut s = parked_scene(kind, 0);
            edit(&mut s);
            let bytes = glb::write(&s);
            if want.is_empty() {
                let f = read("paciosa.glb", &bytes, &contract::parked(kind)).unwrap();
                assert!(Parked::new(kind, &f).is_ok(), "{what}");
                continue;
            }
            let said = refused(kind, &bytes);
            println!("{what}: {said}");
            for w in want {
                assert!(said.contains(w), "{what}: no '{w}' in: {said}");
            }
        }
        let good = glb::write(&parked_scene(kind, 0));
        let picture = with_json(&good, |v| {
            v["images"] = json!([{ "mimeType": "image/png", "bufferView": 0 }]);
            v["textures"] = json!([{ "source": 0 }]);
        });
        let said = refused(kind, &picture);
        assert!(said.contains("1 images and 1 textures"), "{said}");
    }

    /// Every number of a file's JSON replaced by awkward ones in turn, and the file cut at
    /// many places: read or refused, never a panic.
    #[test]
    fn spoilt_files_are_refused_not_a_panic() {
        let kind = VehicleKind::Bus;
        let good = glb::write(&parked_scene(kind, 0));
        fn numbers(v: &Value, at: String, out: &mut Vec<String>) {
            match v {
                Value::Number(_) => out.push(at),
                Value::Array(a) => {
                    // (The first few of a long list are like the rest.)
                    for (i, x) in a.iter().enumerate().take(8) {
                        numbers(x, format!("{at}/{i}"), out);
                    }
                }
                Value::Object(o) => o
                    .iter()
                    .for_each(|(k, x)| numbers(x, format!("{at}/{k}"), out)),
                _ => {}
            }
        }
        let mut places = Vec::new();
        with_json(&good, |v| numbers(v, String::new(), &mut places));
        let mut tried = 0;
        for at in &places {
            for x in [
                json!(0),
                json!(1),
                json!(3),
                json!(5120),
                json!(5123),
                json!(5125),
                json!(5126),
                json!(1_000_000_000u64),
                json!(u64::MAX),
                json!(-1),
                json!(1e38),
            ] {
                let bytes = with_json(&good, |v| *v.pointer_mut(at).unwrap() = x.clone());
                let _ =
                    read("t.glb", &bytes, &contract::parked(kind)).map(|f| Parked::new(kind, &f));
                tried += 1;
            }
        }
        for n in (0..good.len()).step_by(997) {
            assert!(
                read("t.glb", &good[..n], &contract::parked(kind)).is_err(),
                "{n}"
            );
        }
        println!("{} numbers, {tried} files", places.len());
        assert!(places.len() > 100);
    }

    /// A cloth's shape keys: each number of them spoilt, no panic; a name that is no share of the
    /// way, a list that does not end at the end of it and a missing one are said.
    #[test]
    fn shape_keys_that_are_wrong_are_said() {
        let kind = CarKind::Piera;
        let good = crate::model_files::car(kind);
        let tried = |to: &dyn Fn(&mut Value)| read("t.glb", &with_json(good, to), &contract::driven(kind));
        let cloth = |v: &Value| -> (usize, usize) {
            let node = v["nodes"].as_array().unwrap().iter().find(|n| n["name"] == "roof_cloth").unwrap();
            let mesh = node["mesh"].as_u64().unwrap() as usize;
            let key = &v["meshes"][mesh]["primitives"][0]["targets"][0];
            (mesh, key["POSITION"].as_u64().unwrap() as usize)
        };
        assert!(tried(&|_| ()).is_ok());
        for x in [json!(0), json!(5123), json!(5126), json!(1_000_000_000u64), json!(-1), json!("VEC2")] {
            for at in ["bufferView", "byteOffset", "componentType", "count", "type"] {
                let file = tried(&|v| {
                    let (_, key) = cloth(v);
                    v["accessors"][key][at] = x.clone();
                });
                let same = (at == "byteOffset" && x == json!(0)) || (at == "componentType" && x == json!(5126));
                assert!(file.is_err() || same || at == "bufferView", "{at}: {x}");
            }
        }
        for names in [
            json!(["0.2", "x", "0.4", "0.6", "0.8", "1"]),
            json!(["0.2", "0.1", "0.4", "0.6", "0.8", "1"]),
            json!(["0.1", "0.2", "0.4", "0.6", "0.8", "0.9"]),
            json!(["1"]),
            json!([]),
        ] {
            let file = tried(&|v| {
                let (mesh, _) = cloth(v);
                v["meshes"][mesh]["extras"]["targetNames"] = names.clone();
            });
            let said = file.err().expect("refused").to_string();
            assert!(said.contains("roof_cloth") && said.contains("shape key"), "{names}: {said}");
        }
        // (On a part that no roof moves, joined to the body or not.)
        for name in ["mirror_l", "cabin"] {
            let file = tried(&|v| {
                let of = v["nodes"].as_array().unwrap().iter().find(|n| n["name"] == name).unwrap();
                let mesh = of["mesh"].as_u64().unwrap() as usize;
                let own = v["meshes"][mesh]["primitives"][0]["attributes"].clone();
                let key = json!({"POSITION": own["POSITION"], "NORMAL": own["NORMAL"]});
                for p in v["meshes"][mesh]["primitives"].as_array_mut().unwrap() {
                    p["targets"] = json!([key]);
                }
            });
            let said = file.err().expect("refused").to_string();
            assert!(said.contains(&format!("node \"{name}\" has shape keys")), "{said}");
        }
    }

    /// Data that cannot be read as what it stands for: each its message.
    #[test]
    fn wrong_data_says_what_is_wrong() {
        let kind = VehicleKind::Paciosa;
        let mut s = parked_scene(kind, 0);
        // (Colours on the first mesh, for the cases about them.)
        for p in &mut s.meshes[0].primitives {
            p.col = Some(vec![[1.0; 4]; p.pos.len()]);
        }
        let good = glb::write(&s);
        assert!(read("t.glb", &good, &contract::parked(kind)).is_ok());
        // The accessor of the first mesh's first primitive.
        fn acc<'a>(v: &'a mut Value, what: &str) -> &'a mut Value {
            let p = &v["meshes"][0]["primitives"][0];
            let i = match what {
                "indices" => &p["indices"],
                _ => &p["attributes"][what],
            };
            let i = i.as_u64().unwrap() as usize;
            &mut v["accessors"][i]
        }
        fn view<'a>(v: &'a mut Value, what: &str) -> &'a mut Value {
            let i = acc(v, what)["bufferView"].as_u64().unwrap() as usize;
            &mut v["bufferViews"][i]
        }
        type Edit = fn(&mut Value);
        let cases: [(&str, Edit); 21] = [
            ("its positions overlap (4 bytes apart, 12 long)", |v| {
                view(v, "POSITION")["byteStride"] = json!(4)
            }),
            (
                "its corner colours are Vec2 F32, not Vec3 or Vec4 of U8, U16 or F32",
                |v| acc(v, "COLOR_0")["type"] = json!("VEC2"),
            ),
            (
                "its indices are Scalar F32, not Scalar U8, U16 or U32",
                |v| acc(v, "indices")["componentType"] = json!(5126),
            ),
            ("its positions are Vec3 I16, not Vec3 F32", |v| {
                acc(v, "POSITION")["componentType"] = json!(5122)
            }),
            ("its normals are Vec4 F32, not Vec3 F32", |v| {
                acc(v, "NORMAL")["type"] = json!("VEC4")
            }),
            ("its positions are none", |v| {
                acc(v, "POSITION")["count"] = json!(0)
            }),
            ("its indices are none", |v| {
                acc(v, "indices")["count"] = json!(0)
            }),
            ("its positions are sparse, which is not read", |v| {
                let a = acc(v, "POSITION").as_object_mut().unwrap();
                a.remove("bufferView");
                a.insert("count".into(), json!(4_000_000_000u64));
                a.insert(
                    "sparse".into(),
                    json!({
                        "count": 1,
                        "indices": { "bufferView": 0, "componentType": 5125 },
                        "values": { "bufferView": 0 },
                    }),
                );
            }),
            ("bufferView: Missing data", |v| {
                acc(v, "NORMAL")
                    .as_object_mut()
                    .unwrap()
                    .remove("bufferView");
            }),
            ("bufferView: Missing data", |v| {
                acc(v, "COLOR_0")
                    .as_object_mut()
                    .unwrap()
                    .remove("bufferView");
            }),
            ("bufferView: Missing data", |v| {
                acc(v, "indices")
                    .as_object_mut()
                    .unwrap()
                    .remove("bufferView");
            }),
            (
                "its positions are cut short (4000000000 said to be there)",
                |v| acc(v, "POSITION")["count"] = json!(4_000_000_000u64),
            ),
            (
                "a mesh whose positions, normals and colours are not as many",
                |v| acc(v, "NORMAL")["count"] = json!(3),
            ),
            ("a mesh names data that is not in the file", |v| {
                v["meshes"][0]["primitives"][0]["attributes"]["POSITION"] = json!(5120)
            }),
            ("a mesh whose last triangle is cut short", |v| {
                acc(v, "indices")["count"] = json!(4)
            }),
            ("a triangle on a corner that is not there", |v| {
                for what in ["POSITION", "NORMAL", "COLOR_0"] {
                    acc(v, what)["count"] = json!(3);
                }
            }),
            ("a mesh that is not triangles", |v| {
                v["meshes"][0]["primitives"][0]["mode"] = json!(1)
            }),
            ("a mesh without positions or normals", |v| {
                let a = v["meshes"][0]["primitives"][0]["attributes"].as_object_mut();
                a.unwrap().remove("NORMAL");
            }),
            ("faces without a material", |v| {
                let p = v["meshes"][0]["primitives"][0].as_object_mut();
                p.unwrap().remove("material");
            }),
            ("its data is in another file, \"paciosa.bin\"", |v| {
                v["buffers"][0]["uri"] = json!("paciosa.bin")
            }),
            ("its data is text in the JSON (a data: address)", |v| {
                v["buffers"][0]["uri"] = json!("data:application/octet-stream;base64,AAAA")
            }),
        ];
        for (want, edit) in cases {
            let said = refused(kind, &with_json(&good, edit));
            assert!(said.contains(want), "no '{want}' in: {said}");
        }
        let short = with_json(&good, |v| {
            v["bufferViews"][0]["byteLength"] = json!(99_999_999)
        });
        let said = refused(kind, &short);
        assert!(said.contains("its data is cut short"), "{said}");
        let said = refused(kind, b"solid paciosa");
        assert!(said.contains("not a GLB file that can be read"), "{said}");

        // Many primitives on the same data: the count is bounded, whatever the file's size.
        let many = with_json(&good, |v| {
            let p = v["meshes"][0]["primitives"][0].clone();
            v["meshes"][0]["primitives"] = json!(vec![p; 20_000]);
        });
        let said = refused(kind, &many);
        assert!(
            said.contains("the file has more than 1000000 corners"),
            "{:.300}",
            said
        );

        // Figures that are no numbers.
        type Spoil = fn(&mut glb::Primitive);
        let cases: [(&str, Spoil); 3] = [
            ("some of its positions are not numbers", |p| {
                p.pos[1][2] = f32::NAN
            }),
            ("some of its normals are not numbers", |p| {
                p.nor[0][0] = f32::INFINITY
            }),
            ("some of its corner colours are not numbers", |p| {
                p.col.as_mut().unwrap()[2][1] = f32::NAN
            }),
        ];
        for (want, spoil) in cases {
            let mut s = parked_scene(kind, 0);
            let p = &mut s.meshes[0].primitives[0];
            p.col = Some(vec![[1.0; 4]; p.pos.len()]);
            spoil(p);
            let said = refused(kind, &glb::write(&s));
            assert!(said.contains(want), "no '{want}' in: {said}");
        }
    }

    /// Nodes that do not stand as they must: each its message.
    #[test]
    fn wrong_nodes_say_what_is_wrong() {
        let kind = VehicleKind::Paciosa;
        let good = glb::write(&parked_scene(kind, 0));
        type Edit = fn(&mut Value);
        // (Node 0 is the root, 1 the body, 2 the glass.)
        let cases: [(&str, Edit); 9] = [
            ("node \"body\" is its own parent", |v| {
                v["nodes"][1]["children"] = json!([1])
            }),
            ("node \"glass\" has more than one parent", |v| {
                v["nodes"][1]["children"] = json!([2])
            }),
            ("the root \"paciosa\" has a mesh of its own", |v| {
                v["nodes"][0]["mesh"] = json!(0)
            }),
            (
                "node \"body\" stands beside the root (its parent must be \"paciosa\")",
                |v| {
                    v["nodes"][0]["children"]
                        .as_array_mut()
                        .unwrap()
                        .retain(|c| *c != 1);
                    v["scenes"][0]["nodes"] = json!([0, 1]);
                },
            ),
            ("node \"wheel_rr\" is outside the file's scene", |v| {
                // (0 the root, 1 the body, 2 the glass, then the wheels)
                let below = v["nodes"][0]["children"].as_array_mut().unwrap();
                below.retain(|c| *c != 6);
            }),
            ("node \"paciosa\" is outside the file's scene", |v| {
                v.as_object_mut().unwrap().remove("scenes");
                v.as_object_mut().unwrap().remove("scene");
            }),
            (
                "node \"body\" has a turn that is no turn (a quaternion 2.000 long)",
                |v| v["nodes"][1]["rotation"] = json!([0.0, 0.0, 0.0, 2.0]),
            ),
            (
                "node \"body\" has a matrix that is not a turn, a scale and a move",
                |v| {
                    let n = v["nodes"][1].as_object_mut().unwrap();
                    n.retain(|k, _| !["translation", "rotation", "scale"].contains(&k.as_str()));
                    n.insert(
                        "matrix".into(),
                        json!([1, 0, 0, 0, 0.2, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]),
                    );
                },
            ),
            ("node \"body\" is scaled", |v| {
                let n = v["nodes"][1].as_object_mut().unwrap();
                n.retain(|k, _| !["translation", "rotation", "scale"].contains(&k.as_str()));
                n.insert(
                    "matrix".into(),
                    json!([-1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]),
                );
            }),
        ];
        for (want, edit) in cases {
            let said = refused(kind, &with_json(&good, edit));
            assert!(said.contains(want), "no '{want}' in: {said}");
        }
    }

    /// Nodes that stand turned and moved, their meshes the other way: the same vehicle.
    #[test]
    fn turned_nodes_with_turned_meshes_are_the_same_vehicle() {
        let kind = VehicleKind::Paciosa;
        let made = |s: &glb::Scene| {
            let f = read("t.glb", &glb::write(s), &contract::parked(kind));
            let f = f.unwrap_or_else(|e| panic!("{e}"));
            Parked::new(kind, &f).unwrap_or_else(|e| panic!("{e}"))
        };
        let index = |s: &glb::Scene, n: &str| s.nodes.iter().position(|x| x.name == n).unwrap();
        // Turns a node's mesh and moves it, in the file's axes.
        let carry = |s: &mut glb::Scene, node: usize, q: Quat, t: Vec3| {
            let m = s.nodes[node].mesh.unwrap();
            for p in &mut s.meshes[m].primitives {
                for v in &mut p.pos {
                    *v = (q * Vec3::from(*v) + t).to_array();
                }
                for v in &mut p.nor {
                    *v = (q * Vec3::from(*v)).to_array();
                }
            }
        };
        // (The plain file is the code's vehicle to the bit, `files_are_the_vehicles_...`; the
        // triangles keep their order in the file, so corner is held against corner.)
        let plain = made(&parked_scene(kind, 0)).vehicle(3, true);
        let near = |s: &glb::Scene, what: &str| {
            let vm = made(s).vehicle(3, true);
            for (a, b) in [(&vm.body, &plain.body), (&vm.glass, &plain.glass)] {
                assert_eq!(a.pos.len(), b.pos.len(), "{what}");
                assert_eq!(a.col, b.col, "{what}");
                for i in 0..a.pos.len() {
                    let p = Vec3::from(a.pos[i]).distance(b.pos[i].into());
                    let n = Vec3::from(a.nor[i]).distance(b.nor[i].into());
                    assert!(p < 2e-6 && n < 2e-6, "{what}: {p} {n}");
                }
            }
        };
        // A wheel about its axle (the file's X).
        let mut s = parked_scene(kind, 0);
        let i = index(&s, "wheel_fr");
        let q = Quat::from_rotation_x(0.7);
        carry(&mut s, i, q.inverse(), Vec3::ZERO);
        s.nodes[i].rotation = q.to_array();
        near(&s, "a turned wheel");
        // The glass under the body, the body turned and moved, both meshes brought back.
        let mut s = parked_scene(kind, 0);
        let (body, glass) = (index(&s, "body"), index(&s, "glass"));
        let (q, t) = (
            Quat::from_euler(EulerRot::YXZ, 0.4, -0.2, 0.9),
            Vec3::new(0.3, -0.5, 0.8),
        );
        s.nodes[body].rotation = q.to_array();
        s.nodes[body].translation = t.to_array();
        s.nodes[glass].parent = Some(body);
        for i in [body, glass] {
            carry(&mut s, i, q.inverse(), q.inverse() * -t);
        }
        near(&s, "a part under a turned and moved one");
    }

    /// The folder: the kinds that have a file, how `vehicles` takes them, and what is said of
    /// a wrong file, a wrong name or none.
    #[test]
    fn a_folder_of_models() {
        let dir = std::env::temp_dir().join(format!("7m-models-{}", std::process::id()));
        let parked = dir.join("parked");
        let none = load(&dir).err().unwrap();
        assert!(none.contains("no model in"), "{none}");
        std::fs::create_dir_all(&parked).unwrap();
        // (A van a little higher than the code's, to be told from it.)
        let mut bus = parked_scene(VehicleKind::Bus, 1);
        bus.nodes[0].translation[1] = 0.004;
        let bus = glb::write(&bus);
        std::fs::write(parked.join("bus.glb"), &bus).unwrap();
        std::fs::write(parked.join("notes.txt"), "not a model").unwrap();
        let got = load(&dir).unwrap();
        for wheels in [true, false] {
            let with = |kind| vehicles::assemble_with(Some(&got), kind, 4, wheels);
            let code = |kind| vehicles::assemble_with(None, kind, 4, wheels);
            let (a, b) = (with(VehicleKind::Bus), code(VehicleKind::Bus));
            assert_eq!(a.wheels, wheels);
            assert_eq!(a.body.pos.len(), b.body.pos.len());
            let low = |vm: &VehicleMesh| vm.body.pos.iter().fold(9.0f32, |l, p| l.min(p[1]));
            assert!((low(&a) - low(&b) - 0.004).abs() < 1e-6, "the file's");
            let kind = VehicleKind::Paciosa;
            assert!(
                with(kind).body.pos == code(kind).body.pos,
                "no file: built in code"
            );
        }
        let says = |file: &Path, want: &[&str]| {
            let wrong = load(&dir).err().unwrap();
            for w in want {
                assert!(wrong.contains(w), "no '{w}' in: {wrong}");
            }
            assert!(wrong.contains(&file.display().to_string()), "{wrong}");
            if file.is_dir() {
                std::fs::remove_dir(file).unwrap();
            } else {
                std::fs::remove_file(file).unwrap();
            }
        };
        let put = |file: &Path| std::fs::write(file, &bus).unwrap();
        let file = parked.join("paciosa.glb");
        put(&file);
        says(&file, &["no node \"paciosa\""]);
        for name in ["salon.glb", "Codamozza.glb", "piera.GLB"] {
            let file = parked.join(name);
            put(&file);
            says(&file, &["not a name of a model here"]);
        }
        let file = dir.join("paciosa.glb");
        put(&file);
        says(&file, &["models are read from"]);
        // (A folder of that name, and on Unix a link to nothing: files that cannot be read.)
        let file = parked.join("paciosa.glb");
        std::fs::create_dir(&file).unwrap();
        says(&file, &["cannot be read"]);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("gone.glb"), &file).unwrap();
            says(&file, &["cannot be read"]);
        }
        assert!(load(&dir).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(in_use().is_none(), "tests build in code");
    }

    fn cars_lock() -> std::sync::RwLockWriteGuard<'static, ()> {
        crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// The kinds that are a car, with it.
    fn tied() -> impl Iterator<Item = (VehicleKind, CarKind)> {
        VehicleKind::ALL
            .into_iter()
            .filter_map(|k| Some((k, k.car()?)))
    }

    fn node<'a>(s: &'a mut glb::Scene, name: &str) -> &'a mut glb::Node {
        s.nodes.iter_mut().find(|n| n.name == name).unwrap()
    }

    /// A closed box, its faces outwards: corners and normals.
    pub(crate) fn a_box(lo: [f32; 3], hi: [f32; 3]) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let (mut pos, mut nor) = (Vec::new(), Vec::new());
        for k in 0..3 {
            let (i, j) = ((k + 1) % 3, (k + 2) % 3);
            for (end, out) in [(lo, -1.0), (hi, 1.0)] {
                let corner = |a: &[f32; 3], b: &[f32; 3]| {
                    let mut p = [0.0; 3];
                    (p[i], p[j], p[k]) = (a[i], b[j], end[k]);
                    p
                };
                let c = [(lo, lo), (hi, lo), (hi, hi), (lo, hi)].map(|(a, b)| corner(&a, &b));
                let order = if out > 0.0 {
                    [0, 1, 2, 0, 2, 3]
                } else {
                    [0, 2, 1, 0, 3, 2]
                };
                let mut n = [0.0; 3];
                n[k] = out;
                pos.extend(order.map(|x| c[x]));
                nor.extend([n; 6]);
            }
        }
        (pos, nor)
    }

    /// A box in a node's mesh, in the file's axes (left, up, ahead).
    fn add_box(s: &mut glb::Scene, name: &str, lo: [f32; 3], hi: [f32; 3]) {
        let (pos, nor) = a_box(lo, hi);
        let mesh = node(s, name).mesh.unwrap();
        let p = &mut s.meshes[mesh].primitives[0];
        p.pos.extend(pos);
        p.nor.extend(nor);
    }

    /// A box as a part of its own on the body, `name`, in the body's first material.
    fn add_part(s: &mut glb::Scene, name: &str, lo: [f32; 3], hi: [f32; 3]) {
        let (pos, nor) = a_box(lo, hi);
        let body = node(s, "body").mesh.unwrap();
        let material = s.meshes[body].primitives[0].material;
        let mut n = glb::Node::new(name, Some(0));
        n.mesh = Some(s.meshes.len());
        s.nodes.push(n);
        s.meshes.push(glb::Mesh {
            name: name.into(),
            primitives: vec![glb::Primitive {
                material,
                pos,
                nor,
                col: None,
            }],
        });
    }

    fn as_parked(kind: VehicleKind, s: &glb::Scene) -> Result<(Parked, String), ModelError> {
        parked_from(kind, "full.glb", &glb::write(s), true)
    }

    /// A car's full file is the kind it is when parked, in every paint: its body, glass and
    /// wheels, the wheels upright, and nothing else of it.
    #[test]
    fn a_cars_full_file_gives_the_parked_kind() {
        let _lock = cars_lock();
        for (kind, car) in tied() {
            let mut s = driven_scene(car);
            let (p, said) = as_parked(kind, &s).unwrap_or_else(|e| panic!("{e}"));
            println!("{said}");
            assert!(said.contains("without a cabin"), "{said}");
            // The same file cut down to the parked parts, by hand.
            let parts = s.nodes.len();
            s.nodes.retain(|n| {
                n.parent.is_none()
                    || ["body", "glass", "roof_fabric"].contains(&n.name.as_str())
                    || contract::WHEELS.contains(&n.name.as_str())
                    || contract::attachment(&n.name)
            });
            let roof = (kind == VehicleKind::Piera) as usize;
            let on_body = (s.nodes.iter()).filter(|n| contract::attachment(&n.name));
            let own = 7 + roof + on_body.count();
            assert!(s.nodes.len() == own && parts > own, "{kind:?}: {parts}");
            s.nodes[0].name = kind.name().into();
            for w in contract::WHEELS {
                node(&mut s, w).rotation = [0.0, 0.0, 0.0, 1.0];
            }
            let mut six = contract::parked(kind);
            six.may.push("roof_fabric");
            let f = read("cut.glb", &glb::write(&s), &six).unwrap();
            for colour in [0, 7] {
                let paint = PALETTE[colour].1;
                for wheels in [true, false] {
                    let got = p.vehicle(colour, wheels);
                    let mut want = [MeshBuilder::new(), MeshBuilder::new()];
                    // (What stands on the body comes last, as in `Parked::vehicle`.)
                    let (on_body, own): (Vec<_>, Vec<_>) =
                        f.nodes.iter().partition(|n| contract::attachment(&n.name));
                    for n in own.into_iter().chain(on_body) {
                        if !wheels && n.name.starts_with("wheel_") {
                            continue;
                        }
                        let glass = (n.name == "glass") as usize;
                        Painted::new(&n.mesh, &f.materials, n.at)
                            .append_to(&mut want[glass], paint);
                    }
                    // The rim of the glass that stands off the body, after the glass.
                    let mut got = got;
                    let (n, more) = (want[1].pos.len(), got.glass.pos.len());
                    let rim = match kind {
                        // (Six panes of four edges, each 8 to 20 mm off the modelled body.)
                        VehicleKind::Camoscio => 48,
                        _ => 0,
                    };
                    assert_eq!((more - n) / 3, rim, "{kind:?}: the rim");
                    got.glass.pos.truncate(n);
                    got.glass.nor.truncate(n);
                    got.glass.col.truncate(n);
                    // Solid glass, in the colour of the kind built in code.
                    let code = vehicles::build(kind, colour).glass.col[0];
                    assert!(want[1].col.iter().any(|c| *c != code), "{kind:?}: a tint");
                    want[1].col.fill(code);
                    for (a, b) in [(&got.body, &want[0]), (&got.glass, &want[1])] {
                        assert_eq!(a.pos.len(), b.pos.len(), "{kind:?}");
                        assert_eq!(a.col, b.col, "{kind:?}");
                        for i in 0..a.pos.len() {
                            let d = Vec3::from(a.pos[i]).distance(b.pos[i].into());
                            let n = Vec3::from(a.nor[i]).distance(b.nor[i].into());
                            assert!(d < 2e-6 && n < 2e-6, "{kind:?}: {d} {n}");
                        }
                    }
                }
            }
        }
    }

    /// A body and glass in pieces are drawn whole, and a wheel turned with its mesh the other
    /// way is not stood upright.
    #[test]
    fn pieces_and_turned_wheels_of_a_full_file() {
        let _lock = cars_lock();
        let kind = VehicleKind::Paciosa;
        let mut s = driven_scene(CarKind::Paciosa);
        let whole = as_parked(kind, &s).unwrap().0;
        for (name, piece) in [("body", "body_2"), ("glass", "glass_2")] {
            let mut n = glb::Node::new(piece, Some(0));
            n.mesh = node(&mut s, name).mesh;
            s.nodes.push(n);
        }
        let twice = as_parked(kind, &s).unwrap().0;
        assert_eq!(twice.body.pos.len(), 2 * whole.body.pos.len());
        assert_eq!(twice.glass.pos.len(), 2 * whole.glass.pos.len());
        assert_eq!(twice.body.paint.len(), 2 * whole.body.paint.len());

        for (lean, toe, stood) in [(3.0f32, 0.2f32, true), (-3.0, 0.1, true), (8.0, 0.0, false)] {
            let turn =
                Quat::from_rotation_y(toe.to_radians()) * Quat::from_rotation_x(lean.to_radians());
            let at = Transform::from_xyz(1.0, 0.3, 0.7).with_rotation(turn);
            let got = upright(at);
            assert_eq!(got.translation, at.translation);
            let want = if stood { Quat::IDENTITY } else { turn };
            assert_eq!(got.rotation, want, "{lean}");
        }
    }

    /// The wheels of a full file stand where the car's physics has them, not at the parked
    /// kind's old tracks.
    #[test]
    fn wheels_of_a_full_file_are_held_to_the_car() {
        let _lock = cars_lock();
        for (kind, car) in tied() {
            let good = driven_scene(car);
            assert!(as_parked(kind, &good).is_ok());
            let mut s = good;
            node(&mut s, "wheel_rl").translation[0] += 0.02;
            let said = as_parked(kind, &s).err().expect("taken").to_string();
            println!("{said}");
            assert!(said.contains("wheel_rl at z"), "{said}");
            assert!(said.contains("the physics' is"), "{said}");
        }
        // A kind that is parked and not driven has no physics: its own figures hold the wheels. (None of the game's is
        // without a car; a player's folder can be.)
        let kind = VehicleKind::Bus;
        let mut s = driven_scene(CarKind::Berta);
        let as_kind = |s: &glb::Scene| {
            let names: Vec<String> = s.nodes.iter().map(|n| n.name.clone()).collect();
            let c = contract::full(kind, &names).expect("a full file");
            Parked::from_car(kind, &read("full.glb", &glb::write(s), &contract::Contract { any_root: true, ..c }).unwrap(), None)
        };
        as_kind(&s).unwrap_or_else(|e| panic!("{e}"));
        node(&mut s, "wheel_rl").translation[0] += 0.02;
        let said = as_kind(&s).err().expect("taken").to_string();
        assert!(said.contains("wheel_rl at z") && said.contains("the kind's is"), "{said}");
        // An unknown part is refused by its name, and the file's.
        let mut s = driven_scene(CarKind::Berta);
        node(&mut s, "cabin").name = "slot_band".into();
        let said = as_parked(VehicleKind::Bus, &s)
            .err()
            .expect("taken")
            .to_string();
        assert!(
            said.contains("full.glb: unknown node \"slot_band\""),
            "{said}"
        );
    }

    /// Another size and more triangles than the kind's are said with their figures, and the
    /// car is drawn; the same in a parked kind's own file is refused as ever.
    #[test]
    fn size_and_triangles_of_a_full_file_are_warnings() {
        let _lock = cars_lock();
        let kind = VehicleKind::Paciosa;
        let longer = |s: &mut glb::Scene| {
            let mesh = node(s, "body").mesh.unwrap();
            for p in &mut s.meshes[mesh].primitives {
                p.pos.iter_mut().for_each(|v| v[2] *= 1.02);
            }
        };
        let more = |s: &mut glb::Scene| {
            let mesh = node(s, "body").mesh.unwrap();
            let p = &mut s.meshes[mesh].primitives[0];
            (p.pos, p.nor) = (p.pos.repeat(20), p.nor.repeat(20));
        };
        let mut s = driven_scene(CarKind::Paciosa);
        longer(&mut s);
        more(&mut s);
        let (p, said) = as_parked(kind, &s).unwrap_or_else(|e| panic!("{e}"));
        println!("{said}");
        for want in [
            "WARNING: not the size of the kind's figures",
            "length 4.4",
            "(4.340)",
            "the kind's budget is 1500",
        ] {
            assert!(said.contains(want), "no '{want}' in: {said}");
        }
        // The lot's bill, for a model over its budget only.
        let files = Registry {
            parked: vec![(kind, p)],
            ..Default::default()
        };
        let line = lot_said(&files).unwrap();
        println!("{line}");
        assert!(
            line.starts_with("WARNING: the lot's ") && line.contains("18575 more"),
            "{line}"
        );
        let ((cars, now), (_, games)) = (lot_triangles(&files), lot_triangles(own().unwrap()));
        assert!(cars > 40 && now > games + LOT_ROOM);
        let plain = Registry {
            parked: vec![(kind, parked_file(kind, 0))],
            ..Default::default()
        };
        assert_eq!(lot_said(&plain), None);

        let mut s = parked_scene(kind, 0);
        longer(&mut s);
        more(&mut s);
        let said = as_parked(kind, &s).err().expect("taken").to_string();
        assert_eq!(
            said.replace("full.glb", "paciosa.glb"),
            refused(kind, &glb::write(&s))
        );
        assert!(
            said.contains("length 4.4") && said.contains("budget is 1500"),
            "{said}"
        );
    }

    /// A driven car's file with too many triangles is said to have them, and is drawn: la
    /// Scheggia's too, which is no parked kind. Not one within the budget, and not the game's own.
    #[test]
    fn a_heavy_file_of_a_driven_car_is_said() {
        let _lock = cars_lock();
        for kind in [CarKind::Paciosa, CarKind::Scheggia] {
            let mut s = driven_scene(kind);
            let said = |s: &glb::Scene, tried: bool| {
                let made = car_from(kind, "test.glb", &glb::write(s), &[], tried);
                made.unwrap_or_else(|e| panic!("{e}")).1
            };
            let budget = "a driven car's budget is 3000";
            assert!(!said(&s, true).contains(budget), "{kind:?}");
            let mesh = node(&mut s, "body").mesh.unwrap();
            let p = &mut s.meshes[mesh].primitives[0];
            let (first, times) = (p.pos.len() / 3, DRIVEN_BUDGET * 3 / p.pos.len() + 2);
            (p.pos, p.nor) = (p.pos.repeat(times), p.nor.repeat(times));
            let heavy = said(&s, true);
            println!("{heavy}");
            assert!(first * times > DRIVEN_BUDGET, "{kind:?}");
            assert!(
                heavy.contains("WARNING: ") && heavy.contains(budget),
                "{heavy}"
            );
            assert!(!said(&s, false).contains(budget), "{kind:?}");
        }
    }

    /// Door mirrors, on both sides or one, are not the car's width; a side, an arch or a body
    /// 5 cm too wide is.
    #[test]
    fn mirrors_are_not_the_width() {
        let _lock = cars_lock();
        let kind = VehicleKind::Paciosa;
        let said = |mut s: glb::Scene, edit: &dyn Fn(&mut glb::Scene)| {
            edit(&mut s);
            as_parked(kind, &s).unwrap_or_else(|e| panic!("{e}")).1
        };
        // (A file without mirror nodes: hers without its own.)
        let mut bare = driven_scene(CarKind::Paciosa);
        glb::take_out(&mut bare, &|n| n.starts_with("mirror_"));
        let says = |edit: &dyn Fn(&mut glb::Scene)| said(bare.clone(), edit);
        let plain = says(&|_| ());
        assert!(!plain.contains("figures"), "{plain}");
        let mirror = |s: &mut glb::Scene, side: f32| {
            let (a, b) = (0.75 * side, 0.95 * side);
            add_box(s, "body", [a.min(b), 0.93, 0.5], [a.max(b), 1.05, 0.6]);
        };
        for sides in [&[1.0][..], &[1.0, -1.0]] {
            let said = says(&|s| sides.iter().for_each(|k| mirror(s, *k)));
            assert!(
                !said.contains("figures") && !said.contains("middle"),
                "{said}"
            );
        }
        // (A strip along the doors, a low box, the whole body.)
        for (what, lo, hi, width) in [
            ("a side", [-0.875, 0.93, -0.5], [0.875, 1.0, 0.5], "1.750"),
            ("a low piece", [-0.875, 0.4, 0.5], [-0.8, 0.5, 0.6], "1.7"),
        ] {
            let said = says(&|s| add_box(s, "body", lo, hi));
            println!("{what}: {said}");
            let want = format!("width without door mirrors {width}");
            assert!(said.contains(&want) && said.contains("(1.700)"), "{said}");
        }
        let said = says(&|s| {
            mirror(s, 1.0);
            let mesh = node(s, "body").mesh.unwrap();
            for p in &mut s.meshes[mesh].primitives {
                p.pos.iter_mut().for_each(|v| v[0] *= 1.75 / 1.70);
            }
        });
        println!("5 cm wider: {said}");
        assert!(said.contains("width without door mirrors 1.75"), "{said}");

        // With a node for them the mirrors are what it says: as far out as it likes, and a
        // small piece high on the body is the body's.
        let own = |edit: &dyn Fn(&mut glb::Scene)| {
            says(&|s| {
                add_part(s, "mirror_l", [-0.98, 0.93, 0.5], [-0.75, 1.05, 0.6]);
                edit(s);
            })
        };
        let wide = own(&|_| ());
        assert!(!wide.contains("figures"), "{wide}");
        let lump = own(&|s| mirror(s, 1.0));
        assert!(lump.contains("width without door mirrors 1.8"), "{lump}");
    }

    fn says(kind: VehicleKind, edit: &dyn Fn(&mut glb::Scene)) -> String {
        let mut s = driven_scene(kind.car().unwrap());
        edit(&mut s);
        as_parked(kind, &s).unwrap_or_else(|e| panic!("{e}")).1
    }

    /// What stands on the body is drawn, in the paint, and is no part of the size, in a kind's
    /// own file and in a car's.
    #[test]
    fn attachments_are_drawn_and_not_measured() {
        let _lock = cars_lock();
        let kind = VehicleKind::Paciosa;
        let far = |s: &mut glb::Scene| {
            // (An aerial of 40 cm on the roof, a rack wider than the car.)
            add_part(s, "aerial", [-0.5, 1.3, -0.5], [-0.49, 1.8, -0.49]);
            add_part(s, "rack_bar", [-1.0, 1.4, -0.3], [1.0, 1.45, -0.2]);
        };
        let mut s = parked_scene(kind, 0);
        let plain = parked_file(kind, 0).triangles();
        far(&mut s);
        let f = read("t.glb", &glb::write(&s), &contract::parked(kind)).unwrap();
        let p = Parked::new(kind, &f).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(p.triangles(), plain + 2 * 12);
        let (all, bare) = (p.vehicle(6, true), p.bare(PALETTE[6].1, true));
        let high = |vm: &VehicleMesh| vm.body.pos.iter().fold(0.0f32, |h, p| h.max(p[1]));
        assert!(high(&all) > 1.79 && high(&bare) < 1.5);
        let said = says(kind, &far);
        assert!(!said.contains("figures"), "{said}");
    }

    /// What a trim adds is drawn with the body and counted, and it is measured with it, in a
    /// kind's own file and in a car's: a strip within the body's outline is the kind's size,
    /// one that stands 20 cm out of each side is not (refused in the kind's own file, said in
    /// a car's).
    #[test]
    fn trim_is_drawn_and_measured() {
        let _lock = cars_lock();
        let kind = VehicleKind::Paciosa;
        let strip = |s: &mut glb::Scene, half: f32| {
            // (The file's X is across the car.)
            add_part(s, "trim_strip", [-half, 0.5, -0.5], [half, 0.55, 0.5]);
        };
        let mut s = parked_scene(kind, 0);
        let plain = parked_file(kind, 0).triangles();
        strip(&mut s, 0.3);
        let f = read("t.glb", &glb::write(&s), &contract::parked(kind)).unwrap();
        let p = Parked::new(kind, &f).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(p.triangles(), plain + 12);
        // Drawn with the body: its mesh has the strip's corners.
        let corners = |p: &Parked| p.vehicle(6, true).body.pos.len();
        assert_eq!(corners(&p), corners(&parked_file(kind, 0)) + 3 * 12);
        let said = says(kind, &|s| strip(s, 0.3));
        assert!(!said.contains("figures"), "{said}");
        let half = vehicle_kinds::spec(kind).width / 2.0 + 0.2;
        let mut s = parked_scene(kind, 0);
        strip(&mut s, half);
        let f = read("t.glb", &glb::write(&s), &contract::parked(kind)).unwrap();
        let said = Parked::new(kind, &f).err().expect("taken").to_string();
        assert!(said.contains("width"), "{said}");
        let said = says(kind, &|s| strip(s, half));
        assert!(
            said.contains("not the size of the kind's figures"),
            "{said}"
        );
    }

    /// A full file in `parked/` is not asked for the cloth roof, and says that the car then
    /// stands open.
    #[test]
    fn an_open_roof_is_said() {
        let _lock = cars_lock();
        let kind = VehicleKind::Piera;
        let line = "no node \"roof_fabric\" in the file";
        assert!(!says(kind, &|_| ()).contains(line));
        let said = says(kind, &|s| s.nodes.retain(|n| n.name != "roof_fabric"));
        assert!(said.contains(line), "{said}");
    }

    /// The step between a sheet of glass and the opening under it: what the sun sees of the
    /// windows from the side is closed by the rim, facing out, and glass on the body has none.
    #[test]
    fn a_rim_where_glass_stands_off() {
        // A square of glass facing up, 1 cm over the body.
        let square = |y: f32| {
            let [a, b, c, d] = [[0.0, y, 0.0], [0.0, y, 1.0], [1.0, y, 1.0], [1.0, y, 0.0]];
            vec![a, b, c, a, c, d]
        };
        let glass = |y: f32| Painted {
            pos: square(y),
            nor: vec![[0.0, 1.0, 0.0]; 6],
            col: vec![[1.0; 4]; 6],
            paint: Vec::new(),
            shapes: Vec::new(),
        };
        let r = rim(&glass(0.51), &square(0.5));
        assert_eq!(r.pos.len(), 3 * 8);
        for t in 0..8 {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(r.pos[3 * t + k]));
            let (n, middle) = ((b - a).cross(c - a), (a + b + c) / 3.0);
            let out = middle - Vec3::new(0.5, middle.y, 0.5);
            assert!(n.dot(out) > 0.0 && n.normalize().dot(r.nor[3 * t].into()) > 0.999);
            assert!([a, b, c].iter().all(|p| (0.489..0.511).contains(&p.y)));
        }
        assert!(rim(&glass(0.5), &square(0.5)).pos.is_empty());
        let (pos, nor) = a_box([0.0; 3], [1.0, 0.004, 1.0]);
        let solid = Painted {
            col: vec![[1.0; 4]; pos.len()],
            pos,
            nor,
            paint: Vec::new(),
            shapes: Vec::new(),
        };
        assert!(rim(&solid, &[]).pos.is_empty(), "a closed pane");
        // Two sheets back to back, 5 mm apart and with the same corners: the rim of the outer
        // one, into the car, which goes on 1 m down.
        let car = [square(0.5), square(-0.5)].concat();
        let one = rim(&glass(0.51), &car).pos;
        assert_eq!(one.len(), 3 * 8);
        for apart in [0.005, 0.0] {
            let mut two = glass(0.51);
            for t in glass(0.51 - apart).pos.chunks(3) {
                two.pos.extend([t[0], t[2], t[1]]);
            }
            two.nor.extend([[0.0, -1.0, 0.0]; 6]);
            two.col.extend([[1.0; 4]; 6]);
            assert_eq!(rim(&two, &car).pos, one, "{apart} m apart");
        }
    }

    /// A kind's own file with mirror nodes: all of its body is its width, the part above the
    /// height that leaves out the mirrors of a body that has them too.
    #[test]
    fn with_mirror_nodes_all_the_body_is_the_width() {
        for (kind, y) in [(VehicleKind::Camoscio, 1.0), (VehicleKind::Peperina, 0.95)] {
            let mut s = parked_scene(kind, 0);
            let made = |s: &glb::Scene| {
                read("test.glb", &glb::write(s), &contract::parked(kind))
                    .and_then(|f| Parked::new(kind, &f))
            };
            assert!(s.nodes.iter().any(|n| n.name == "mirror_l"), "{kind:?}");
            made(&s).unwrap_or_else(|e| panic!("{e}"));
            let side = kind.dims().z / 2.0 + 0.05;
            // (glTF's axes: the car's width is X.)
            add_box(&mut s, "body", [-side, y, -0.2], [side, y + 0.05, 0.2]);
            let e = made(&s).err().expect("10 cm too wide").to_string();
            assert!(e.contains(&format!("width {:.3}", 2.0 * side)), "{e}");
        }
    }

    /// Only the width leaves the mirrors out: a small piece on the roof is the car's height,
    /// one on the nose its length.
    #[test]
    fn a_small_piece_counts_in_height_and_length() {
        let _lock = cars_lock();
        for (what, lo, hi, want) in [
            (
                "on the roof",
                [-0.1, 1.3, 0.0],
                [0.1, 1.5, 0.1],
                "height 1.50",
            ),
            ("ahead", [-0.1, 0.9, 2.2], [0.1, 1.0, 2.4], "length 4.5"),
        ] {
            let mut s = driven_scene(CarKind::Paciosa);
            add_box(&mut s, "body", lo, hi);
            let (_, said) = as_parked(VehicleKind::Paciosa, &s).unwrap_or_else(|e| panic!("{e}"));
            assert!(said.contains(want), "{what}: {said}");
        }
    }

    /// A full file in `parked/` has its faces checked as the driven car's.
    #[test]
    fn glass_in_the_body_of_a_full_file_is_refused() {
        let _lock = cars_lock();
        let refused = |edit: &dyn Fn(&mut glb::Scene)| {
            let mut s = driven_scene(CarKind::Berta);
            edit(&mut s);
            let e = as_parked(VehicleKind::Bus, &s).err().expect("taken");
            e.to_string()
        };
        let said = refused(&|s| {
            let (body, glass) = (
                node(s, "body").mesh.unwrap(),
                node(s, "glass").mesh.unwrap(),
            );
            let pane = s.meshes[glass].primitives[0].material;
            s.meshes[body].primitives[0].material = pane;
        });
        assert!(
            said.contains("full.glb") && said.contains("node \"body\" has faces of glass"),
            "{said}"
        );
        let said = refused(&|s| {
            let body = node(s, "body").mesh.unwrap();
            let m = s.meshes[body].primitives[0].material;
            s.materials[m].colour[3] = 0.5;
        });
        assert!(
            said.contains("node \"body\" has see-through faces"),
            "{said}"
        );
    }

    /// A kind's own file is drawn before its car's.
    #[test]
    fn a_kinds_own_file_wins_over_its_cars() {
        let _lock = cars_lock();
        let dir = std::env::temp_dir().join(format!("7m-one-file-{}", std::process::id()));
        for d in ["parked", "cars"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let berta = glb::write(&driven_scene(CarKind::Berta));
        std::fs::write(dir.join("cars/berta.glb"), &berta).unwrap();
        let bus = |dir: &Path| {
            let got = load(dir).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(got.parked.len(), 1);
            assert!(got.car(CarKind::Berta).is_some());
            vehicles::assemble_with(Some(&got), VehicleKind::Bus, 2, true)
        };
        let code = vehicles::build(VehicleKind::Bus, 2);
        let from_car = bus(&dir);
        assert!(from_car.triangles() != code.triangles());
        // The full file, as the parked one: the same vehicle.
        let own = dir.join("parked/bus.glb");
        std::fs::write(&own, &berta).unwrap();
        same_vehicle(&bus(&dir), &from_car, "the minibus in parked/");
        std::fs::write(&own, glb::write(&parked_scene(VehicleKind::Bus, 0))).unwrap();
        same_vehicle(&bus(&dir), &code, "its own");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The driven cars' side of the folder: a car's file is found by its name, any other name
    /// is refused, and a file with something wrong stops the run beside the good ones.
    #[test]
    fn a_folder_of_cars() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("7m-cars-{}", std::process::id()));
        let cars = dir.join("cars");
        std::fs::create_dir_all(&cars).unwrap();
        let good = glb::write(&driven_scene(CarKind::Paciosa));
        std::fs::write(cars.join("paciosa.glb"), &good).unwrap();
        let got = load(&dir).unwrap();
        for kind in CarKind::ALL {
            assert_eq!(
                got.car(kind).is_some(),
                kind == CarKind::Paciosa,
                "{kind:?}"
            );
        }
        let parked: Vec<_> = got.parked.iter().map(|(k, _)| *k).collect();
        assert_eq!(parked, [VehicleKind::Paciosa], "the same car parked");
        for (name, want) in [
            ("salon.glb", "not a name of a model here"),
            ("Paciosa.glb", "not a name of a model here"),
            // (A good file of another car.)
            ("berta.glb", "no node \"berta\""),
        ] {
            let file = cars.join(name);
            if file.exists() {
                // (A disk that takes both spellings for one file.)
                continue;
            }
            std::fs::write(&file, &good).unwrap();
            let wrong = load(&dir).err().unwrap();
            assert!(wrong.contains(want), "{wrong}");
            assert!(wrong.contains(&file.display().to_string()), "{wrong}");
            assert!(!wrong.contains("cars/paciosa.glb"), "{wrong}");
            std::fs::remove_file(&file).unwrap();
        }
        assert!(load(&dir).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(in_use().is_none(), "tests build in code");
    }
}

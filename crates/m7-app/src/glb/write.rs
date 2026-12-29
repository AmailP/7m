//! Writing models as GLB (glTF 2.0 binary): nodes, triangle meshes with a normal per
//! corner, plain materials and perspective cameras; no images, textures or extensions.
//! For the tests, which write models to read them back; `model_export` describes the cars with it.
//! A [`Scene`] is in glTF's frame already (`axes`).

use super::axes;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// Who wrote a file. (No version: the files in `assets/models` are the same bytes from one
/// release to the next.)
const GENERATOR: &str = "7m";

/// A model in glTF's axes. Meshes, materials, cameras and parents are named by index.
#[derive(Clone, Default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub cameras: Vec<Camera>,
}

#[derive(Clone)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub translation: [f32; 3],
    /// A unit quaternion, x y z w.
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub mesh: Option<usize>,
    pub camera: Option<usize>,
    pub extras: Option<Value>,
}

impl Node {
    /// A node at its parent's origin, holding nothing.
    pub fn new(name: &str, parent: Option<usize>) -> Node {
        Node {
            name: name.to_string(),
            parent,
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            mesh: None,
            camera: None,
            extras: None,
        }
    }
}

#[derive(Clone)]
pub struct Mesh {
    pub name: String,
    pub primitives: Vec<Primitive>,
}

/// Triangles of one material, three corners each (the writer shares equal corners).
#[derive(Clone, Default)]
pub struct Primitive {
    pub material: usize,
    pub pos: Vec<[f32; 3]>,
    pub nor: Vec<[f32; 3]>,
    /// A colour per corner (linear), which the material's colour multiplies.
    pub col: Option<Vec<[f32; 4]>>,
}

#[derive(Clone)]
pub struct Material {
    pub name: String,
    /// Linear, opacity last.
    pub colour: [f32; 4],
    pub roughness: f32,
    pub blend: bool,
    pub double_sided: bool,
    pub extras: Option<Value>,
}

/// A perspective camera, looking along its node's -Z with +Y up.
#[derive(Clone)]
pub struct Camera {
    pub name: String,
    /// Vertical field of view [rad].
    pub yfov: f32,
    pub aspect: f32,
    pub znear: f32,
}

// The format's own numbers (glTF 2.0 specification).
const MAGIC: u32 = 0x4654_6C67;
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;
const FLOAT: u32 = 5126;
const U16: u32 = 5123;
const U32: u32 = 5125;
const VERTICES: u32 = 34962;
const INDICES: u32 = 34963;

/// The binary chunk as it grows, with the views and accessors into it.
#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    /// `data` as one view and one accessor; returns the accessor's index.
    fn add(&mut self, data: &[u8], target: u32, accessor: Value) -> usize {
        // (Every element is 2 or 4 bytes wide and each view starts on a multiple of 4.)
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        self.views.push(json!({
            "buffer": 0,
            "byteOffset": self.bytes.len(),
            "byteLength": data.len(),
            "target": target,
        }));
        self.bytes.extend_from_slice(data);
        let mut accessor = accessor;
        accessor["bufferView"] = json!(self.views.len() - 1);
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn floats<const N: usize>(&mut self, v: &[[f32; N]], bounds: bool) -> usize {
        let data: Vec<u8> = v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
        let mut a = json!({
            "componentType": FLOAT,
            "count": v.len(),
            "type": format!("VEC{N}"),
        });
        if bounds {
            let fold = |f: fn(f32, f32) -> f32, from: f32| -> Vec<f32> {
                (0..N)
                    .map(|k| v.iter().map(|p| p[k]).fold(from, f))
                    .collect()
            };
            a["min"] = json!(fold(f32::min, f32::INFINITY));
            a["max"] = json!(fold(f32::max, f32::NEG_INFINITY));
        }
        self.add(&data, VERTICES, a)
    }

    fn indices(&mut self, idx: &[u32], vertices: usize) -> usize {
        // (The highest value of each width is not an index in glTF.)
        let short = vertices <= u16::MAX as usize;
        let data: Vec<u8> = if short {
            idx.iter().flat_map(|&i| (i as u16).to_le_bytes()).collect()
        } else {
            idx.iter().flat_map(|i| i.to_le_bytes()).collect()
        };
        let a = json!({
            "componentType": if short { U16 } else { U32 },
            "count": idx.len(),
            "type": "SCALAR",
        });
        self.add(&data, INDICES, a)
    }

    fn primitive(&mut self, p: &Primitive) -> Value {
        assert!(
            p.pos.len() == p.nor.len() && p.pos.len().is_multiple_of(3) && !p.pos.is_empty(),
            "a primitive of whole triangles, a normal per corner"
        );
        let mut seen: HashMap<[u32; 10], u32> = HashMap::new();
        let (mut pos, mut nor, mut col) = (Vec::new(), Vec::new(), Vec::new());
        let mut idx = Vec::with_capacity(p.pos.len());
        for i in 0..p.pos.len() {
            let c = p.col.as_ref().map_or([1.0; 4], |c| c[i]);
            let mut key = [0u32; 10];
            for (k, x) in p.pos[i].iter().chain(&p.nor[i]).chain(&c).enumerate() {
                key[k] = x.to_bits();
            }
            idx.push(*seen.entry(key).or_insert_with(|| {
                pos.push(p.pos[i]);
                nor.push(p.nor[i]);
                col.push(c);
                pos.len() as u32 - 1
            }));
        }
        let mut attributes = json!({
            "POSITION": self.floats(&pos, true),
            "NORMAL": self.floats(&nor, false),
        });
        if p.col.is_some() {
            attributes["COLOR_0"] = json!(self.floats(&col, false));
        }
        json!({
            "attributes": attributes,
            "indices": self.indices(&idx, pos.len()),
            "material": p.material,
        })
    }
}

/// The numbers of the JSON in as few digits as give the same f32 back (0.818 for
/// 0.8180000185966492): they were all f32 before JSON made them f64, and are read as f32. An
/// eighth off the JSON of a car.
fn shorten(v: &mut Value) {
    match v {
        Value::Array(list) => list.iter_mut().for_each(shorten),
        Value::Object(map) => map.values_mut().for_each(shorten),
        Value::Number(n) if n.is_f64() => {
            let x = n.as_f64().unwrap_or_default();
            let short = (x as f32).to_string().parse::<f64>().ok();
            // (An f64 of its own, and one that would not come back, stay as they are.)
            let same = |y: &f64| (x as f32) as f64 == x && *y as f32 == x as f32;
            if let Some(y) = short.filter(same) {
                *v = json!(y);
            }
        }
        _ => {}
    }
}

/// The scene as a GLB file's bytes (the same scene, the same bytes).
pub fn write(scene: &Scene) -> Vec<u8> {
    let mut buffer = Buffer::default();
    let meshes: Vec<Value> = scene
        .meshes
        .iter()
        .map(|m| {
            let p: Vec<Value> = m.primitives.iter().map(|p| buffer.primitive(p)).collect();
            json!({ "name": m.name, "primitives": p })
        })
        .collect();
    let materials: Vec<Value> = scene.materials.iter().map(material).collect();
    let cameras: Vec<Value> = scene
        .cameras
        .iter()
        .map(|c| {
            json!({
                "name": c.name,
                "type": "perspective",
                "perspective": { "yfov": c.yfov, "aspectRatio": c.aspect, "znear": c.znear },
            })
        })
        .collect();
    let nodes: Vec<Value> = (0..scene.nodes.len()).map(|i| node(scene, i)).collect();
    let roots: Vec<usize> = children(scene, None);

    buffer
        .bytes
        .resize(buffer.bytes.len().next_multiple_of(4), 0);
    let mut doc = json!({
        "asset": { "version": "2.0", "generator": GENERATOR },
        "scene": 0,
        "scenes": [{ "nodes": roots }],
        "nodes": nodes,
    });
    // (glTF has no empty lists: a list with nothing in it is left out.)
    for (name, list) in [
        ("meshes", meshes),
        ("materials", materials),
        ("cameras", cameras),
        ("accessors", buffer.accessors),
        ("bufferViews", buffer.views),
    ] {
        if !list.is_empty() {
            doc[name] = Value::Array(list);
        }
    }
    if !buffer.bytes.is_empty() {
        doc["buffers"] = json!([{ "byteLength": buffer.bytes.len() }]);
    }
    shorten(&mut doc);
    let mut text = doc.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');

    let mut out = Vec::with_capacity(28 + text.len() + buffer.bytes.len());
    let word = |out: &mut Vec<u8>, w: u32| out.extend_from_slice(&w.to_le_bytes());
    word(&mut out, MAGIC);
    word(&mut out, 2);
    word(&mut out, 0); // (the length, once known)
    word(&mut out, text.len() as u32);
    word(&mut out, CHUNK_JSON);
    out.extend_from_slice(&text);
    if !buffer.bytes.is_empty() {
        word(&mut out, buffer.bytes.len() as u32);
        word(&mut out, CHUNK_BIN);
        out.extend_from_slice(&buffer.bytes);
    }
    let len = out.len() as u32;
    out[8..12].copy_from_slice(&len.to_le_bytes());
    out
}

/// `write` undone, for the tests that start from one of the game's own files: the scene of a
/// GLB with one root, the root first and every node after its parent, its triangles three
/// corners each.
pub(crate) fn read(bytes: &[u8]) -> Scene {
    let g = gltf::Gltf::from_slice(bytes).expect("a valid file");
    let bin = g.blob.clone().unwrap_or_default();
    let data = |e: &gltf::json::Extras| -> Option<Value> {
        e.as_ref()
            .map(|text| serde_json::from_str(text.get()).unwrap())
    };
    let mut out = Scene::default();
    for m in g.materials() {
        let pbr = m.pbr_metallic_roughness();
        out.materials.push(Material {
            name: m.name().unwrap_or_default().into(),
            colour: pbr.base_color_factor(),
            roughness: pbr.roughness_factor(),
            blend: m.alpha_mode() == gltf::material::AlphaMode::Blend,
            double_sided: m.double_sided(),
            extras: data(m.extras()),
        });
    }
    for m in g.meshes() {
        let primitives = m.primitives().map(|p| {
            let r = p.reader(|_| Some(&bin));
            let idx: Vec<usize> = (r.read_indices().unwrap().into_u32())
                .map(|i| i as usize)
                .collect();
            let pos: Vec<[f32; 3]> = r.read_positions().unwrap().collect();
            let nor: Vec<[f32; 3]> = r.read_normals().unwrap().collect();
            let col: Option<Vec<[f32; 4]>> = r.read_colors(0).map(|c| c.into_rgba_f32().collect());
            Primitive {
                material: p.material().index().unwrap(),
                pos: idx.iter().map(|&i| pos[i]).collect(),
                nor: idx.iter().map(|&i| nor[i]).collect(),
                col: col.map(|c| idx.iter().map(|&i| c[i]).collect()),
            }
        });
        out.meshes.push(Mesh {
            name: m.name().unwrap_or_default().into(),
            primitives: primitives.collect(),
        });
    }
    for c in g.cameras() {
        let gltf::camera::Projection::Perspective(p) = c.projection() else {
            panic!("a camera of another kind");
        };
        out.cameras.push(Camera {
            name: c.name().unwrap_or_default().into(),
            yfov: p.yfov(),
            aspect: p.aspect_ratio().unwrap(),
            znear: p.znear(),
        });
    }
    let scene = g.default_scene().expect("a scene");
    let mut next: std::collections::VecDeque<(gltf::Node, Option<usize>)> =
        scene.nodes().map(|n| (n, None)).collect();
    while let Some((n, parent)) = next.pop_front() {
        let mut node = Node::new(n.name().unwrap_or_default(), parent);
        (node.translation, node.rotation, node.scale) = n.transform().decomposed();
        node.mesh = n.mesh().map(|m| m.index());
        node.camera = n.camera().map(|c| c.index());
        node.extras = data(n.extras());
        let at = out.nodes.len();
        out.nodes.push(node);
        next.extend(n.children().map(|c| (c, Some(at))));
    }
    out
}

/// The triangles of the nodes that `which` picks, with their materials, in the game's axes and
/// the model's frame: for tests that measure what a file draws.
pub(crate) fn faces(
    s: &Scene,
    which: &dyn Fn(&str) -> bool,
) -> Vec<(usize, [bevy::math::Vec3; 3])> {
    use bevy::math::{Quat, Vec3};
    let mut out = Vec::new();
    for n in s.nodes.iter().filter(|n| which(&n.name)) {
        let Some(mesh) = n.mesh else { continue };
        assert_eq!(n.parent, Some(0), "{}", n.name);
        let (at, turn) = (Vec3::from(n.translation), Quat::from_array(n.rotation));
        let place = |p: [f32; 3]| Vec3::from(axes::vector_back((at + turn * Vec3::from(p)).into()));
        for p in &s.meshes[mesh].primitives {
            let three = p.pos.chunks(3).map(|t| [t[0], t[1], t[2]].map(place));
            out.extend(three.map(|t| (p.material, t)));
        }
    }
    out
}

/// Take the nodes that `which` picks out of `s`, which have none under them. (A parent is named
/// by its place in the list, which moves.)
pub(crate) fn take_out(s: &mut Scene, which: &dyn Fn(&str) -> bool) {
    let mut left = 0;
    let to: Vec<Option<usize>> = (s.nodes.iter())
        .map(|n| {
            (!which(&n.name)).then(|| {
                left += 1;
                left - 1
            })
        })
        .collect();
    s.nodes.retain(|n| !which(&n.name));
    for n in &mut s.nodes {
        n.parent = n.parent.map(|p| to[p].expect("a parent that stays"));
    }
}

fn material(m: &Material) -> Value {
    let mut o = json!({
        "name": m.name,
        "pbrMetallicRoughness": {
            "baseColorFactor": m.colour,
            "metallicFactor": 0.0,
            "roughnessFactor": m.roughness,
        },
        "alphaMode": if m.blend { "BLEND" } else { "OPAQUE" },
        "doubleSided": m.double_sided,
    });
    if let Some(e) = &m.extras {
        o["extras"] = e.clone();
    }
    o
}

fn children(scene: &Scene, of: Option<usize>) -> Vec<usize> {
    (0..scene.nodes.len())
        .filter(|&i| scene.nodes[i].parent == of)
        .collect()
}

fn node(scene: &Scene, i: usize) -> Value {
    let n = &scene.nodes[i];
    // (-0 written as 0: the same place, easier to read.)
    let plain = |v: &[f32]| -> Value { json!(v.iter().map(|x| x + 0.0).collect::<Vec<f32>>()) };
    let mut o = Map::new();
    o.insert("name".into(), json!(n.name));
    if n.translation != [0.0; 3] {
        o.insert("translation".into(), plain(&n.translation));
    }
    if n.rotation != [0.0, 0.0, 0.0, 1.0] {
        o.insert("rotation".into(), plain(&n.rotation));
    }
    if n.scale != [1.0; 3] {
        o.insert("scale".into(), plain(&n.scale));
    }
    if let Some(m) = n.mesh {
        o.insert("mesh".into(), json!(m));
    }
    if let Some(c) = n.camera {
        o.insert("camera".into(), json!(c));
    }
    if let Some(e) = &n.extras {
        o.insert("extras".into(), e.clone());
    }
    let kids = children(scene, Some(i));
    if !kids.is_empty() {
        o.insert("children".into(), json!(kids));
    }
    Value::Object(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::{Mat3, Quat, Vec3};

    /// Every f32 comes back to the bit from the shorter JSON; whole numbers, and an f64 that is
    /// no f32, are left alone.
    #[test]
    fn short_numbers_are_the_same() {
        let mut bits = 0x9E37_79B9u32;
        for _ in 0..200_000 {
            bits = bits.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = f32::from_bits(bits);
            if !x.is_finite() {
                continue;
            }
            let mut v = json!([x]);
            shorten(&mut v);
            let back: Vec<f32> = serde_json::from_str(&v.to_string()).unwrap();
            assert_eq!(back[0].to_bits(), x.to_bits(), "{x:e} as {v}");
        }
        let mut v = json!({ "a": [0.818f32, 3, 0.1f64] });
        shorten(&mut v);
        assert_eq!(v.to_string(), r#"{"a":[0.818,3,0.1]}"#);
    }

    /// Forward is Z, up is Y and right is -X in glTF; the step is a turn, not a mirror.
    #[test]
    fn unit_vectors_and_handedness() {
        assert_eq!(axes::vector([1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]);
        assert_eq!(axes::vector([0.0, 1.0, 0.0]), [0.0, 1.0, 0.0]);
        assert_eq!(axes::vector([0.0, 0.0, 1.0]), [-1.0, 0.0, 0.0]);
        let m = Mat3::from_cols(
            axes::vector([1.0, 0.0, 0.0]).into(),
            axes::vector([0.0, 1.0, 0.0]).into(),
            axes::vector([0.0, 0.0, 1.0]).into(),
        );
        assert_eq!(m.determinant(), 1.0);
        assert_eq!(
            axes::scale(Vec3::new(1.0, 2.0, 3.0)),
            Vec3::new(3.0, 2.0, 1.0)
        );
    }

    #[test]
    fn there_and_back_is_exact() {
        let v = [
            0.0,
            -0.0,
            1.0,
            -1.0,
            0.1,
            -1.485,
            2.97e-7,
            1234.567,
            f32::MIN_POSITIVE,
        ];
        let bits = |p: [f32; 3]| p.map(f32::to_bits);
        for x in v {
            for y in v {
                for z in v {
                    let p = [x, y, z];
                    assert_eq!(bits(axes::vector_back(axes::vector(p))), bits(p));
                    let q = Quat::from_xyzw(x, y, z, 0.3);
                    assert_eq!(
                        axes::rotation_back(axes::rotation(q))
                            .to_array()
                            .map(f32::to_bits),
                        q.to_array().map(f32::to_bits)
                    );
                }
            }
        }
    }

    /// Turning then converting is converting then turning; a camera converted looks and
    /// stands up the converted way.
    #[test]
    fn rotations_convert_with_their_vectors() {
        let conv = |v: Vec3| Vec3::from(axes::vector(v.into()));
        for q in [
            Quat::IDENTITY,
            Quat::from_rotation_x(0.7),
            Quat::from_rotation_y(-1.9),
            Quat::from_rotation_z(2.6),
            Quat::from_euler(bevy::math::EulerRot::XYZ, 0.4, -1.1, 2.0),
        ] {
            for v in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(0.3, -1.2, 2.5)] {
                let (a, b) = (axes::rotation(q) * conv(v), conv(q * v));
                assert!((a - b).length() < 1e-6, "{q} {v}: {a} {b}");
            }
        }
    }

    fn sample() -> Scene {
        let square = |material, col| Primitive {
            material,
            pos: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 2.0, 0.0],
                [0.0, 0.0, 0.0],
                [1.0, 2.0, 0.0],
                [0.0, 2.0, -0.5],
            ],
            nor: vec![[0.0, 0.0, 1.0]; 6],
            col,
        };
        let plain = |name: &str| Material {
            name: name.into(),
            colour: [0.1, 0.2, 0.3, 1.0],
            roughness: 0.5,
            blend: false,
            double_sided: false,
            extras: None,
        };
        let mut child = Node::new("child", Some(0));
        child.translation = [1.0, 0.0, -2.0];
        child.rotation = Quat::from_rotation_y(0.5).to_array();
        child.mesh = Some(0);
        let mut eye = Node::new("eye", Some(0));
        eye.camera = Some(0);
        let mut root = Node::new("root", None);
        root.extras = Some(json!({ "k": [1.0, 2.0, 3.0] }));
        Scene {
            nodes: vec![root, child, eye],
            meshes: vec![Mesh {
                name: "child".into(),
                primitives: vec![
                    square(0, None),
                    square(
                        1,
                        Some((0..6).map(|k| [k as f32 / 8.0, 0.0, 0.0, 1.0]).collect()),
                    ),
                ],
            }],
            materials: vec![plain("one"), plain("two")],
            cameras: vec![Camera {
                name: "eye".into(),
                yfov: 1.0,
                aspect: 1.5,
                znear: 0.05,
            }],
        }
    }

    /// The file's frame by hand: header, chunk lengths, JSON, every view inside the
    /// binary chunk on a multiple of 4 and every accessor inside its view.
    #[test]
    fn file_is_well_formed() {
        let d = write(&sample());
        let word = |i: usize| u32::from_le_bytes(d[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(&d[0..4], b"glTF");
        assert_eq!((word(4), word(8)), (2, d.len()));
        let json_len = word(12);
        assert_eq!(&d[16..20], b"JSON");
        assert_eq!(json_len % 4, 0);
        let g: Value = serde_json::from_slice(&d[20..20 + json_len]).unwrap();
        let bin = 20 + json_len;
        let bin_len = word(bin);
        assert_eq!(&d[bin + 4..bin + 8], b"BIN\0");
        assert_eq!((bin + 8 + bin_len, bin_len % 4), (d.len(), 0));
        assert_eq!(g["buffers"][0]["byteLength"], bin_len);
        let n = |v: &Value| v.as_u64().unwrap() as usize;
        for a in g["accessors"].as_array().unwrap() {
            let v = &g["bufferViews"][n(&a["bufferView"])];
            let width = match n(&a["componentType"]) {
                5123 => 2,
                _ => 4,
            } * match a["type"].as_str().unwrap() {
                "SCALAR" => 1,
                "VEC3" => 3,
                _ => 4,
            };
            assert_eq!(n(&v["byteOffset"]) % 4, 0);
            assert_eq!(n(&a["count"]) * width, n(&v["byteLength"]));
            assert!(n(&v["byteOffset"]) + n(&v["byteLength"]) <= bin_len);
            let scalar = a["type"] == "SCALAR";
            assert_eq!(n(&v["target"]), if scalar { 34963 } else { 34962 });
        }
        for absent in ["images", "textures", "extensionsUsed"] {
            assert!(g.get(absent).is_none());
        }
        assert_eq!(d, write(&sample()), "the same scene, the same bytes");
    }

    /// Read back by the parser the engine's own loader uses. (`from_slice` also checks the
    /// JSON: the required members are there and every index points at something. It does not
    /// look into the binary chunk; `file_is_well_formed` and the reads below do.)
    #[test]
    fn reads_back() {
        let g = gltf::Gltf::from_slice(&write(&sample())).unwrap();
        let bin = g.blob.clone().unwrap();
        let names: Vec<&str> = g.nodes().map(|n| n.name().unwrap()).collect();
        assert_eq!(names, ["root", "child", "eye"]);
        let root = g.scenes().next().unwrap().nodes().next().unwrap();
        assert_eq!(root.children().count(), 2);
        assert_eq!(
            root.extras().as_ref().unwrap().get(),
            "{\"k\":[1.0,2.0,3.0]}"
        );
        let mesh = g.nodes().nth(1).unwrap().mesh().unwrap();
        let shared: Vec<usize> = mesh
            .primitives()
            .map(|p| {
                let r = p.reader(|_| Some(&bin));
                assert_eq!(r.read_indices().unwrap().into_u32().count(), 6);
                assert_eq!(p.bounding_box().min, [0.0, 0.0, -0.5]);
                assert_eq!(p.bounding_box().max, [1.0, 2.0, 0.0]);
                r.read_positions().unwrap().count()
            })
            .collect();
        // (Two corners of the square are shared; with a colour of their own they are not.)
        assert_eq!(shared, [4, 6]);
        assert!(matches!(
            g.cameras().next().unwrap().projection(),
            gltf::camera::Projection::Perspective(p) if p.yfov() == 1.0 && p.znear() == 0.05
        ));
    }

    /// The tests' reader gives the scene that was written, extras of a material and all.
    #[test]
    fn a_scene_comes_back() {
        let mut s = sample();
        s.materials[1].extras = Some(json!({ "m": 0.5 }));
        s.nodes[2].parent = Some(1);
        let bytes = write(&s);
        let back = read(&bytes);
        assert_eq!(back.nodes[2].parent, Some(1));
        assert_eq!(back.materials[1].extras, s.materials[1].extras);
        assert!(write(&back) == bytes);
    }

    /// Past what 16 bits count, the indices are 32 bits wide.
    #[test]
    fn many_corners_take_wide_indices() {
        let corners = 3 * 22_000;
        let mut s = sample();
        s.meshes[0].primitives = vec![Primitive {
            material: 0,
            pos: (0..corners).map(|i| [i as f32, 0.0, 0.0]).collect(),
            nor: vec![[0.0, 1.0, 0.0]; corners],
            col: None,
        }];
        let g = gltf::Gltf::from_slice(&write(&s)).unwrap();
        let bin = g.blob.clone().unwrap();
        let p = g.meshes().next().unwrap().primitives().next().unwrap();
        assert_eq!(
            p.indices().unwrap().data_type(),
            gltf::accessor::DataType::U32
        );
        let last = p
            .reader(|_| Some(&bin))
            .read_indices()
            .unwrap()
            .into_u32()
            .last();
        assert_eq!(last, Some(corners as u32 - 1));
    }
}

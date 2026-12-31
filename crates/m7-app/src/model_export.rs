//! Car models as scenes to write to GLB files (`glb::write`), for the tests alone: a parked
//! vehicle from its builder (`vehicles::in_code`), a driven car from its file (`model_files`).
//! (What `7m --export-car` and `--export-models` write is the game's own file, `model_files`.)
//!
//! The files are in the model frame: on the ground (y = 0), metres, in glTF's axes. The
//! names of nodes, materials and cameras are a contract with whoever edits the files
//! (`model_contract`), which `models` reads back.

use crate::cars::CarKind;
use crate::glb::{self, axes};
use crate::meshes::MeshBuilder;
use crate::model_contract::{self as contract, WHEELS};
use crate::models::Pieces;
use crate::vehicle_kinds::{self, VehicleKind, PALETTE};
use crate::vehicles;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

/// How the game's material draws a part, beside the colours of its corners.
#[derive(Clone, Copy, Debug)]
struct Surface {
    /// Linear; multiplies the corners' colours.
    base: [f32; 4],
    roughness: f32,
    blend: bool,
    double_sided: bool,
    /// The car's glass.
    glass: bool,
}

/// Triangles as the game's mesh has them, three corners each: game axes, linear colours.
#[derive(Clone, Default)]
struct Soup {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
}

/// One part of a model.
struct Part {
    name: String,
    /// Its place in the model frame (game axes).
    at: Transform,
    soup: Soup,
    surface: Surface,
    /// For each triangle, whether its colour changes with the paint (None: not known; the
    /// colour alone decides, `paint_shade`).
    repainted: Option<Vec<bool>>,
}

/// A model before it is written.
struct Model {
    name: String,
    /// The body colour (sRGB).
    paint: [f32; 4],
    parts: Vec<Part>,
    /// What the game draws and the file does not hold, and what else to say of it.
    notes: Vec<String>,
}

// ---- Colours -----------------------------------------------------------------------------

/// The share of `paint` that `colour` is (both sRGB): the shades of the body colour are the
/// colour times one factor (`vehicles`' `shade`). None: not a shade of it. The tolerance is
/// a hundred times what the way to linear and back loses, and well under the nearest pair
/// of the palette and the fixed colours that only look alike (a white 7 in 10,000 off).
fn paint_shade(colour: [f32; 3], paint: [f32; 4]) -> Option<f32> {
    let p = [paint[0], paint[1], paint[2]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let k = dot(colour, p) / dot(p, p);
    // (Black is no shade of anything.)
    let close = |i: usize| (colour[i] - k * p[i]).abs() <= 2e-5 * k;
    (k > 0.02 && (0..3).all(close)).then_some(k)
}

fn linear(c: [f32; 4]) -> [f32; 4] {
    Color::srgba(c[0], c[1], c[2], c[3])
        .to_linear()
        .to_f32_array()
}

fn srgb(c: [f32; 4]) -> [f32; 4] {
    Color::linear_rgba(c[0], c[1], c[2], c[3])
        .to_srgba()
        .to_f32_array()
}

fn bits<const N: usize>(v: [f32; N]) -> [u32; N] {
    v.map(f32::to_bits)
}

/// `c_RRGGBB`, with the opacity after it when there is one.
fn hex_name(linear: [f32; 4]) -> String {
    let b = srgb(linear).map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
    let mut s = format!("c_{:02X}{:02X}{:02X}", b[0], b[1], b[2]);
    if linear[3] < 1.0 {
        s += &format!("{:02X}", b[3]);
    }
    s
}

/// Names given out once each: a repeat takes `_2`, `_3`, ...
#[derive(Default)]
struct Names(HashSet<String>);

impl Names {
    fn claim(&mut self, want: &str) -> String {
        let name = std::iter::once(want.to_string())
            .chain((2..).map(|n| format!("{want}_{n}")))
            .find(|n| !self.0.contains(n))
            .expect("an endless list of names");
        self.0.insert(name.clone());
        name
    }
}

/// What a material is for, beside its colour.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Role {
    Paint,
    Glass,
    Fixed,
    /// The corners carry the colours.
    Corners,
}

/// From this roughness on a surface is dull (the cabins' black trim, 0.95; the others are
/// 0.6 and under), and its material's name says `_matt`.
const MATT: f32 = 0.9;

/// What the materials of one colour share: the colour's bits, blended, double-sided, role.
type Look = ([u32; 4], bool, bool, Role);

/// The materials of one file: one for each colour, opacity, use and roughness.
#[derive(Default)]
struct Materials {
    list: Vec<glb::Material>,
    /// By look, then by the roughness' bits.
    index: HashMap<Look, Vec<(u32, usize)>>,
    names: Names,
}

impl Materials {
    /// The material of `colour` on surface `s`. Its name is the colour's (`name`), with
    /// `_matt` on a dull surface; a colour that comes again in another roughness, not dull,
    /// takes that in hundredths (`dark`, `dark_r55`).
    fn of(
        &mut self,
        colour: [f32; 4],
        role: Role,
        name: impl Fn() -> String,
        s: &Surface,
    ) -> usize {
        let look = (bits(colour), s.blend, s.double_sided, role);
        let same = self.index.entry(look).or_default();
        if let Some(&(_, i)) = same.iter().find(|(r, _)| *r == s.roughness.to_bits()) {
            return i;
        }
        let mut name = name();
        if s.roughness >= MATT {
            name += contract::MATT_SUFFIX;
        } else if same.iter().any(|(r, _)| f32::from_bits(*r) < MATT) {
            name += &format!("_r{:02}", (s.roughness * 100.0).round() as u32);
        }
        same.push((s.roughness.to_bits(), self.list.len()));
        // (A shade lighter than the paint may pass 1, where glTF's colours end. Its name has
        // the share, which is what the game reads.)
        let colour = match role {
            Role::Paint => colour.map(|x| x.min(1.0)),
            _ => colour,
        };
        self.list.push(glb::Material {
            name: self.names.claim(&name),
            colour,
            roughness: s.roughness,
            blend: s.blend,
            double_sided: s.double_sided,
            extras: None,
        });
        self.list.len() - 1
    }
}

/// The colour a triangle is drawn in, linear (None: its corners differ).
fn triangle_colour(part: &Part, t: usize) -> Option<[f32; 4]> {
    let c = &part.soup.col[3 * t..3 * t + 3];
    let same = bits(c[0]) == bits(c[1]) && bits(c[0]) == bits(c[2]);
    let base = part.surface.base;
    same.then(|| std::array::from_fn(|k| c[0][k] * base[k]))
}

/// The role and name of the material of a part's triangle `t`, drawn in `colour`.
fn material_role(part: &Part, t: usize, colour: [f32; 4], paint: [f32; 4]) -> (Role, String) {
    if part.surface.glass {
        return (Role::Glass, contract::GLASS.into());
    }
    let fixed = vehicles::ROLE_COLOURS
        .iter()
        .find(|(_, c)| bits(linear(*c)) == bits(colour))
        .map(|(n, _)| n.to_string());
    let [r, g, b, a] = srgb(colour);
    let shade = paint_shade([r, g, b], paint).filter(|_| a == 1.0);
    let painted = match &part.repainted {
        Some(changes) => changes[t],
        None => fixed.is_none(),
    };
    match shade {
        Some(k) if painted => {
            // (The code's own share, found again: the one that gives this very colour, or
            // for a shade of a shade, a rounding apart, the shortest that is as near as `k`.)
            let of = |k: f32| linear([paint[0] * k, paint[1] * k, paint[2] * k, 1.0]);
            let near = |x: f32| (x - k).abs() < 1e-6;
            let name = contract::paint_name(k, |x| bits(of(x)) == bits(colour))
                .or_else(|| contract::paint_name(k, near))
                .unwrap_or_else(|| panic!("a share of the paint without a name: {k}"));
            (Role::Paint, name)
        }
        _ => (Role::Fixed, fixed.unwrap_or_else(|| hex_name(colour))),
    }
}

// ---- Model to file -----------------------------------------------------------------------

/// What a file holds, for the line printed for it.
struct Summary {
    nodes: usize,
    materials: usize,
    triangles: usize,
    /// Triangles whose corners differ in colour.
    blended: usize,
    /// Model frame, game axes.
    lo: Vec3,
    hi: Vec3,
}

/// The model in glTF's axes, its colours as materials.
fn scene(model: &Model) -> (glb::Scene, Summary) {
    let mut out = glb::Scene::default();
    let mut names = Names::default();
    let root = glb::Node::new(&names.claim(&model.name), None);
    out.nodes.push(root);
    let mut materials = Materials::default();
    let mut sum = Summary {
        nodes: 0,
        materials: 0,
        triangles: 0,
        blended: 0,
        lo: Vec3::INFINITY,
        hi: Vec3::NEG_INFINITY,
    };
    for part in &model.parts {
        let s = &part.soup;
        let mut prims: Vec<glb::Primitive> = Vec::new();
        for t in 0..s.pos.len() / 3 {
            let colour = triangle_colour(part, t);
            let material = match colour {
                Some(c) => {
                    let (role, name) = material_role(part, t, c, model.paint);
                    materials.of(c, role, || name.clone(), &part.surface)
                }
                None => {
                    sum.blended += 1;
                    let name = || contract::CORNERS.to_string();
                    materials.of(part.surface.base, Role::Corners, name, &part.surface)
                }
            };
            let k = prims
                .iter()
                .position(|p| p.material == material)
                .unwrap_or_else(|| {
                    prims.push(glb::Primitive {
                        material,
                        ..default()
                    });
                    prims.len() - 1
                });
            let p = &mut prims[k];
            let corners = 3 * t..3 * t + 3;
            p.pos
                .extend(s.pos[corners.clone()].iter().map(|&v| axes::vector(v)));
            p.nor
                .extend(s.nor[corners.clone()].iter().map(|&v| axes::vector(v)));
            if colour.is_none() {
                p.col
                    .get_or_insert_default()
                    .extend_from_slice(&s.col[corners]);
            }
        }
        for p in &s.pos {
            let p = part.at.transform_point(Vec3::from(*p));
            sum.lo = sum.lo.min(p);
            sum.hi = sum.hi.max(p);
        }
        sum.triangles += s.pos.len() / 3;
        let name = names.claim(&part.name);
        let mut node = glb::Node::new(&name, Some(0));
        node.translation = axes::vector(part.at.translation.into());
        node.rotation = axes::rotation(part.at.rotation).to_array();
        node.scale = axes::scale(part.at.scale).to_array();
        node.mesh = Some(out.meshes.len());
        out.nodes.push(node);
        out.meshes.push(glb::Mesh {
            name,
            primitives: prims,
        });
    }
    out.materials = materials.list;
    sum.nodes = out.nodes.len();
    sum.materials = out.materials.len();
    (out, sum)
}

// ---- Parked vehicles ---------------------------------------------------------------------

/// A builder's triangles, their colours linear as the game's mesh has them.
fn soup(b: &MeshBuilder) -> Soup {
    Soup {
        pos: b.pos.clone(),
        nor: b.nor.clone(),
        col: b.col.iter().map(|c| linear(*c)).collect(),
    }
}

/// For each triangle of `built` (a model in palette colour `colour`), whether its colour
/// follows the paint: whether it is another in some other palette colour that gives the
/// same shape. None: no other colour gives it.
fn repainted(
    built: &MeshBuilder,
    colour: usize,
    build: impl Fn(usize) -> MeshBuilder,
) -> Option<Vec<bool>> {
    let mut changes: Option<Vec<bool>> = None;
    for other in (0..PALETTE.len()).filter(|&c| c != colour) {
        let b = build(other);
        if b.pos != built.pos {
            continue;
        }
        let v = changes.get_or_insert_with(|| vec![false; built.pos.len() / 3]);
        for (t, x) in v.iter_mut().enumerate() {
            *x |= b.col[3 * t..3 * t + 3] != built.col[3 * t..3 * t + 3];
        }
    }
    changes
}

/// A wheel (`wheel_part`) with the normals it is drawn with: a vehicle's builder may smooth
/// the wheels it has put in the body (the city car's).
fn wheel_as_drawn(whole: &MeshBuilder, wheel: MeshBuilder, centre: Vec3) -> MeshBuilder {
    let placed: Vec<[f32; 3]> = wheel
        .pos
        .iter()
        .map(|p| (Vec3::from(*p) + centre).to_array())
        .collect();
    let at = whole.pos.windows(placed.len()).position(|w| w == placed);
    let Some(at) = at else { return wheel };
    MeshBuilder {
        nor: whole.nor[at..at + placed.len()].to_vec(),
        ..wheel
    }
}

/// A parked vehicle in palette colour `colour`.
fn parked(kind: VehicleKind, colour: usize) -> Model {
    let mut model = parked_whole(kind, colour);
    split(&mut model, &attachments(kind));
    model
}

/// `parked`, what stands on the body still in it.
fn parked_whole(kind: VehicleKind, colour: usize) -> Model {
    let colour = colour % PALETTE.len();
    let paint = PALETTE[colour].1;
    // (As `vehicles::spawn_vehicle` and the scenes' streaming draw them: the glass of a
    // parked vehicle is opaque.)
    let surface = |glass: bool| Surface {
        base: [1.0; 4],
        roughness: if glass { 0.12 } else { 0.5 },
        blend: false,
        double_sided: false,
        glass,
    };
    let part = |name: &str, b: &MeshBuilder, glass, at, repainted| Part {
        name: name.into(),
        at: Transform::from_translation(at),
        soup: soup(b),
        surface: surface(glass),
        repainted,
    };
    let vm = vehicles::build_body(kind, colour);
    let body = repainted(&vm.body, colour, |c| vehicles::build_body(kind, c).body);
    let mut notes = Vec::new();
    if body.is_none() {
        notes.push("no other palette colour gives this shape: paint told by its colour".into());
    }
    let mut parts = vec![
        part("body", &vm.body, false, Vec3::ZERO, body),
        part("glass", &vm.glass, true, Vec3::ZERO, None),
    ];
    let whole = vehicles::build(kind, colour).body;
    for (name, centre) in WHEELS.iter().zip(vehicle_kinds::spec(kind).wheel_centres()) {
        let side = centre.z.signum();
        let wheel = vehicles::wheel_part(kind, paint, side);
        let follows = repainted(&wheel, colour, |c| {
            vehicles::wheel_part(kind, PALETTE[c].1, side)
        });
        let wheel = wheel_as_drawn(&whole, wheel, centre);
        parts.push(part(name, &wheel, false, centre, follows));
    }
    parts.retain(|p| !p.soup.pos.is_empty());
    Model {
        name: kind.name().into(),
        paint,
        parts,
        notes,
    }
}

// ---- What stands on the body -------------------------------------------------------------

/// An attachment (`contract::ATTACHMENTS`) and the box it lies in, in the body's own frame [m].
struct Cut {
    name: &'static str,
    lo: [f32; 3],
    hi: [f32; 3],
}

/// Where a model built in code has its attachments. The builders make them in one mesh with the
/// body, so they are found by a rule: each piece of the body (triangles joined by their corners,
/// `Pieces`) that lies wholly in the box is the attachment's. The boxes are measured on the
/// models, about a centimetre round each part; how much each must find is in the tests. A model
/// that has none of these parts, or has one in one piece with something else, has no row: the van
/// and the sports saloon.
fn attachments(kind: VehicleKind) -> Vec<Cut> {
    let mut out = Vec::new();
    let along = |[x, y, z]: [f32; 3]| [vehicles::fitted_x(kind, x), y, z];
    let mut one = |name, lo: [f32; 3], hi: [f32; 3]| out.push(Cut { name, lo: along(lo), hi: along(hi) });
    // (Given for the right side, z > 0; the left one's is its mirror image.)
    fn pair(
        one: &mut impl FnMut(&'static str, [f32; 3], [f32; 3]),
        [l, r]: [&'static str; 2],
        lo: [f32; 3],
        hi: [f32; 3],
    ) {
        one(l, [lo[0], lo[1], -hi[2]], [hi[0], hi[1], -lo[2]]);
        one(r, lo, hi);
    }
    const MIRRORS: [&str; 2] = ["mirror_l", "mirror_r"];
    const WIPERS: [&str; 2] = ["wiper_l", "wiper_r"];
    match kind {
        VehicleKind::Piera => {
            one("mirror_l", [0.54, 0.90, -0.63], [0.58, 0.97, -0.55]);
            pair(&mut one, WIPERS, [0.65, 0.92, 0.07], [0.745, 1.03, 0.31]);
        }
        VehicleKind::Paciosa => {
            pair(&mut one, MIRRORS, [0.65, 0.88, 0.68], [0.75, 0.96, 0.78]);
        }
        VehicleKind::Codamozza => {
            pair(&mut one, MIRRORS, [0.715, 0.92, 0.55], [0.805, 1.02, 0.63]);
            pair(&mut one, WIPERS, [0.76, 0.90, 0.05], [0.82, 0.965, 0.63]);
            one("wiper_rear", [-1.70, 0.98, -0.35], [-1.67, 1.24, 0.065]);
            one("tailpipe", [-1.705, 0.185, 0.385], [-1.565, 0.255, 0.455]);
        }
        VehicleKind::Camoscio => {
            pair(&mut one, MIRRORS, [0.54, 0.94, 0.615], [0.62, 1.05, 0.815]);
            pair(&mut one, WIPERS, [0.66, 0.965, 0.04], [0.71, 1.02, 0.57]);
            one("wiper_rear", [-1.62, 1.07, 0.005], [-1.435, 1.255, 0.315]);
            one("tailpipe", [-1.69, 0.315, 0.39], [-1.30, 0.395, 0.49]);
        }
        VehicleKind::Peperina => {
            pair(
                &mut one,
                MIRRORS,
                [0.525, 0.835, 0.76],
                [0.615, 0.935, 0.93],
            );
            one("wiper_front", [0.89, 0.855, -0.06], [0.94, 0.885, 0.53]);
            one(
                "wiper_rear",
                [-1.855, 0.935, -0.035],
                [-1.755, 1.085, 0.415],
            );
            one("tailpipe", [-1.935, 0.24, -0.395], [-1.815, 0.31, -0.325]);
        }
        VehicleKind::Bus | VehicleKind::Lepre => {}
        _ => unreachable!("{kind:?} is none of the game's"),
    }
    out
}

impl Part {
    /// The part with those of its triangles that `keep` says.
    fn only(&self, name: &str, keep: impl Fn(usize) -> bool) -> Part {
        let kept: Vec<usize> = (0..self.soup.pos.len() / 3).filter(|&t| keep(t)).collect();
        let corners = || kept.iter().flat_map(|t| 3 * t..3 * t + 3);
        Part {
            name: name.into(),
            at: self.at,
            soup: Soup {
                pos: corners().map(|i| self.soup.pos[i]).collect(),
                nor: corners().map(|i| self.soup.nor[i]).collect(),
                col: corners().map(|i| self.soup.col[i]).collect(),
            },
            surface: self.surface,
            repainted: (self.repainted.as_ref()).map(|v| kept.iter().map(|&t| v[t]).collect()),
        }
    }
}

/// Take the attachments out of the body, each to a part of its own after the others.
fn split(model: &mut Model, cuts: &[Cut]) {
    let Some(b) = model.parts.iter().position(|p| p.name == "body") else {
        return;
    };
    let pieces = Pieces::of(&model.parts[b].soup.pos);
    let mut taken = vec![false; model.parts[b].soup.pos.len() / 3];
    for cut in cuts {
        let inside = pieces.inside(&model.parts[b].soup.pos, cut.lo.into(), cut.hi.into());
        let part = model.parts[b].only(cut.name, |t| inside[t] && !taken[t]);
        if part.soup.pos.is_empty() {
            (model.notes).push(format!("{}: nothing where it should be", cut.name));
            continue;
        }
        taken.iter_mut().zip(inside).for_each(|(t, i)| *t |= i);
        model.parts.push(part);
    }
    model.parts[b] = model.parts[b].only("body", |t| !taken[t]);
}

/// The file's content of a parked kind, for the tests that read it back.
pub(crate) fn parked_scene(kind: VehicleKind, colour: usize) -> glb::Scene {
    scene(&parked(kind, colour)).0
}

/// A driven car's file as a scene that a test may edit.
pub(crate) fn driven_scene(kind: CarKind) -> glb::Scene {
    glb::read(crate::model_files::car(kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A corner to the bit: position, normal, linear colour (game axes, the part's frame).
    type Corner = ([u32; 3], [u32; 3], [u32; 4]);
    type Triangle = [Corner; 3];

    fn triangles(s: &Soup, base: [f32; 4]) -> Vec<Triangle> {
        let col = |i: usize| bits(std::array::from_fn(|k| s.col[i][k] * base[k]));
        let mut v: Vec<Triangle> = (0..s.pos.len())
            .step_by(3)
            .map(|t| std::array::from_fn(|k| (bits(s.pos[t + k]), bits(s.nor[t + k]), col(t + k))))
            .collect();
        v.sort_unstable();
        v
    }

    /// A node read back from a file.
    struct Read {
        name: String,
        at: Transform,
        triangles: Vec<Triangle>,
        materials: Vec<String>,
    }

    /// The file read by the `gltf` crate, axes converted back.
    fn read(bytes: &[u8]) -> (gltf::Gltf, Vec<Read>) {
        let g = gltf::Gltf::from_slice(bytes).expect("a valid file");
        let bin = g.blob.clone().expect("a binary chunk");
        let nodes = g
            .nodes()
            .map(|n| {
                let (t, r, s) = n.transform().decomposed();
                let mut tris = Vec::new();
                let mut materials = Vec::new();
                for p in n.mesh().iter().flat_map(|m| m.primitives()) {
                    let r = p.reader(|_| Some(&bin));
                    let pos: Vec<_> = r.read_positions().unwrap().map(axes::vector_back).collect();
                    let nor: Vec<_> = r.read_normals().unwrap().map(axes::vector_back).collect();
                    let base = p.material().pbr_metallic_roughness().base_color_factor();
                    let col: Option<Vec<_>> = r.read_colors(0).map(|c| c.into_rgba_f32().collect());
                    materials.push(p.material().name().unwrap().to_string());
                    let idx: Vec<u32> = r.read_indices().unwrap().into_u32().collect();
                    assert_eq!(idx.len() % 3, 0);
                    tris.extend(idx.chunks(3).map(|t| -> Triangle {
                        std::array::from_fn(|k| {
                            let i = t[k] as usize;
                            let c = col.as_ref().map_or([1.0; 4], |c| c[i]);
                            let c = std::array::from_fn(|k| c[k] * base[k]);
                            (bits(pos[i]), bits(nor[i]), bits(c))
                        })
                    }));
                }
                tris.sort_unstable();
                Read {
                    name: n.name().unwrap().to_string(),
                    at: Transform {
                        translation: axes::vector_back(t).into(),
                        rotation: axes::rotation_back(Quat::from_array(r)),
                        scale: axes::scale(s.into()),
                    },
                    triangles: tris,
                    materials,
                }
            })
            .collect();
        (g, nodes)
    }

    fn named<'a>(nodes: &'a [Read], name: &str) -> &'a Read {
        nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap_or_else(|| panic!("no node {name}"))
    }

    /// What holds for every file: names given once, one root, the bounds and counts as
    /// said, no image or texture.
    fn check_file(model: &Model) -> Vec<Read> {
        let (s, sum) = scene(model);
        let bytes = glb::write(&s);
        let (g, nodes) = read(&bytes);
        let n = &model.name;
        let unique = |v: Vec<&str>, what: &str| {
            let set: HashSet<&&str> = v.iter().collect();
            assert_eq!(set.len(), v.len(), "{n}: {what} named twice in {v:?}");
        };
        unique(nodes.iter().map(|n| n.name.as_str()).collect(), "nodes");
        unique(
            g.materials().map(|m| m.name().unwrap()).collect(),
            "materials",
        );
        assert_eq!(g.images().count() + g.textures().count(), 0);
        assert_eq!(g.scenes().next().unwrap().nodes().count(), 1);
        assert_eq!(nodes[0].name, *n);
        assert_eq!(nodes[0].at, Transform::IDENTITY);
        assert_eq!(nodes.len(), sum.nodes);
        assert_eq!(
            nodes.iter().map(|n| n.triangles.len()).sum::<usize>(),
            sum.triangles
        );
        for m in g.materials() {
            let (c, name) = (m.pbr_metallic_roughness(), m.name().unwrap());
            let matt = c.roughness_factor() >= MATT;
            assert_eq!(name.contains("_matt"), matt, "{n}: {name}");
            let c = c.base_color_factor();
            assert!(c.iter().all(|x| (0.0..=1.0).contains(x)), "{n}: {c:?}");
        }
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for r in &nodes {
            for c in r.triangles.iter().flatten() {
                let p = r.at.transform_point(c.0.map(f32::from_bits).into());
                (lo, hi) = (lo.min(p), hi.max(p));
            }
        }
        assert!(
            (lo - sum.lo).length() < 1e-5 && (hi - sum.hi).length() < 1e-5,
            "{n}: {lo} {hi}"
        );
        for p in &model.parts {
            // (Glass alone is glass, and vertex colours are where corners differ.)
            let r = nodes.iter().find(|r| r.name == p.name);
            for m in r.iter().flat_map(|r| &r.materials) {
                assert_eq!(
                    m.starts_with("glass"),
                    p.surface.glass,
                    "{n}: {} {m}",
                    p.name
                );
            }
        }
        nodes
    }

    /// Every parked kind: the names of the contract, and the file's triangles put in their
    /// places are the vehicle the game draws, to the bit.
    #[test]
    fn parked_files_hold_the_games_triangles() {
        for kind in VehicleKind::ALL {
            let colour = 0;
            let nodes = check_file(&parked(kind, colour));
            let bytes = || glb::write(&scene(&parked(kind, colour)).0);
            assert!(bytes() == bytes(), "{}: other bytes", kind.name());
            let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
            let want = [
                "body", "glass", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr",
            ];
            assert_eq!(names[1..7], want, "{}", kind.name());
            let more = &names[7..];
            assert!(more.iter().all(|n| contract::attachment(n)), "{more:?}");
            for (n, c) in WHEELS.iter().zip(vehicle_kinds::spec(kind).wheel_centres()) {
                assert_eq!(named(&nodes, n).at.translation, c, "{n}");
            }
            let mut body: Vec<Triangle> = nodes
                .iter()
                .filter(|n| n.name != "glass")
                .flat_map(|n| {
                    n.triangles.iter().map(|t| {
                        t.map(|(p, nor, c)| {
                            let p = Vec3::from(p.map(f32::from_bits)) + n.at.translation;
                            (bits(p.to_array()), nor, c)
                        })
                    })
                })
                .collect();
            // (-0 + 0 is 0: the game's own place for the body adds nothing.)
            let plain = |v: &mut Vec<Triangle>| {
                for c in v.iter_mut().flatten() {
                    c.0 = c.0.map(|b| (f32::from_bits(b) + 0.0).to_bits());
                }
                v.sort_unstable();
            };
            plain(&mut body);
            let vm = vehicles::build(kind, colour);
            let mut game = triangles(&soup(&vm.body), [1.0; 4]);
            plain(&mut game);
            assert!(body == game, "{}: body and wheels differ", kind.name());
            let glass = triangles(&soup(&vm.glass), [1.0; 4]);
            assert!(named(&nodes, "glass").triangles == glass, "{}", kind.name());
            assert!(names.iter().all(|n| !n.contains("part")));
            let paint = nodes
                .iter()
                .flat_map(|n| &n.materials)
                .any(|m| m == "paint");
            assert!(paint, "{}: no paint", kind.name());
        }
    }

    /// For each triangle of `b` (palette colour `colour`), whether its colour is another in
    /// the partner: the palette colour that gives the same shape and changes least (one
    /// that swaps a two-tone livery round changes the fixed colour too). None: no partner.
    fn against_partner(
        b: &MeshBuilder,
        colour: usize,
        build: impl Fn(usize) -> MeshBuilder,
    ) -> Option<Vec<bool>> {
        (0..PALETTE.len())
            .filter(|&o| o != colour)
            .map(build)
            .filter(|o| o.pos == b.pos)
            .map(|o| -> Vec<bool> {
                o.col
                    .chunks(3)
                    .zip(b.col.chunks(3))
                    .map(|(a, b)| a != b)
                    .collect()
            })
            .min_by_key(|v| v.iter().filter(|x| **x).count())
    }

    /// The colours (sRGB) that the rule (`paint_shade`) and the two builds do not agree on:
    /// paint by the rule alone, and by the two builds alone.
    fn disagreements(b: &MeshBuilder, colour: usize, diff: &[bool]) -> [Vec<[f32; 4]>; 2] {
        let s = soup(b);
        let mut out = [Vec::new(), Vec::new()];
        for (t, &d) in diff.iter().enumerate() {
            let [r, g, bl, _] = srgb(s.col[3 * t]);
            let rule = paint_shade([r, g, bl], PALETTE[colour].1).is_some();
            let c = b.col[3 * t];
            if rule != d && !out[d as usize].contains(&c) {
                out[d as usize].push(c);
            }
        }
        out
    }

    /// Paint told by its colour (`paint_shade`) against paint told by building the kind in
    /// two colours: the same triangles, in the colour every kind is exported in by
    /// default. In the others the colour alone can be wrong (the satin black of the trim is
    /// exactly half the anthracite paint): the export asks both, and calls paint only what
    /// is a shade of it and changes with it.
    #[test]
    fn paint_is_what_changes_with_the_paint() {
        let mut alone = Vec::new();
        for kind in VehicleKind::ALL {
            for colour in 0..PALETTE.len() {
                let build = |c: usize| vehicles::build_body(kind, c).body;
                let b = build(colour);
                let n = format!("{} {}", kind.name(), PALETTE[colour].0);
                let Some(diff) = against_partner(&b, colour, build) else {
                    alone.push(n);
                    continue;
                };
                let [rule_only, diff_only] = disagreements(&b, colour, &diff);
                if colour == 0 {
                    assert!(
                        rule_only.is_empty(),
                        "{n}: paint by its colour only: {rule_only:?}"
                    );
                    assert!(
                        diff_only.is_empty(),
                        "{n}: paint by two builds only: {diff_only:?}"
                    );
                }
                let model = parked_whole(kind, colour);
                let body = &model.parts[0];
                for (t, &d) in diff.iter().enumerate() {
                    let c = triangle_colour(body, t).expect("one colour");
                    let shade = paint_shade(srgb(c)[..3].try_into().unwrap(), model.paint);
                    let (role, name) = material_role(body, t, c, model.paint);
                    assert_eq!(role == Role::Paint, d && shade.is_some(), "{n}: {name}");
                }
            }
        }
        // (The city car's variants meet in these two paints only.)
        assert_eq!(alone, ["piera mustard", "piera dark_green"]);
    }

    /// What each model has on its body, in triangles, in every colour: a builder that moves a
    /// mirror out of its box, or puts something else in it, is found here. And the split loses
    /// nothing: the body and the parts taken out of it are the body that was, in their paint.
    #[test]
    fn attachments_of_the_models() {
        let found = |m: &Model| -> String {
            let on = m.parts.iter().filter(|p| contract::attachment(&p.name));
            on.map(|p| format!("{} {}", p.name, p.soup.pos.len() / 3))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let whole = |split: &Model, before: &Model, n: &str| {
            let all = |m: &Model| {
                let on = |p: &&Part| p.name == "body" || contract::attachment(&p.name);
                let mut v: Vec<(Triangle, Option<bool>)> = Vec::new();
                for p in m.parts.iter().filter(on) {
                    for t in 0..p.soup.pos.len() / 3 {
                        let s = p.only("one", |k| k == t).soup;
                        let paint = p.repainted.as_ref().map(|r| r[t]);
                        v.push((triangles(&s, p.surface.base)[0], paint));
                    }
                }
                v.sort_unstable();
                v
            };
            assert!(all(split) == all(before), "{n}: lost in the split");
        };
        for (kind, want) in [
            (VehicleKind::Piera, "mirror_l 12, wiper_l 2, wiper_r 2"),
            (VehicleKind::Bus, ""),
            (VehicleKind::Paciosa, "mirror_l 12, mirror_r 12"),
            (
                VehicleKind::Codamozza,
                "mirror_l 12, mirror_r 12, wiper_l 2, wiper_r 2, wiper_rear 2, tailpipe 12",
            ),
            (VehicleKind::Lepre, ""),
            (
                VehicleKind::Camoscio,
                "mirror_l 14, mirror_r 14, wiper_l 2, wiper_r 2, wiper_rear 2, tailpipe 8",
            ),
            (
                VehicleKind::Peperina,
                "mirror_l 14, mirror_r 14, wiper_front 2, wiper_rear 2, tailpipe 12",
            ),
        ] {
            for colour in 0..PALETTE.len() {
                let m = parked(kind, colour);
                assert_eq!(found(&m), want, "{} {}", kind.name(), PALETTE[colour].0);
            }
            whole(&parked(kind, 0), &parked_whole(kind, 0), kind.name());
        }
    }
}

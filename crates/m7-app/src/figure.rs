//! A figure for a car's seat, read from its file and held to the figure contract
//! (`figure_contract`): its pieces and their joints, its measures, its outfits and what its
//! root says of its limbs; and the rule that seats it on a car's markers (`Figure::posed`).
//! Every figure is read and seated the same way, and nothing here is about one of them, nor
//! about a car: a test reads this file for their names, and for a place or an angle written as
//! a number.
//!
//! The figure stands in its file as it was built, arms down, in the game's axes (ahead, up,
//! right), from its hip point: the trunk's pivot, which a seat's marker gives the place of.
//! Which figure sits on which markers is the car's (`model_car::DrivenCar::seat`), and so is
//! where a hand is while the part it holds turns: the rule for one limb (`LimbRule`) is asked
//! again for each place (`car_view::update_arms`).

use crate::figure_contract::{self as contract, Bend, End, Range, Reference, Side, CONTRACT};
use crate::model_read::{linear, Material, ModelError, ModelFile, Node, Triangles};
use crate::models::Painted;
use bevy::prelude::*;
use serde_json::Value;
use std::collections::BTreeSet;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

/// A piece's size as the contract has it [m].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measures {
    pub length: f32,
    /// The widest and the deepest of its outfits.
    pub width: f32,
    pub depth: f32,
}

/// A piece of the body.
pub struct Part {
    /// Its node's name, side and all.
    pub name: String,
    /// What the contract says of it, and its side.
    pub piece: &'static contract::Piece,
    pub side: Option<Side>,
    /// Its joint, from the hip point.
    pub pivot: Vec3,
    /// Where it ends, from its pivot (`contract::End`). None: a piece that ends in its mesh.
    pub end: Option<Vec3>,
    /// From its pivot, turned as the figure stands.
    pub mesh: Triangles,
    /// (Read by the tests alone, which hold the cars to the figure by them: the game is done with
    /// them when `new` has held them to the contract.)
    #[allow(dead_code)]
    pub measures: Measures,
}

/// A part that some outfit puts on.
pub struct Worn {
    pub name: String,
    /// The piece it moves with (`Part::name`).
    pub follows: String,
    /// From that piece's pivot, turned as the figure stands.
    pub mesh: Triangles,
}

/// What a figure can wear.
#[derive(Clone, Debug, PartialEq)]
pub struct Outfit {
    pub name: String,
    /// The parts it puts on (`Worn::name`). The other outfits' are not drawn.
    pub nodes: Vec<String>,
    /// The pieces of the body it covers, which are not drawn.
    pub hide: Vec<String>,
    /// The colours it gives to the file's materials, by name (linear). The others keep theirs.
    pub colours: Vec<(String, [f32; 4])>,
}

/// Where the end of an idle limb lies.
#[derive(Clone, Debug, PartialEq)]
pub struct Idle {
    /// Which limb (its place in the contract's), and its side.
    pub limb: usize,
    pub side: Side,
    /// The piece it lies on (`Part::name`), and where: from that one's pivot, as the figure
    /// stands.
    pub on: String,
    pub at: Vec3,
}

/// A figure from its file, checked.
pub struct Figure {
    /// The file's name without `.glb`: what a seat's marker calls it.
    pub name: String,
    /// In the contract's order, left before right.
    pub parts: Vec<Part>,
    pub worn: Vec<Worn>,
    /// In name order: the first is worn where nobody says which. None: the body as it is.
    pub outfits: Vec<Outfit>,
    /// The file's, which the meshes name by their place here.
    pub materials: Vec<Material>,
    pub idle: Vec<Idle>,
    /// For each limb of the contract, how far its middle joint is turned outwards [degrees].
    pub out_deg: Vec<f32>,
    /// How far its hands go round with what they hold, each way [degrees].
    pub hands_fixed_deg: f32,
    /// The hip point to the top of what is on the head, the trunk upright [m].
    pub seated_height: f32,
}

// ---- Reading it ------------------------------------------------------------------------------

/// Notes `what` with `x` when that is outside what is `allowed`.
fn hold(bad: &mut Vec<String>, what: &str, x: f32, unit: &str, allowed: Range) {
    if !allowed.holds(x) {
        bad.push(format!(
            "{what} {x:.3} {unit}, the contract allows {allowed:.3}"
        ));
    }
}

/// How far points reach along a direction, from the first to the last.
fn extent(points: &[Vec3], along: Vec3) -> f32 {
    let all = points.iter().map(|p| p.dot(along));
    let (lo, hi) = all.fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), x| {
        (lo.min(x), hi.max(x))
    });
    hi - lo
}

/// A node's mesh as the figure stands, from the point `about` (in the file's frame).
fn standing(n: &Node, about: Vec3) -> Triangles {
    let mut mesh = n.mesh.clone();
    let (turn, by) = (n.at.rotation, n.at.translation - about);
    for p in &mut mesh.pos {
        *p = (turn * Vec3::from(*p) + by).to_array();
    }
    for v in &mut mesh.nor {
        *v = (turn * Vec3::from(*v)).to_array();
    }
    mesh
}

/// A custom property of a node.
fn property<'a>(extras: &'a Option<Value>, name: &str) -> Option<&'a Value> {
    extras.as_ref()?.get(name)
}

/// A number on the root. None: it has none of that name, or not a number, which is noted.
fn number(f: &ModelFile, name: &str, bad: &mut Vec<String>) -> Option<f32> {
    let v = property(&f.extras, name)?;
    let x = v.as_f64().map(|x| x as f32);
    if x.is_none() {
        bad.push(format!("{name} on the root is {v}, not a number"));
    }
    x
}

/// A number the root must have, in degrees, held to what is `allowed`. None: it is not there.
fn degrees(f: &ModelFile, name: &str, allowed: Range, bad: &mut Vec<String>) -> Option<f32> {
    if property(&f.extras, name).is_none() {
        bad.push(format!("no {name} on the root"));
    }
    let x = number(f, name, bad)?;
    hold(bad, &format!("{name} is"), x, "degrees", allowed);
    Some(x)
}

/// The places without faces that a figure's file has, with the sides in their names: each,
/// and whether it must be there.
fn references() -> Vec<(String, String, bool)> {
    let mut all = Vec::new();
    let mut add = |r: Reference, side: Option<Side>, must: bool| {
        all.push((
            contract::sided(r.name, side),
            contract::sided(r.on, side),
            must,
        ));
    };
    for p in CONTRACT.pieces {
        if let End::Reference(name) = p.end {
            for side in p.copies() {
                add(Reference { name, on: p.name }, *side, true);
            }
        }
    }
    for idle in CONTRACT.limbs.iter().filter_map(|l| l.idle) {
        for side in Side::BOTH {
            add(idle, Some(side), true);
        }
    }
    for r in CONTRACT.may {
        add(*r, None, false);
    }
    all
}

/// The pieces of the body that the file has, not measured yet; what is wrong with them goes to
/// `bad`.
fn parts(f: &ModelFile, bad: &mut Vec<String>) -> Vec<Part> {
    let hip = (f.node(CONTRACT.trunk)).map_or(Vec3::ZERO, |n| n.at.translation);
    let mut out = Vec::new();
    for piece in CONTRACT.pieces {
        for &side in piece.copies() {
            let name = contract::sided(piece.name, side);
            let Some(n) = f.node(&name) else {
                bad.push(format!("no node \"{name}\""));
                continue;
            };
            if n.mesh.pos.is_empty() {
                bad.push(format!("node \"{name}\" has no triangles"));
            }
            // (Of a pair that hangs on a pair, each on its own side's.)
            let pair = contract::piece(piece.on).is_some_and(|on| on.sides);
            let on = contract::sided(piece.on, side.filter(|_| pair));
            if n.parent.as_ref().is_some_and(|p| *p != on) {
                bad.push(format!(
                    "node \"{name}\" hangs on \"{}\": its parent is \"{on}\" or the root",
                    n.parent.as_deref().unwrap_or_default()
                ));
            }
            let end = match piece.end {
                End::Joint(next) | End::Reference(next) => f.node(&contract::sided(next, side)),
                End::Mesh => None,
            };
            out.push(Part {
                piece,
                side,
                pivot: n.at.translation - hip,
                end: end.map(|e| e.at.translation - n.at.translation),
                mesh: standing(n, n.at.translation),
                measures: Measures::default(),
                name,
            });
        }
    }
    out
}

/// The nodes that are no piece and no reference: each follows a piece, or is wrong.
fn worn(f: &ModelFile, parts: &[Part], bad: &mut Vec<String>) -> Vec<Worn> {
    let places = references();
    let mut out = Vec::new();
    for n in &f.nodes {
        let name = &n.name;
        let known = |p: &Part| p.name == *name;
        if parts.iter().any(known) || places.iter().any(|(r, _, _)| r == name) {
            continue;
        }
        let Some(follows) = property(&n.extras, contract::FOLLOWS) else {
            bad.push(format!(
                "unknown node \"{name}\": no piece of a figure, and no {} says which it moves \
                 with",
                contract::FOLLOWS
            ));
            continue;
        };
        let to = follows.as_str().unwrap_or_default();
        if !CONTRACT.follows.contains(&to) {
            bad.push(format!(
                "node \"{name}\" follows {follows}: an outfit's part follows one of {}",
                CONTRACT.follows.join(", ")
            ));
            continue;
        }
        if n.mesh.pos.is_empty() {
            bad.push(format!("node \"{name}\" has no triangles"));
            continue;
        }
        // (Without that piece the file is refused for it.)
        let Some(about) = f.node(to) else { continue };
        out.push(Worn {
            name: name.clone(),
            follows: to.into(),
            mesh: standing(n, about.at.translation),
        });
    }
    out
}

/// `RRGGBB` in sRGB, as the materials' names have it: linear.
fn colour(text: &str) -> Option<[f32; 4]> {
    if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok();
    let [r, g, b] = [part(0)?, part(1)?, part(2)?].map(|x| f32::from(x) / f32::from(u8::MAX));
    Some(linear([r, g, b, 1.0]))
}

/// A list of names; an absent one is empty. None: it is something else.
fn names(v: Option<&Value>) -> Option<Vec<String>> {
    let Some(v) = v else { return Some(Vec::new()) };
    let each = v.as_array()?.iter().map(|x| x.as_str().map(String::from));
    each.collect()
}

/// The outfits the root says, in name order: `{NAME: {"nodes": [..], "hide": [..], "colours":
/// {MATERIAL: "RRGGBB"}}}`, as text (which is how Blender keeps such a property) or as it is.
fn outfits(f: &ModelFile, parts: &[Part], worn: &[Worn], bad: &mut Vec<String>) -> Vec<Outfit> {
    let key = contract::OUTFITS;
    let table = match property(&f.extras, key) {
        None => Value::Object(serde_json::Map::new()),
        Some(Value::String(text)) => serde_json::from_str(text).unwrap_or(Value::Null),
        Some(v) => v.clone(),
    };
    let Some(table) = table.as_object() else {
        bad.push(format!("{key} on the root is not a table of outfits"));
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, o) in table {
        let colours: Option<Vec<(&String, &Value)>> = match o.get("colours") {
            None => Some(Vec::new()),
            Some(v) => v.as_object().map(|v| v.iter().collect()),
        };
        let lists = (names(o.get("nodes")), names(o.get("hide")), colours);
        let (true, (Some(nodes), Some(hide), Some(given))) = (o.is_object(), lists) else {
            bad.push(format!(
                "{key}: outfit \"{name}\" is not \"nodes\" and \"hide\", lists of names, and \
                 \"colours\", a table"
            ));
            continue;
        };
        for n in nodes.iter().filter(|n| worn.iter().all(|w| w.name != **n)) {
            bad.push(format!(
                "{key}: outfit \"{name}\" puts on \"{n}\", which is no part of an outfit here"
            ));
        }
        for n in hide.iter().filter(|n| parts.iter().all(|p| p.name != **n)) {
            bad.push(format!(
                "{key}: outfit \"{name}\" hides \"{n}\", which is no piece of the body here"
            ));
        }
        let mut colours = Vec::new();
        for (material, v) in given {
            if f.materials.iter().all(|m| m.name != *material) {
                bad.push(format!(
                    "{key}: outfit \"{name}\" colours \"{material}\", which is no material here"
                ));
            }
            match v.as_str().and_then(colour) {
                Some(c) => colours.push((material.clone(), c)),
                None => bad.push(format!(
                    "{key}: outfit \"{name}\" gives \"{material}\" the colour {v}, not RRGGBB"
                )),
            }
        }
        out.push(Outfit {
            name: name.clone(),
            nodes,
            hide,
            colours,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    for w in worn {
        if out.iter().all(|o| !o.nodes.contains(&w.name)) {
            bad.push(format!(
                "node \"{}\" is in no outfit: nothing draws it",
                w.name
            ));
        }
    }
    out
}

/// What is drawn of a piece in an outfit (None: the body as it is), with what moves with it.
fn drawn<'a>(
    part: &'a Part,
    worn: &'a [Worn],
    outfit: Option<&'a Outfit>,
) -> impl Iterator<Item = &'a Triangles> + 'a {
    let hidden = outfit.is_some_and(|o| o.hide.contains(&part.name));
    let own = (!hidden).then_some(&part.mesh);
    let on = move |w: &&'a Worn| {
        w.follows == part.name && outfit.is_some_and(|o| o.nodes.contains(&w.name))
    };
    own.into_iter()
        .chain(worn.iter().filter(on).map(|w| &w.mesh))
}

/// The corners of these meshes.
fn corners<'a>(meshes: impl Iterator<Item = &'a Triangles>) -> Vec<Vec3> {
    meshes
        .flat_map(|m| m.pos.iter().map(|p| Vec3::from(*p)))
        .collect()
}

/// The outfits to look at one by one: the body as it is when there is none.
fn looks(outfits: &[Outfit]) -> Vec<Option<&Outfit>> {
    match outfits.is_empty() {
        true => vec![None],
        false => outfits.iter().map(Some).collect(),
    }
}

/// A piece's length, the line from its pivot to its end, and across that its side and its front.
/// None: it has no end to measure to.
fn line(part: &Part) -> Option<(f32, [Vec3; 3])> {
    let (length, axis) = match (part.piece.end, part.end) {
        (End::Mesh, _) => (extent(&corners([&part.mesh].into_iter()), Vec3::Y), Vec3::Y),
        (_, Some(end)) => (end.length(), end.normalize_or(Vec3::NEG_Y)),
        (_, None) => return None,
    };
    // (Its side axis is the figure's left made square to the line, as when it is posed.)
    let left = Vec3::NEG_Z;
    let side = (left - axis * left.dot(axis)).normalize_or(Vec3::NEG_Z);
    Some((length, [axis, side, axis.cross(side)]))
}

/// What is wrong with where a piece's mesh lies about its pivot and its end: it starts at the
/// one and stops at the other, about the line between them, and so does what is drawn of it in
/// each outfit, which need not fill that line.
fn misplaced(part: &Part, worn: &[Worn], outfits: &[Outfit]) -> Vec<String> {
    let Some((length, [axis, side, front])) = line(part) else {
        return Vec::new();
    };
    let ends = !matches!(part.piece.end, End::Mesh);
    let (over, aside) = (contract::OVER, contract::ASIDE);
    let reach = |points: &[Vec3], along: Vec3| {
        let all = points.iter().map(|p| p.dot(along));
        all.fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), x| {
            (a.min(x), b.max(x))
        })
    };
    let mut bad = Vec::new();
    let mut held = |what: &str, x: f32, most: f32| {
        // (Written so that a figure that is no number is off too.)
        let near = x.abs() <= most + contract::SLACK;
        let line = format!(
            "{}'s mesh {what} by {:.3} m, the contract allows {most:.3}",
            part.name,
            x.abs()
        );
        if !near && !bad.contains(&line) {
            bad.push(line);
        }
    };
    let (from, to) = reach(&corners([&part.mesh].into_iter()), axis);
    held("starts away from its pivot", from, over);
    if ends {
        held("stops away from its end", to - length, over);
    }
    for look in looks(outfits) {
        let points = corners(drawn(part, worn, look));
        if points.is_empty() {
            continue;
        }
        let (from, to) = reach(&points, axis);
        held("in an outfit runs past its pivot", from.min(0.0), over);
        if ends {
            held(
                "in an outfit runs past its end",
                (to - length).max(0.0),
                over,
            );
        }
        for (what, along) in [("to a side of", side), ("before or behind", front)] {
            let (lo, hi) = reach(&points, along);
            held(
                &format!("has its middle {what} its line"),
                0.5 * (lo + hi),
                aside,
            );
        }
    }
    bad
}

/// A piece's size, across the line from its pivot to its end: the mesh's whole extent with what
/// an outfit puts on it, in the outfit where that is most. None: it has no end to measure to.
fn measure(part: &Part, worn: &[Worn], outfits: &[Outfit]) -> Option<Measures> {
    let (length, [_, side, front]) = line(part)?;
    let (mut width, mut depth) = (0.0f32, 0.0f32);
    for look in looks(outfits) {
        let points = corners(drawn(part, worn, look));
        width = width.max(extent(&points, side));
        depth = depth.max(extent(&points, front));
    }
    Some(Measures {
        length,
        width,
        depth,
    })
}

/// A file's name without its folder and `.glb`.
pub fn stem(file: &str) -> &str {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    match name
        .len()
        .checked_sub(4)
        .and_then(|n| name.split_at_checked(n))
    {
        Some((stem, end)) if end.eq_ignore_ascii_case(".glb") => stem,
        _ => name,
    }
}

impl Figure {
    /// The figure in a file, against the contract; and what to print of it.
    pub fn new(f: &ModelFile) -> Result<(Figure, String), ModelError> {
        let mut bad = Vec::new();
        let mut parts = parts(f, &mut bad);
        for (name, on, must) in references() {
            let Some(n) = f.node(&name) else {
                if must {
                    bad.push(format!(
                        "no node \"{name}\" (a place without faces, under \"{on}\")"
                    ));
                }
                continue;
            };
            if n.parent.as_deref() != Some(on.as_str()) {
                bad.push(format!(
                    "node \"{name}\" hangs on \"{}\": its parent is \"{on}\"",
                    n.parent.as_deref().unwrap_or(CONTRACT.root)
                ));
            }
            if !n.mesh.pos.is_empty() {
                bad.push(format!("node \"{name}\" has faces: it is a place only"));
            }
        }
        let worn = worn(f, &parts, &mut bad);
        let outfits = outfits(f, &parts, &worn, &mut bad);

        // Each piece's measures.
        for p in &mut parts {
            // (Without its end or its faces it is refused already.)
            let Some(m) = measure(p, &worn, &outfits).filter(|_| !p.mesh.pos.is_empty()) else {
                continue;
            };
            p.measures = m;
            let what = format!("{} is", p.name);
            hold(&mut bad, &what, m.length, "m long", p.piece.length);
            hold(&mut bad, &what, m.width, "m wide", p.piece.width);
            hold(&mut bad, &what, m.depth, "m deep", p.piece.depth);
            bad.extend(misplaced(p, &worn, &outfits));
        }
        // (Everything of a figure is drawn solid.)
        let meshes = (parts.iter().map(|p| (&p.name, &p.mesh)))
            .chain(worn.iter().map(|w| (&w.name, &w.mesh)));
        for (name, mesh) in meshes {
            if mesh.col.iter().any(|c| c[3] < contract::SOLID) {
                bad.push(format!(
                    "node \"{name}\" has see-through faces: a figure is drawn solid"
                ));
            }
        }

        // The whole figure's.
        let part = |name: &str, side: Option<Side>| {
            let has = |p: &&Part| p.piece.name == name && p.side == side;
            parts.iter().find(has)
        };
        let mut idle = Vec::new();
        let mut out_deg = Vec::new();
        for (i, l) in CONTRACT.limbs.iter().enumerate() {
            let root = |side| part(l.parts[0], Some(side));
            if let (Some(a), Some(b)) = (root(Side::Left), root(Side::Right)) {
                let what = format!("the {} are", l.joint);
                let apart = a.pivot.distance(b.pivot);
                hold(&mut bad, &what, apart, "m apart", l.apart);
                let off = contract::JOINT_OFF;
                let near = Range {
                    least: -off,
                    most: off,
                };
                let middle = 0.5 * (a.pivot.z + b.pivot.z);
                let what = format!("the middle of the {} is", l.joint);
                hold(&mut bad, &what, middle, "m to the right", near);
                for p in [a, b] {
                    let what = format!("{}'s pivot is", p.name);
                    hold(&mut bad, &what, p.pivot.y, "m over the hip point", l.high);
                    hold(&mut bad, &what, p.pivot.x, "m ahead of the hip point", near);
                }
                // (The game's Z is to the right.)
                if a.pivot.z > b.pivot.z {
                    bad.push(format!(
                        "{} is to the right of {}: left and right are the figure's own",
                        a.name, b.name
                    ));
                }
            }
            out_deg.extend(degrees(f, l.out_deg, CONTRACT.out_deg, &mut bad));
            let Some(r) = l.idle else { continue };
            for side in Side::BOTH {
                let node = f.node(&contract::sided(r.name, Some(side)));
                let on = contract::sided(r.on, Some(side));
                if let (Some(n), Some(under)) = (node, f.node(&on)) {
                    idle.push(Idle {
                        limb: i,
                        side,
                        at: n.at.translation - under.at.translation,
                        on,
                    });
                }
            }
        }
        let (name, range) = (CONTRACT.hands_fixed, CONTRACT.hands_fixed_deg);
        // (Without it the file is refused below.)
        let hands_fixed_deg = degrees(f, name, range, &mut bad).unwrap_or_default();
        let mut seated_height = 0.0f32;
        if let Some(head) = part(CONTRACT.head, None) {
            for look in looks(&outfits) {
                let top = corners(drawn(head, &worn, look));
                let top = top.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
                seated_height = seated_height.max(head.pivot.y + top);
            }
            let (what, range) = ("the seated height is", CONTRACT.seated_height);
            hold(&mut bad, what, seated_height, "m", range);
        }

        if !bad.is_empty() {
            return Err(ModelError {
                file: f.file.clone(),
                problems: bad,
            });
        }
        let made = Figure {
            name: stem(&f.file).into(),
            parts,
            worn,
            outfits,
            materials: f.materials.clone(),
            idle,
            out_deg,
            hands_fixed_deg,
            seated_height,
        };
        let said = made.said();
        Ok((made, said))
    }

    /// Its line at the start.
    fn said(&self) -> String {
        let each = looks(&self.outfits).into_iter().map(|look| {
            let name = look.map_or("no outfit", |o| o.name.as_str());
            format!("{name} {} triangles", self.triangles(look))
        });
        let each: Vec<String> = each.collect();
        let most = looks(&self.outfits)
            .into_iter()
            .map(|o| self.triangles(o))
            .max();
        let heavy = match most {
            Some(n) if n > contract::MANY_TRIANGLES => format!(
                "; WARNING: more than {} triangles, drawn in every car it sits in, which may \
                 cost frame rate",
                contract::MANY_TRIANGLES
            ),
            _ => String::new(),
        };
        format!(
            "{} pieces, seated height {:.3} m, outfits: {}{heavy}",
            self.parts.len(),
            self.seated_height,
            each.join(", ")
        )
    }

    /// The triangles drawn in an outfit of its own.
    pub fn triangles(&self, outfit: Option<&Outfit>) -> usize {
        let all = self.parts.iter().flat_map(|p| drawn(p, &self.worn, outfit));
        all.map(|m| m.material.len()).sum()
    }

    /// Which of its parts is this piece of the body (its name without the side).
    pub fn index(&self, name: &str, side: Option<Side>) -> Option<usize> {
        let is = |p: &Part| p.piece.name == name && p.side == side;
        self.parts.iter().position(is)
    }

    /// The outfit of this name; the first in name order where none is given. None: it has none
    /// of that name, or none at all.
    pub fn outfit(&self, name: Option<&str>) -> Option<&Outfit> {
        match name {
            Some(name) => self.outfits.iter().find(|o| o.name == name),
            None => self.outfits.first(),
        }
    }
}

// ---- Seating it ------------------------------------------------------------------------------

/// How near its full length a limb counts as not reaching, and is drawn straight [m]: the
/// solution's tolerance, a numeric choice. Nearer than this the circle of its middle joint is
/// a few millimetres wide and turns on the last bits of the marker's place.
const REACH: f32 = 1e-4;

/// A figure on a seat's markers, in the frame these are in (the car's: ahead, up, right).
pub struct Posed {
    /// Where each of `Figure::parts` is, from its pivot; what is worn moves with the part it
    /// follows.
    pub at: Vec<Transform>,
    /// Every limb whose end is not on its marker, for the log.
    pub off: Vec<String>,
}

/// What is drawn of a figure in an outfit, that moves with one part of it and has one
/// roughness.
pub struct Dressed {
    /// Its place in `Figure::parts`.
    pub part: usize,
    pub roughness: f32,
    /// From that part's pivot, in the outfit's colours.
    pub mesh: Painted,
}

/// How a part is turned whose end lies along `line` (one long) from its joint: its long axis
/// along the line, its side axis the car's right made square to it.
fn turned(line: Vec3) -> Quat {
    let up = -line;
    // (A limb straight out to a side has no such axis: the car's up then.)
    let right = (Vec3::Z - up * up.z).normalize_or(Vec3::Y);
    Quat::from_mat3(&Mat3::from_cols(up.cross(right), up, right))
}

/// `v` as a direction; a part with no length points down.
fn down(v: Vec3) -> Vec3 {
    v.normalize_or(Vec3::NEG_Y)
}

/// The rule for one limb of a figure: two rigid parts between their root joint and their end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimbRule {
    /// Its parts' lengths, from the trunk outwards.
    long: [f32; 2],
    /// What undoes each part's turn as the figure stands.
    back: [Quat; 2],
    bend: Bend,
    side: Side,
    out_deg: f32,
}

impl LimbRule {
    /// Its two parts, from their pivots, with the root joint at `from` and the end aimed at
    /// `to`; and how far the end stays from there (`middle`).
    pub fn posed(&self, from: Vec3, to: Vec3) -> ([Transform; 2], f32) {
        let (joint, short) = middle((from, to), self.long, self.bend, self.side, self.out_deg);
        let aimed = |part: usize, from: Vec3, to: Vec3| {
            let turn = turned(down(to - from)) * self.back[part];
            Transform::from_translation(from).with_rotation(turn.normalize())
        };
        ([aimed(0, from, joint), aimed(1, joint, to)], short)
    }
}

/// Where the middle joint of a limb goes, whose parts are `long`, from `from` to `to`: on the
/// circle the lengths allow, where that is furthest the way it bends, then turned outwards by
/// `out_deg`. And how far the end stays from `to`: short of it (the limb is straight), or past
/// it (less than nothing: `to` is nearer than the parts can fold).
fn middle(
    (from, to): (Vec3, Vec3),
    long: [f32; 2],
    bend: Bend,
    side: Side,
    out_deg: f32,
) -> (Vec3, f32) {
    let [a, b] = long;
    let way = match bend {
        Bend::Up => Vec3::Y,
        Bend::Down => Vec3::NEG_Y,
    };
    let d = from.distance(to);
    let along = (to - from).normalize_or(way);
    if d >= a + b - REACH {
        return (from + along * a, (d - a - b).max(0.0));
    }
    let foot = ((a * a - b * b + d * d) / (2.0 * d.max(REACH))).clamp(-a, a);
    let height = (a * a - foot * foot).max(0.0).sqrt();
    // (A limb that points straight the way it bends has no such side: it bends ahead.)
    let first = (way - along * way.dot(along)).normalize_or(Vec3::X);
    let across = along.cross(first);
    // (The game's Z is to the right.)
    let outwards = match (across.z < 0.0) == (side == Side::Left) {
        true => across,
        false => -across,
    };
    let out = out_deg.to_radians();
    let joint = from + along * foot + height * (first * out.cos() + outwards * out.sin());
    (joint, (d - (a - b).abs()).min(0.0))
}

impl Figure {
    /// A limb of the contract (its place there) on a side: its parts, by their places in
    /// `parts`, and its rule.
    pub fn limb(&self, limb: usize, side: Side) -> Option<([usize; 2], LimbRule)> {
        let l = &CONTRACT.limbs[limb];
        let [Some(a), Some(b)] = l.parts.map(|name| self.index(name, Some(side))) else {
            return None;
        };
        let ends = [a, b].map(|i| self.parts[i].end.unwrap_or_default());
        let rule = LimbRule {
            long: ends.map(Vec3::length),
            back: ends.map(|end| turned(down(end)).inverse()),
            bend: l.bend,
            side,
            out_deg: self.out_deg[limb],
        };
        Some(([a, b], rule))
    }

    /// The figure with its hip point on `seat`, turned as that; `target` says where a limb of
    /// the contract (its place there) goes on a side, if the car has a marker for it. A limb
    /// without one goes to its idle place, and one without either stays as the figure stands.
    pub fn posed(&self, seat: Transform, target: impl Fn(usize, Side) -> Option<Vec3>) -> Posed {
        let stands = |p: &Part| seat * Transform::from_translation(p.pivot);
        let mut at: Vec<Transform> = self.parts.iter().map(stands).collect();
        let mut off = Vec::new();
        // The head at the trunk's top, level in the car.
        if let Some(head) = self.index(CONTRACT.head, None) {
            at[head].rotation = Quat::IDENTITY;
        }
        // (In the contract's order: what an idle limb lies on is in its place by then.)
        for i in 0..CONTRACT.limbs.len() {
            for side in Side::BOTH {
                let Some(([a, b], rule)) = self.limb(i, side) else {
                    continue;
                };
                let idle = self.idle.iter().find(|r| r.limb == i && r.side == side);
                let idle = idle.and_then(|r| {
                    let on = self.parts.iter().position(|p| p.name == r.on)?;
                    Some(at[on].transform_point(r.at))
                });
                let Some(to) = target(i, side).or(idle) else {
                    continue;
                };
                let ([first, last], short) = rule.posed(at[a].translation, to);
                (at[a], at[b]) = (first, last);
                let what = format!("{} and {}", self.parts[a].name, self.parts[b].name);
                if short > REACH {
                    off.push(format!(
                        "{what} are {short:.3} m too short for their place, and drawn straight"
                    ));
                } else if short < -REACH {
                    off.push(format!(
                        "{what} are {:.3} m too long to fold to their place",
                        -short
                    ));
                }
            }
        }
        Posed { at, off }
    }

    /// What is drawn of it in an outfit (None: the body as it is).
    pub fn dressed(&self, outfit: Option<&Outfit>) -> Vec<Dressed> {
        let mut out: Vec<Dressed> = Vec::new();
        for (part, p) in self.parts.iter().enumerate() {
            for mesh in drawn(p, &self.worn, outfit) {
                let mesh = self.coloured(mesh, outfit);
                let used: BTreeSet<usize> = mesh.material.iter().copied().collect();
                for k in used {
                    let mine = mesh.only(|t| mesh.material[t] == k);
                    let mine = Painted::new(&mine, &self.materials, Transform::IDENTITY);
                    let roughness = self.materials[k].roughness;
                    let same = |d: &&mut Dressed| d.part == part && d.roughness == roughness;
                    if let Some(d) = out.iter_mut().find(same) {
                        d.mesh.join(mine);
                    } else {
                        out.push(Dressed {
                            part,
                            roughness,
                            mesh: mine,
                        });
                    }
                }
            }
        }
        out
    }

    /// A mesh in the colours of an outfit.
    fn coloured(&self, mesh: &Triangles, outfit: Option<&Outfit>) -> Triangles {
        let mut mesh = mesh.clone();
        let given = outfit.map(|o| o.colours.as_slice()).unwrap_or_default();
        for (i, c) in mesh.col.iter_mut().enumerate() {
            let name = &self.materials[mesh.material[i / 3]].name;
            if let Some((_, new)) = given.iter().find(|(n, _)| n == name) {
                let own = mesh.own[i];
                *c = std::array::from_fn(|k| new[k] * own[k]);
            }
        }
        mesh
    }
}

/// The figure in the file `bytes` (named `file` in messages), and what to print of it.
pub fn read(file: &str, bytes: &[u8]) -> Result<(Figure, String), ModelError> {
    Figure::new(&crate::model_read::read(file, bytes, &contract::file())?)
}

// ---- Where the files are ---------------------------------------------------------------------

/// The figures' files in a folder of models: every `.glb` of its `people`, in name order. An
/// empty list if it has no such folder.
#[cfg(not(target_arch = "wasm32"))]
pub fn files(models: &Path) -> Result<Vec<PathBuf>, String> {
    let dir = models.join(contract::FOLDER);
    let names = crate::models::glb_names(&dir)?;
    Ok(names.iter().map(|n| dir.join(n)).collect())
}

/// Those compiled into the game, in name order, read.
#[cfg(test)]
pub(crate) fn in_the_game() -> impl Iterator<Item = (String, &'static [u8])> {
    let name = |n: &str| format!("{}/{}/{n}", crate::models::BUILT_IN, contract::FOLDER);
    (crate::model_files::PEOPLE.into_iter()).map(move |(n, b)| (name(n), b))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::glb;
    use crate::models::tests::a_box;
    use serde_json::json;

    /// A measure of a range.
    pub(crate) type Pick = fn(Range) -> f32;
    pub(crate) const LEAST: Pick = |r| r.least;
    pub(crate) const MOST: Pick = |r| r.most;

    fn rule(name: &str) -> &'static contract::Piece {
        contract::piece(name).unwrap()
    }

    /// A node's place in a scene.
    fn index(s: &glb::Scene, name: &str) -> usize {
        s.nodes.iter().position(|n| n.name == name).unwrap()
    }

    /// A node with a box of the scene's one material, in the file's axes (left, up, ahead).
    fn add(s: &mut glb::Scene, name: &str, at: [f32; 3], lo: [f32; 3], hi: [f32; 3]) {
        let (pos, nor) = a_box(lo, hi);
        let mut n = glb::Node::new(name, Some(0));
        (n.translation, n.mesh) = (at, Some(s.meshes.len()));
        s.nodes.push(n);
        s.meshes.push(glb::Mesh {
            name: name.into(),
            primitives: vec![glb::Primitive {
                material: 0,
                pos,
                nor,
                col: None,
            }],
        });
    }

    /// Where a piece's joint is, in the file's axes.
    fn joint(p: &contract::Piece, side: Option<Side>, pick: Pick) -> [f32; 3] {
        let up = pick(rule(CONTRACT.trunk).length);
        if p.name == CONTRACT.trunk {
            return [0.0; 3];
        }
        if p.name == CONTRACT.head {
            return [0.0, up, 0.0];
        }
        let limb = CONTRACT.limbs.iter().find(|l| l.parts.contains(&p.name));
        let limb = limb.unwrap();
        let out = match side.unwrap() {
            Side::Left => 0.5,
            Side::Right => -0.5,
        };
        let top = pick(limb.high);
        let first = match limb.parts[0] == p.name {
            true => 0.0,
            false => pick(rule(limb.parts[0]).length),
        };
        [out * pick(limb.apart), top - first, 0.0]
    }

    /// A figure made of the contract's table alone, a box for each piece, every measure as
    /// `pick` takes it from its range.
    pub(crate) fn made(pick: Pick) -> glb::Scene {
        let mut s = glb::Scene::default();
        s.materials.push(glb::Material {
            name: "cloth".into(),
            colour: [0.5, 0.5, 0.5, 1.0],
            roughness: 0.7,
            blend: false,
            double_sided: false,
            extras: None,
        });
        let mut root = glb::Node::new(CONTRACT.root, None);
        let mut data = serde_json::Map::new();
        for l in CONTRACT.limbs {
            data.insert(l.out_deg.into(), json!(pick(CONTRACT.out_deg)));
        }
        let fixed = pick(CONTRACT.hands_fixed_deg);
        data.insert(CONTRACT.hands_fixed.into(), json!(fixed));
        root.extras = Some(Value::Object(data));
        s.nodes.push(root);
        for p in CONTRACT.pieces {
            let (w, d) = (0.5 * pick(p.width), 0.5 * pick(p.depth));
            let long = pick(p.length);
            let (low, high) = if p.name == CONTRACT.trunk {
                (0.0, long)
            } else if p.name == CONTRACT.head {
                let top = pick(CONTRACT.seated_height) - pick(rule(CONTRACT.trunk).length);
                (top - long, top)
            } else {
                (-long, 0.0)
            };
            for &side in p.copies() {
                let name = contract::sided(p.name, side);
                let at = joint(p, side, pick);
                add(&mut s, &name, at, [-w, low, -d], [w, high, d]);
            }
        }
        for (name, on, must) in references() {
            if !must {
                continue;
            }
            // (A limb's end at its length; an idle one's half way down what it lies on.)
            let p = (CONTRACT.pieces.iter())
                .find(|p| on.starts_with(p.name))
                .unwrap();
            let ends = matches!(p.end, End::Reference(r) if name.starts_with(r));
            let down = if ends { 1.0 } else { 0.5 };
            let mut n = glb::Node::new(&name, Some(index(&s, &on)));
            n.translation = [0.0, -down * pick(p.length), 0.0];
            s.nodes.push(n);
        }
        s
    }

    pub(crate) fn figure(s: &glb::Scene) -> Result<(Figure, String), ModelError> {
        read("people/made.glb", &glb::write(s))
    }

    fn refused(s: &glb::Scene) -> String {
        let said = figure(s).err().expect("taken").to_string();
        println!("{said}\n");
        assert!(said.starts_with("people/made.glb: "), "{said}");
        said
    }

    /// The figures' files in the repository.
    fn repository() -> Vec<PathBuf> {
        let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
        files(&models).unwrap()
    }

    /// Every figure in the game, whichever they are, keeps to the contract, and the game has
    /// every one of the folder's.
    #[test]
    fn every_figure_keeps_to_the_contract() {
        let mut wrong = Vec::new();
        let mut here = Vec::new();
        for (name, bytes) in in_the_game() {
            match read(&name, bytes) {
                Ok((f, said)) => {
                    println!("{name}: {said}");
                    for p in &f.parts {
                        println!("  {} {:.4?}", p.name, p.measures);
                    }
                    here.push(format!("{}.glb", f.name));
                }
                Err(e) => wrong.push(e.to_string()),
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        let file = |p: &PathBuf| p.file_name().unwrap().to_str().unwrap().to_string();
        let folder: Vec<String> = repository().iter().map(file).collect();
        assert!(!folder.is_empty());
        assert_eq!(here, folder);
        let none = files(&std::env::temp_dir().join("7m-no-such-folder"));
        assert_eq!(none, Ok(Vec::new()));
    }

    /// The smallest figure of the contract and the largest are taken, and measured as they
    /// were made.
    #[test]
    fn the_contracts_extremes_are_figures() {
        for (what, pick) in [("least", LEAST), ("most", MOST)] {
            let (f, said) = figure(&made(pick)).unwrap_or_else(|e| panic!("{what}: {e}"));
            println!("{what}: {said}");
            let near = |a: f32, b: f32, of: &str| {
                assert!((a - b).abs() < contract::SLACK, "{what} {of}: {a}, not {b}");
            };
            let count: usize = CONTRACT.pieces.iter().map(|p| p.copies().len()).sum();
            assert_eq!(f.parts.len(), count);
            for p in &f.parts {
                near(p.measures.length, pick(p.piece.length), &p.name);
                near(p.measures.width, pick(p.piece.width), &p.name);
                near(p.measures.depth, pick(p.piece.depth), &p.name);
                let left = p.side == Some(Side::Left);
                assert!(p.side.is_none() || (p.pivot.z < 0.0) == left, "{}", p.name);
            }
            near(f.seated_height, pick(CONTRACT.seated_height), "seated");
            assert_eq!(f.out_deg.len(), CONTRACT.limbs.len());
            for i in &f.idle {
                let on = f.parts.iter().find(|p| p.name == i.on).unwrap();
                near(i.at.y, -0.5 * on.measures.length, &i.on);
            }
            let idle = CONTRACT.limbs.iter().filter(|l| l.idle.is_some()).count();
            assert_eq!(f.idle.len(), 2 * idle);
            assert!(f.name == "made" && f.outfit(None).is_none());
        }
    }

    /// Each miss is a line of its own, with the piece, the measure and what is allowed.
    #[test]
    fn a_wrong_figure_says_what_is_wrong() {
        // Each limb's first part made too long: its next joint moved away from it.
        for l in CONTRACT.limbs {
            let [first, next] = l.parts;
            let mut s = made(MOST);
            let i = index(&s, &contract::sided(next, Some(Side::Left)));
            // (Not 5 cm: the sum would be half way between two of the millimetres said.)
            s.nodes[i].translation[1] -= 0.0503;
            let said = refused(&s);
            let allowed = rule(first).length;
            let long = allowed.most + 0.0503;
            let want = format!("{first}_l is {long:.3} m long, the contract allows {allowed}");
            assert!(said.contains(&want), "no '{want}' in: {said}");
            assert!(!said.contains(&format!("{first}_r")), "{said}");
        }
        // Every piece and every reference gone in turn.
        let mut all: Vec<String> = references()
            .into_iter()
            .filter_map(|(name, _, must)| must.then_some(name))
            .collect();
        for p in CONTRACT.pieces {
            all.extend(p.copies().iter().map(|side| contract::sided(p.name, *side)));
        }
        for name in all {
            let mut s = made(LEAST);
            let i = index(&s, &name);
            s.nodes[i].name = "Cube.001".into();
            let said = refused(&s);
            assert!(said.contains(&format!("no node \"{name}\"")), "{said}");
            assert!(said.contains("unknown node \"Cube.001\""), "{said}");
        }
        // A piece too wide, and one too deep.
        for (k, how, of) in [(0, "wide", 0), (2, "deep", 1)] {
            let mut s = made(MOST);
            let name = contract::sided(CONTRACT.limbs[0].parts[1], Some(Side::Right));
            let mesh = s.nodes[index(&s, &name)].mesh.unwrap();
            for p in &mut s.meshes[mesh].primitives[0].pos {
                p[k] *= 1.6;
            }
            let piece = rule(CONTRACT.limbs[0].parts[1]);
            let allowed = [piece.width, piece.depth][of];
            let (is, said) = (1.6 * allowed.most, refused(&s));
            let want = format!("{name} is {is:.3} m {how}, the contract allows {allowed}");
            assert!(said.contains(&want), "no '{want}' in: {said}");
        }
        // Left and right changed over.
        let mut s = made(LEAST);
        for n in &mut s.nodes {
            n.translation[0] = -n.translation[0];
        }
        assert!(refused(&s).contains("left and right are the figure's own"));
    }

    /// The root's numbers: how far the joints turn out, and how far the hands go round.
    #[test]
    fn the_roots_numbers() {
        let with = |edit: &dyn Fn(&mut serde_json::Map<String, Value>)| {
            let mut s = made(LEAST);
            edit(s.nodes[0].extras.as_mut().unwrap().as_object_mut().unwrap());
            s
        };
        let limbs = CONTRACT.limbs.iter().map(|l| l.out_deg);
        for name in limbs.chain([CONTRACT.hands_fixed]) {
            let said = refused(&with(&|m| drop(m.remove(name))));
            assert!(said.contains(&format!("no {name} on the root")), "{said}");
            let said = refused(&with(&|m| drop(m.insert(name.into(), json!("far")))));
            assert!(
                said.contains(&format!("{name} on the root is \"far\"")),
                "{said}"
            );
            let said = refused(&with(&|m| drop(m.insert(name.into(), json!(95.0)))));
            let want = format!("{name} is 95.000 degrees, the contract allows");
            assert!(said.contains(&want), "{said}");
        }
        let f = figure(&made(MOST)).unwrap_or_else(|e| panic!("{e}")).0;
        assert_eq!(f.hands_fixed_deg, CONTRACT.hands_fixed_deg.most);
    }

    /// A mesh drawn about another place than its joint, a pair of joints in the wrong place and
    /// see-through faces are refused, each by name; a heavy figure is taken and said.
    #[test]
    fn a_figure_out_of_place_is_refused() {
        let first = CONTRACT.limbs[0].parts[0];
        let left = contract::sided(first, Some(Side::Left));
        let points = |s: &mut glb::Scene, name: &str, how: &dyn Fn(&mut [f32; 3])| {
            let m = s.nodes[index(s, name)].mesh.unwrap();
            for p in s.meshes[m].primitives.iter_mut().flat_map(|p| &mut p.pos) {
                how(p);
            }
        };
        let far = contract::OVER + 0.02;
        type Move = fn(&mut [f32; 3], f32);
        let moves: [(Move, f32, &str); 5] = [
            (|p, d| p[1] -= d, far, "starts away from its pivot"),
            (|p, d| p[1] += d, far, "stops away from its end"),
            (|p, d| p[1] *= d, 12.0, "runs past its end"),
            (|p, d| p[0] += d, 1.0, "to a side of its line"),
            (|p, d| p[2] += d, 1.0, "before or behind its line"),
        ];
        for (how, by, want) in moves {
            let mut s = made(LEAST);
            points(&mut s, &left, &|p| how(p, by));
            let said = refused(&s);
            assert!(
                said.contains(&format!("{left}'s mesh")) && said.contains(want),
                "{said}"
            );
        }
        // Both joints of a pair moved together, with what goes on from them: their distance and
        // every length stay.
        for l in CONTRACT.limbs {
            for (axis, by, want) in [
                (1, 5.0, "m over the hip point"),
                (0, 1.0, "m to the right"),
                (2, 1.0, "m ahead of the hip point"),
            ] {
                let mut s = made(LEAST);
                for name in l.parts {
                    for side in Side::BOTH {
                        let i = index(&s, &contract::sided(name, Some(side)));
                        s.nodes[i].translation[axis] += by;
                    }
                }
                let said = refused(&s);
                assert!(said.contains(want), "no '{want}' in: {said}");
            }
        }
        let mut s = made(LEAST);
        s.materials[0].colour[3] = 0.3;
        s.materials[0].blend = true;
        assert!(refused(&s).contains("see-through"));

        let mut s = made(LEAST);
        assert!(!figure(&s)
            .unwrap_or_else(|e| panic!("{e}"))
            .1
            .contains("WARNING"));
        for m in &mut s.meshes {
            for p in &mut m.primitives {
                p.pos = p.pos.repeat(5);
                p.nor = p.nor.repeat(5);
            }
        }
        let said = figure(&s).unwrap_or_else(|e| panic!("{e}")).1;
        assert!(said.contains("WARNING: more than"), "{said}");
    }

    /// What an outfit puts on is measured with the piece it moves with, and each fault of the
    /// table of outfits is named.
    #[test]
    fn outfits_are_read_and_measured() {
        let head = rule(CONTRACT.head);
        let trunk = rule(CONTRACT.trunk).length.least;
        // A cap 2 cm higher than the head, in one outfit of two; the other covers the head
        // with a mask. (Given the wrong way round: they are kept in name order.)
        let top = CONTRACT.seated_height.least - trunk;
        let (w, d) = (0.5 * head.width.least, 0.5 * head.depth.least);
        let dressed = |table: Value| {
            let mut s = made(LEAST);
            for (name, up) in [("cap", 0.02), ("mask", 0.0)] {
                let lo = [-w - 0.01, top - 0.05, -d];
                add(&mut s, name, [0.0, trunk, 0.0], lo, [w, top + up, d]);
                let n = s.nodes.last_mut().unwrap();
                n.extras = Some(json!({ (contract::FOLLOWS): CONTRACT.head }));
            }
            let root = s.nodes[0].extras.as_mut().unwrap();
            root[contract::OUTFITS] = table;
            s
        };
        let good = json!({
            "b": { "nodes": ["mask"], "hide": [CONTRACT.head], "colours": { "cloth": "FF0000" } },
            "a": { "nodes": ["cap"] },
        });
        // (As text, which is how Blender writes it, and as it is.)
        for table in [json!(good.to_string()), good.clone()] {
            let (f, said) = figure(&dressed(table)).unwrap_or_else(|e| panic!("{e}"));
            println!("{said}");
            let names: Vec<&str> = f.outfits.iter().map(|o| o.name.as_str()).collect();
            assert_eq!(names, ["a", "b"]);
            assert_eq!(f.outfit(None), f.outfit(Some("a")));
            assert!(f.outfit(Some("c")).is_none());
            let b = f.outfit(Some("b")).unwrap();
            let near = |a: f32, b: f32| assert!((a - b).abs() < contract::SLACK, "{a}, not {b}");
            assert!(b.colours.len() == 1 && b.colours[0].0 == "cloth");
            for (got, want) in b.colours[0].1.into_iter().zip([1.0, 0.0, 0.0, 1.0]) {
                near(got, want);
            }
            near(f.seated_height, CONTRACT.seated_height.least + 0.02);
            let m = f.parts[f.index(CONTRACT.head, None).unwrap()].measures;
            near(m.width, head.width.least + 0.01);
            near(m.length, head.length.least);
            // (A box has 12 triangles: the cap is one more, and the mask stands for the head.)
            let boxes = f.parts.len();
            assert_eq!(f.triangles(f.outfit(Some("a"))), 12 * (boxes + 1));
            assert_eq!(f.triangles(f.outfit(Some("b"))), 12 * boxes);
        }
        for (table, want) in [
            (json!("not a table"), "is not a table of outfits"),
            (
                json!({ "a": { "nodes": ["cap"] } }),
                "\"mask\" is in no outfit",
            ),
            (
                json!({ "a": { "nodes": "cap" } }),
                "outfit \"a\" is not \"nodes\"",
            ),
            (json!({ "a": { "nodes": ["boots"] } }), "puts on \"boots\""),
            (json!({ "a": { "hide": ["cap"] } }), "hides \"cap\""),
            (
                json!({ "a": { "colours": { "silk": "000000" } } }),
                "colours \"silk\"",
            ),
            (
                json!({ "a": { "colours": { "cloth": "red" } } }),
                "the colour \"red\"",
            ),
        ] {
            let said = refused(&dressed(table));
            assert!(said.contains(want), "no '{want}' in: {said}");
        }
        // A part that moves with no piece an outfit may be on.
        let mut s = dressed(good);
        let limb = CONTRACT.limbs[0].parts[0];
        s.nodes.last_mut().unwrap().extras = Some(json!({ (contract::FOLLOWS): limb }));
        let want = format!("node \"mask\" follows \"{limb}\"");
        assert!(refused(&s).contains(&want));
    }

    #[test]
    fn a_files_name() {
        for file in [
            "people/someone.glb",
            "C:\\models\\people\\someone.glb",
            "someone.GLB",
            "someone",
        ] {
            assert_eq!(stem(file), "someone", "{file}");
        }
    }

    /// The two parts of a limb on a side, by their places in the figure's.
    fn limb(f: &Figure, l: &contract::Limb, side: Side) -> [usize; 2] {
        l.parts.map(|name| f.index(name, Some(side)).unwrap())
    }

    /// Where a part's end is on a figure that sits.
    fn end(f: &Figure, p: &Posed, part: usize) -> Vec3 {
        p.at[part].transform_point(f.parts[part].end.unwrap())
    }

    /// A seat that leans back a little, somewhere in a car.
    fn a_seat() -> Transform {
        Transform::from_xyz(-0.4, 0.5, 0.3).with_rotation(Quat::from_rotation_z(0.08))
    }

    /// The trunk is on the seat, turned as it; the head is at its top, level. A limb within its
    /// reach ends on its marker, both parts as long as they are, its middle joint the way it
    /// bends and outwards. One without a marker lies on its idle place, and only the limbs that
    /// have none stay down.
    #[test]
    fn a_seated_figure_reaches_its_markers() {
        const NEAR: f32 = 1e-5;
        // (And one turned and leaning to a side: the rule has no car's seat in it.)
        let turned = Quat::from_rotation_y(0.2) * Quat::from_rotation_x(0.1);
        let other = a_seat() * Transform::from_rotation(turned);
        for (what, pick, seat) in [
            ("least", LEAST, a_seat()),
            ("most", MOST, a_seat()),
            ("least, turned", LEAST, other),
            ("most, turned", MOST, other),
        ] {
            let f = figure(&made(pick)).unwrap_or_else(|e| panic!("{e}")).0;
            // (Each marker ahead of the limb's root, at 0.8 of its length.)
            let place = |i: usize, side: Side| {
                let [a, b] = limb(&f, &CONTRACT.limbs[i], side);
                let long = f.parts[a].measures.length + f.parts[b].measures.length;
                let root = seat.transform_point(f.parts[a].pivot);
                root + 0.8 * long * Vec3::new(0.95, -0.3, 0.05).normalize()
            };
            let p = f.posed(seat, |i, side| Some(place(i, side)));
            assert!(p.off.is_empty(), "{what}: {:?}", p.off);
            let trunk = p.at[f.index(CONTRACT.trunk, None).unwrap()];
            assert_eq!(trunk, seat);
            let head = f.index(CONTRACT.head, None).unwrap();
            assert_eq!(p.at[head].rotation, Quat::IDENTITY);
            let neck = seat.transform_point(f.parts[head].pivot);
            assert!(p.at[head].translation.distance(neck) < NEAR);
            for (i, l) in CONTRACT.limbs.iter().enumerate() {
                for side in Side::BOTH {
                    let [a, b] = limb(&f, l, side);
                    let (root, joint) = (p.at[a].translation, p.at[b].translation);
                    let to = place(i, side);
                    assert!(end(&f, &p, a).distance(joint) < NEAR, "{what} {}", l.joint);
                    assert!(end(&f, &p, b).distance(to) < NEAR, "{what} {}", l.joint);
                    // (From the line between its ends to the joint.)
                    let line = (to - root).normalize();
                    let out = (joint - root) - line * (joint - root).dot(line);
                    let bends = match l.bend {
                        Bend::Up => out.y > 0.0,
                        Bend::Down => out.y < 0.0,
                    };
                    assert!(bends, "{what} {}: {out}", l.joint);
                    let across = line.cross(Vec3::Y).normalize();
                    let turned = out
                        .dot(across)
                        .abs()
                        .atan2((out - across * out.dot(across)).length());
                    let want = f.out_deg[i];
                    assert!((turned.to_degrees() - want).abs() < 0.01, "{turned} {want}");
                    assert_eq!(out.z < 0.0, side == Side::Left, "{what} {}", l.joint);
                }
            }

            // No markers at all: what has an idle place lies there.
            let p = f.posed(seat, |_, _| None);
            for (i, l) in CONTRACT.limbs.iter().enumerate() {
                for side in Side::BOTH {
                    let [a, b] = limb(&f, l, side);
                    let idle = f.idle.iter().find(|r| r.limb == i && r.side == side);
                    let Some(idle) = idle else {
                        assert!(p.at[a].rotation.angle_between(seat.rotation) < 1e-3);
                        continue;
                    };
                    let on = f.parts.iter().position(|p| p.name == idle.on).unwrap();
                    let to = p.at[on].transform_point(idle.at);
                    assert!(end(&f, &p, b).distance(to) < NEAR, "{what} {}", l.joint);
                }
            }
        }
    }

    /// A limb whose marker is beyond its length is straight towards it, both parts as long as
    /// they are, and it is said; so is one whose marker is too near to fold to.
    #[test]
    fn a_limb_beyond_its_reach_is_straight() {
        let f = figure(&made(LEAST)).unwrap_or_else(|e| panic!("{e}")).0;
        for (i, l) in CONTRACT.limbs.iter().enumerate() {
            let [a, b] = limb(&f, l, Side::Right);
            let [first, last] = [a, b].map(|k| f.parts[k].measures.length);
            let root = a_seat().transform_point(f.parts[a].pivot);
            let way = Vec3::new(0.9, 0.2, -0.3).normalize();
            let at = |far: f32| {
                let to = root + far * way;
                let one = |j: usize, side: Side| (j == i && side == Side::Right).then_some(to);
                f.posed(a_seat(), one)
            };
            let p = at(first + last + 0.25);
            println!("{:?}", p.off);
            assert!(
                p.off.len() == 1 && p.off[0].contains("0.250 m too short"),
                "{:?}",
                p.off
            );
            assert!(p.at[b].translation.distance(root + first * way) < 1e-5);
            assert!(end(&f, &p, b).distance(root + (first + last) * way) < 1e-5);
            // (At its length it is straight, and reaches.)
            let p = at(first + last);
            assert!(p.off.is_empty(), "{:?}", p.off);
            assert!(end(&f, &p, b).distance(root + (first + last) * way) < 1e-4);
            // (Nearer than its parts can fold.)
            let near = 0.5 * (first - last).abs();
            let p = at(near);
            println!("{:?}", p.off);
            assert!(
                p.off.len() == 1 && p.off[0].contains("too long to fold"),
                "{:?}",
                p.off
            );
            assert!(end(&f, &p, a).distance(p.at[b].translation) < 1e-5);
            assert!(p.at.iter().all(|t| t.is_finite()));
        }
    }

    /// Whether `word` stands in `text` on its own (a letter or a digit beside it makes it
    /// another word).
    fn has(text: &str, word: &str) -> bool {
        let plain = |c: char| c.is_alphanumeric();
        text.match_indices(word).any(|(i, _)| {
            let before = text[..i].chars().next_back();
            let after = text[i + word.len()..].chars().next();
            !before.is_some_and(plain) && !after.is_some_and(plain)
        })
    }

    /// The code of the figures is about none of them and about no car: it has no car's key or
    /// name, no figure's and no outfit's, in its comments either.
    #[test]
    fn the_figure_code_names_no_car_and_no_figure() {
        let sources = [
            ("figure.rs", include_str!("figure.rs").to_lowercase()),
            (
                "figure_contract.rs",
                include_str!("figure_contract.rs").to_lowercase(),
            ),
        ];
        let mut names: Vec<String> = Vec::new();
        for k in CarKind::ALL {
            for name in [k.key(), k.label()] {
                // (However its words are joined.)
                names.extend(["-", "_", " "].map(|by| name.replace(['-', '_', ' '], by)));
            }
        }
        for (name, bytes) in in_the_game() {
            let f = read(&name, bytes).unwrap_or_else(|e| panic!("{e}")).0;
            names.push(format!("{}.glb", f.name));
            // (A file may be called what every figure's root is called: the contract's own
            // word, which says nothing of that file.)
            if f.name != CONTRACT.root {
                names.push(f.name);
            }
            names.extend(f.outfits.into_iter().map(|o| o.name));
        }
        names.sort();
        names.dedup();
        println!("{names:?}");
        let mut found = Vec::new();
        for (file, text) in &sources {
            for name in &names {
                if has(text, &name.to_lowercase()) {
                    found.push(format!("{file} has \"{name}\""));
                }
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
        // (And the test can tell.)
        let name = CarKind::ALL[0].label();
        assert!(has(&format!("the {name}'s"), name) && !has(&format!("{name}s"), name));
    }

    /// Rust code without its comments, texts and characters.
    fn bare(text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            let skip = if rest.starts_with("//") {
                rest.find('\n').unwrap_or(rest.len())
            } else if c == '"' {
                let mut escaped = false;
                let ends = |(_, c): &(usize, char)| {
                    let last = *c == '"' && !escaped;
                    escaped = *c == '\\' && !escaped;
                    last
                };
                let last = rest.char_indices().skip(1).find(ends);
                last.map_or(rest.len(), |(i, _)| i + 1)
            } else if c == '\'' {
                let mut next = rest[1..].chars();
                match (next.next(), next.next()) {
                    (Some('\\'), _) => 3 + rest[3..].find('\'').unwrap() + 1,
                    (Some(c), Some('\'')) => 2 + c.len_utf8(),
                    // (A lifetime.)
                    _ => 1,
                }
            } else {
                out.push(c);
                rest = &rest[c.len_utf8()..];
                continue;
            };
            out.push(' ');
            rest = &rest[skip..];
        }
        out
    }

    /// The numbers of `bare` code that may be a place or an angle: those with a fraction, an
    /// exponent or a float's type, and whole ones made a float.
    fn floats(code: &str) -> Vec<String> {
        let c: Vec<char> = code.chars().collect();
        let word = |x: char| x.is_alphanumeric() || x == '_';
        let mut out = Vec::new();
        let mut i = 0;
        while i < c.len() {
            // (Not inside a name, nor a tuple's field.)
            let field = i > 0 && c[i - 1] == '.' && !(i > 1 && c[i - 2] == '.');
            let starts = c[i].is_ascii_digit() && !(i > 0 && word(c[i - 1])) && !field;
            if !starts {
                i += 1;
                continue;
            }
            let from = i;
            while i < c.len() {
                let after = c.get(i + 1).copied().unwrap_or(' ');
                let point = c[i] == '.' && !after.is_alphabetic() && after != '_' && after != '.';
                let sign = matches!(c[i], '-' | '+') && c[i - 1] == 'e';
                if !(word(c[i]) || point || sign) {
                    break;
                }
                i += 1;
            }
            let number: String = c[from..i].iter().collect();
            let rest: String = c[i..].iter().take(5).collect();
            if number.contains(['.', 'e', 'f']) || rest == " as f" {
                out.push(number);
            }
        }
        out
    }

    /// No place and no angle is written as a number in the code that reads and seats a figure:
    /// its numbers are 0, 1, 2 and a half, and the solution's tolerance. (The table's own are in
    /// `figure_contract`. What the test cannot see is a place put together from those four.)
    #[test]
    fn the_figure_code_writes_no_place_and_no_angle() {
        let code = include_str!("figure.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        let tolerance = |l: &&str| l.starts_with("const REACH: f32 = ");
        assert_eq!(code.lines().filter(tolerance).count(), 1);
        let rest: Vec<&str> = code.lines().filter(|l| !tolerance(l)).collect();
        let code = bare(&rest.join("\n"));
        let other = |n: &String| {
            let x = n.trim_end_matches("f32").trim_end_matches("f64");
            let x = x.trim_end_matches('_').parse::<f64>();
            !x.is_ok_and(|x| [0.0, 1.0, 2.0, 0.5].contains(&x))
        };
        let all = floats(&code);
        println!("{all:?}");
        assert!(all.len() > 5, "the test finds the code's numbers: {all:?}");
        let found: Vec<&String> = all.iter().filter(|n| other(n)).collect();
        assert!(found.is_empty(), "{found:?}");
        assert!(!code.contains("consts::"), "an angle by its name");
        // (And the test can tell.)
        let some = "f(0.3, 7f32, 1e-4, 5 as f32, x.0, y1, 0..3, 4); // 0.7\n\"0.9\"";
        let seen = floats(&bare(some));
        assert_eq!(seen, ["0.3", "7f32", "1e-4", "5"]);
    }
}

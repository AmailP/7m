//! What a driven car's file says beside its shapes: the custom properties ("extras") of its
//! nodes and of its glass, and the places without faces that rods are tied to. One table of
//! their names for the file written and the file read (`model_car`);
//! `models/shared/game.py` writes the same from Blender, and `models/README.md` lists them for
//! whoever makes a car.
//!
//! Every one is read here and checked: what is not understood is refused, by the node's name.

use crate::car_view::DialScale;
use crate::cars::CarKind;
use crate::glb::axes;
use crate::model_contract::{without_count, MaterialIs, WHEELS};
use crate::model_read::{ModelFile, Node};
use crate::opening_roof::{Opens, When};
use crate::vehicles::GlassTint;
use bevy::prelude::*;
use serde_json::Value;

/// On `gear_lever`, its gate: numbers in degrees, two for each place of the lever (its lean
/// forwards, then to the right, about the node's origin), reverse first, then each gear of the
/// car in turn. Neutral is the lever as modelled.
pub const GATE: &str = "m7_gate_deg";
/// The most a lever may lean in a gear [deg]. An assumption: three times the largest lean of
/// the cars' gates (14.4 degrees, the saloon's reverse), to find a gross mistake.
const GATE_MOST: f32 = 45.0;
/// The least the largest lean of a gate may be [deg]. An assumption: a lever that leans less
/// is not seen to move, and a gate written in radians (0.1 to 0.25) is under it.
const GATE_LEAST: f32 = 1.0;

/// On a needle, its dial's scale: the values at the scale's two ends (km/h, rpm) ...
pub const DIAL_VALUES: &str = "m7_dial_values";
/// ... and where the needle points there [deg], clockwise from straight up as the driver sees
/// it.
pub const DIAL_DEG: &str = "m7_dial_deg";

/// On a shift lamp: how far below the engine's limiter it lights [rpm].
pub const LAMP_BELOW: &str = "m7_lit_below_limiter";
/// The most that may be [rpm]. An assumption: twice the first lamp's of the cars (1400, the cup
/// hatchback's), to find a lamp that says the engine speed itself.
const LAMP_MOST: f32 = 2800.0;

/// On a cabin, true: it is lit as if the roof cast no shadow into it, with all that moves or
/// sits in it. (A shell with one-sided faces lets the sun leave the room black.)
pub const UNSHADOWED: &str = "m7_unshadowed";

/// On a second piece of the body or the glass (`body_2`), true: a parked car is drawn without it. For
/// what nobody sees of one, such as the room behind its dark windows.
pub const DRIVEN_ONLY: &str = "m7_driven_only";

/// Whether a part says `DRIVEN_ONLY`. Only a second piece may: without its body, its glass or a wheel
/// a parked car has a hole.
pub fn driven_only(n: &Node) -> Result<bool, String> {
    match of(&n.extras, DRIVEN_ONLY) {
        None | Some(Value::Bool(false)) => Ok(false),
        Some(Value::Bool(true)) => {
            let part = without_count(&n.name);
            match part != n.name && ["body", "glass"].contains(&part) {
                true => Ok(true),
                false => Err(format!(
                    "node \"{}\": `{DRIVEN_ONLY}` is for a second piece of the body or the glass (`body_2`)",
                    n.name
                )),
            }
        }
        Some(v) => Err(format!("node \"{}\": `{DRIVEN_ONLY}` is to be true or false; it is {v}", n.name)),
    }
}

/// On the glass' material: its opacity where the body is drawn see-through. Without it the
/// material's own opacity times `FAINTER`.
pub const SEE_THROUGH: &str = "m7_see_through";
/// How much fainter the glass is in the see-through body modes, to show the frame: the share
/// of the dark glass that the first cars had (0.15 of 0.62, by eye).
const FAINTER: f32 = 0.15 / 0.62;

/// On the root: the wheels, by their nodes' names with a space between, whose springs are not
/// drawn as rods (the car shows no such part: a strut inside the wing).
pub const SPRINGS_HIDDEN: &str = "m7_springs_hidden";

/// On the root: how the suspension's links look, where they are not all alike. Groups by any name,
/// each a `LinkLook`; a link that no group names is drawn as every other car's.
pub const LINKS: &str = "m7_links";

/// On `roof_fabric` of a car whose roof opens: how it opens and the light it lets in
/// (`opening_roof::Opens`, whose fields it has).
pub const OPENS: &str = "m7_opens";
/// On every part of the roof: when it is there (`opening_roof::When`).
pub const SHOWN: &str = "m7_shown";

/// The start of the name of a rod's node: a place without faces where a rod meets the body,
/// `rod_` and a word. The rod goes from there to a part that moves.
pub const ROD: &str = "rod_";
/// On a rod's node: the node it is tied to (`TIES`) ...
pub const TIED_TO: &str = "m7_tied_to";
/// ... the point there, in that node's own frame and the file's axes [m] ...
pub const TIED_AT: &str = "m7_tied_at";
/// ... and the rod's radius [m].
pub const RADIUS: &str = "m7_radius";
/// What a rod may be tied to, the parts the game moves such rods with: the rigid axles, by their ends of the car (front,
/// rear).
pub const TIES: [&str; 2] = ["axle_front", "axle_rear"];
/// The thickest a rod may be [m]. An assumption: four times the thickest there is (the
/// saloon's propeller shaft, 0.028), to find a diameter in centimetres.
const RADIUS_MOST: f32 = 0.112;

/// Whether a node is a rod's place, by its name.
pub fn is_rod(name: &str) -> bool {
    name.strip_prefix(ROD)
        .is_some_and(crate::model_contract::word)
}

/// A rod as its node says it.
pub struct Rod {
    /// Where it meets the body, in the model's frame.
    pub body: Vec3,
    /// The axle it is tied to, in `TIES`.
    pub to: usize,
    /// Where it ends, in the own frame of the node it is tied to (the game's axes).
    pub end: Vec3,
    /// Its radius [m].
    pub r: f32,
}

fn of<'a>(extras: &'a Option<Value>, key: &str) -> Option<&'a Value> {
    extras.as_ref()?.get(key)
}

/// A number, or a list of numbers, all finite.
fn numbers(v: &Value) -> Option<Vec<f32>> {
    let one = |x: &Value| x.as_f64().map(|x| x as f32).filter(|x| x.is_finite());
    match v.as_array() {
        Some(list) => list.iter().map(one).collect(),
        None => Some(vec![one(v)?]),
    }
}

/// The `N` numbers of an extra. The error says what they are to be.
fn just<const N: usize>(n: &Node, key: &str, what: &str) -> Result<[f32; N], String> {
    let v = of(&n.extras, key);
    v.and_then(numbers)
        .and_then(|list| list.try_into().ok())
        .ok_or_else(|| {
            let is = v.map_or("it is not there".into(), |v| format!("it is {v}"));
            format!("node \"{}\": `{key}` is to be {what}; {is}", n.name)
        })
}

/// A needle's scale. It starts at 0: the HUD's dials do, and take only the top of theirs from
/// the file (`CarKind::dials`).
pub(crate) fn dial(n: &Node) -> Result<DialScale, String> {
    let values = just::<2>(
        n,
        DIAL_VALUES,
        "the two values at the ends of its dial (km/h or rpm)",
    )?;
    let deg = just::<2>(
        n,
        DIAL_DEG,
        "the two angles the needle has there, in degrees clockwise from straight up",
    )?;
    let sweep = (deg[1] - deg[0]).abs();
    if values[1] <= values[0] || !(1.0..=360.0).contains(&sweep) {
        return Err(format!(
            "node \"{}\": a scale from {} to {} over the angles {} to {} is none: the second \
             value is to be the larger, and the needle to turn by 1 to 360 degrees",
            n.name, values[0], values[1], deg[0], deg[1]
        ));
    }
    if values[0] != 0.0 {
        return Err(format!(
            "node \"{}\": `{DIAL_VALUES}` starts at {}: a dial is to start at 0, as the HUD's dial \
             of the same car does",
            n.name, values[0]
        ));
    }
    Ok(DialScale { values, deg })
}

/// How far below the engine's limiter a shift lamp lights [rpm].
pub fn lamp(n: &Node) -> Result<f32, String> {
    let what = "the lamp's distance below the limiter in rpm";
    let [below] = just::<1>(n, LAMP_BELOW, what)?;
    if !(0.0..=LAMP_MOST).contains(&below) {
        return Err(format!(
            "node \"{}\": `{LAMP_BELOW}` is to be from 0 to {LAMP_MOST} rpm; it is {below}",
            n.name
        ));
    }
    Ok(below)
}

/// The gear lever's gate: its lean forwards and to the right [rad] in reverse and in each gear.
pub fn gate(kind: CarKind, n: &Node) -> Result<Vec<(f32, f32)>, String> {
    let gears = kind.dials().gears as usize;
    leans(n, gears + 1, &format!("in reverse and in each of the car's {gears} gears"))
}

/// The 4x4 lever's: its lean in each of its places, two-wheel drive first, the low range last.
pub fn transfer_gate(kind: CarKind, n: &Node) -> Result<Vec<(f32, f32)>, String> {
    let places = match &kind.file().physics.drive.transfer {
        None => return Err(format!("node \"{}\": the car has no transfer case", n.name)),
        Some(t) if t.low_range.is_some() => 3,
        Some(_) => 2,
    };
    leans(n, places, &format!("in each of its {places} places (two-wheel drive, four-wheel drive, its low range)"))
}

/// A lever's leans forwards and to the right [rad], one pair for each of its `count` places.
fn leans(n: &Node, count: usize, places: &str) -> Result<Vec<(f32, f32)>, String> {
    let name = &n.name;
    let Some(v) = of(&n.extras, GATE) else {
        return Err(format!(
            "node \"{name}\" has no `{GATE}`: give the node the lever's lean {places} \
             (degrees forwards and to the right, in that order; in Blender, export with Custom \
             Properties on), or make the lever part of the cabin"
        ));
    };
    let largest = |d: &[f32]| d.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    match numbers(v) {
        Some(d)
            if d.len() == 2 * count && (GATE_LEAST..=GATE_MOST).contains(&largest(&d)) =>
        {
            let lean = |p: &[f32]| (p[0].to_radians(), p[1].to_radians());
            Ok(d.chunks(2).map(lean).collect())
        }
        _ => Err(format!(
            "node \"{name}\": `{GATE}` is to be {} numbers of at most {GATE_MOST} degrees, the \
             largest at least {GATE_LEAST}: the lever's lean forwards and to the right \
             {places}; it is {v}",
            2 * count
        )),
    }
}

/// A rod, tied to a node of `f`.
pub fn rod(f: &ModelFile, n: &Node) -> Result<Rod, String> {
    let name = &n.name;
    let to = of(&n.extras, TIED_TO).and_then(Value::as_str);
    let tie = to.and_then(|to| TIES.iter().position(|t| *t == to && f.node(to).is_some()));
    let Some(tie) = tie else {
        return Err(format!(
            "node \"{name}\": `{TIED_TO}` is to name the part of the file that the rod is tied \
             to ({}); it is {}",
            TIES.join(", "),
            to.map_or("not there".into(), |to| format!("\"{to}\""))
        ));
    };
    let end = just::<3>(n, TIED_AT, "the rod's end in that part's frame (x, y, z)")?;
    let [r] = just::<1>(n, RADIUS, "the rod's radius in metres")?;
    if !(r > 0.0 && r <= RADIUS_MOST) {
        return Err(format!(
            "node \"{name}\": `{RADIUS}` is to be over 0 and at most {RADIUS_MOST} m; it is {r}"
        ));
    }
    Ok(Rod {
        body: n.at.translation,
        to: tie,
        end: axes::vector_back(end).into(),
        r,
    })
}

/// Whether the file's cabin is lit without the roof's shadow: one of its nodes says it for all.
pub fn unshadowed(f: &ModelFile) -> Result<bool, String> {
    let mut is = false;
    for n in f.nodes.iter().filter(|n| n.name.starts_with("cabin")) {
        match of(&n.extras, UNSHADOWED) {
            None => {}
            Some(Value::Bool(b)) => is |= b,
            Some(v) => {
                return Err(format!(
                    "node \"{}\": `{UNSHADOWED}` is to be true or false; it is {v}",
                    n.name
                ));
            }
        }
    }
    Ok(is)
}

/// The wheels (in the physics' order) whose springs the car does not draw.
pub fn springs_hidden(f: &ModelFile) -> Result<Vec<usize>, String> {
    let Some(v) = of(&f.extras, SPRINGS_HIDDEN) else {
        return Ok(Vec::new());
    };
    let wheel = |name: &str| WHEELS.iter().position(|w| *w == name);
    let list = (v.as_str()).and_then(|text| text.split_whitespace().map(wheel).collect());
    list.ok_or_else(|| {
        format!(
            "the root's `{SPRINGS_HIDDEN}` is to name wheels, a space between them ({}); it is {v}",
            WHEELS.join(", ")
        )
    })
}

/// Links of the suspension that look alike, or a tube between two wheels: round rods.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkLook {
    /// The links, by their places among the physics' (`m7_physics::Car::links`).
    #[serde(default)]
    pub links: Vec<usize>,
    /// Two wheels by their nodes' names, a space between: a tube from the one's middle to the
    /// other's (a De Dion axle's).
    #[serde(default)]
    pub between: Option<String>,
    /// [m]
    pub radius: f32,
    /// sRGB.
    pub colour: [f32; 3],
    #[serde(default)]
    pub metallic: f32,
    pub roughness: f32,
}

impl LinkLook {
    /// The two wheels of a tube, in the physics' order.
    pub fn wheels(&self) -> Option<[usize; 2]> {
        let mut at = self.between.as_ref()?.split_whitespace().map(|name| WHEELS.iter().position(|w| *w == name));
        let two = [at.next()??, at.next()??];
        (at.next().is_none() && two[0] != two[1]).then_some(two)
    }
}

/// The looks of the links; none: they are all alike.
pub fn links(f: &ModelFile) -> Result<Vec<LinkLook>, String> {
    let Some(v) = of(&f.extras, LINKS) else {
        return Ok(Vec::new());
    };
    let wrong = |why: String| format!("the root's `{LINKS}`: {why}");
    let groups: std::collections::BTreeMap<String, LinkLook> =
        serde_json::from_value(v.clone()).map_err(|e| wrong(e.to_string()))?;
    let mut seen = Vec::new();
    for (name, g) in &groups {
        let wrong = |why: &str| Err(wrong(format!("\"{name}\": {why}")));
        if g.links.is_empty() != g.between.is_some() {
            return wrong("it has `links` or `between`");
        }
        if g.between.is_some() && g.wheels().is_none() {
            return wrong(&format!("`between` is two wheels, a space between them ({})", WHEELS.join(", ")));
        }
        if !(g.radius > 0.0 && g.radius <= RADIUS_MOST) {
            return wrong(&format!("a radius of {} m", g.radius));
        }
        let shares = g.colour.iter().chain([&g.metallic, &g.roughness]);
        if !shares.into_iter().all(|v| (0.0..=1.0).contains(v)) {
            return wrong("its colour, `metallic` and `roughness` go from 0 to 1");
        }
        if g.links.iter().any(|l| seen.contains(l)) {
            return wrong("a link that another group has");
        }
        seen.extend(&g.links);
    }
    Ok(groups.into_values().collect())
}

/// How the roof of the cloth `n` opens.
pub fn opens(n: &Node) -> Result<Opens, String> {
    let wrong = |why: String| format!("node \"{}\": `{OPENS}`: {why}", n.name);
    let v = of(&n.extras, OPENS)
        .ok_or_else(|| wrong("it is not there: a roof that opens says how".into()))?;
    let opens: Opens = serde_json::from_value(v.clone()).map_err(|e| wrong(e.to_string()))?;
    opens.check().map_err(wrong)?;
    Ok(opens)
}

const WHEN: &str = "\"always\", \"closed\", \"open\" or \"moving\"";

/// When the part `n` of the roof is there, and whether it is lit as if the roof cast no shadow
/// on it (its own `UNSHADOWED`: some of the roof is outside).
pub fn roof_part(n: &Node) -> Result<(When, bool), String> {
    let said = |key: &str, what: &str, v: &Value| {
        format!("node \"{}\": `{key}` is to be {what}; it is {v}", n.name)
    };
    let shown = match of(&n.extras, SHOWN) {
        None => return Err(said(SHOWN, WHEN, &Value::Null)),
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|_| said(SHOWN, WHEN, v))?,
    };
    let unshadowed = match of(&n.extras, UNSHADOWED) {
        None => false,
        Some(v) => v.as_bool().ok_or_else(|| said(UNSHADOWED, "true or false", v))?,
    };
    Ok((shown, unshadowed))
}

/// The glass as the file's materials have it.
#[derive(Clone, Copy, Debug)]
pub struct Glass {
    /// White, as the faces carry the colour, with the opacity in each body mode.
    pub tint: GlassTint,
    /// Seen from both sides (an open car's screen), or from the front of its faces only.
    pub two_sided: bool,
}

/// The glass of the file: one opacity for all of it, as the game draws it with one material.
/// The file says how clear it is; that the body modes other than the solid one draw it fainter
/// is the game's rule.
pub fn glass(f: &ModelFile) -> Result<Glass, String> {
    let glass = || (f.materials.iter()).filter(|m| m.is == MaterialIs::Glass);
    let Some(first) = glass().next() else {
        return Err("no material \"glass\"".into());
    };
    let see_through = |m: &crate::model_read::Material| match of(&m.extras, SEE_THROUGH) {
        None => Ok(m.colour[3] * FAINTER),
        Some(v) => (v.as_f64().map(|a| a as f32))
            .filter(|a| (0.0..=1.0).contains(a))
            .ok_or_else(|| {
                format!(
                    "material \"{}\": `{SEE_THROUGH}` is to be an opacity from 0 to 1; it is {v}",
                    m.name
                )
            }),
    };
    let faint = see_through(first)?;
    for m in glass() {
        let near = |a: f32, b: f32| (a - b).abs() <= 1e-3;
        if !near(m.colour[3], first.colour[3])
            || !near(see_through(m)?, faint)
            || m.double_sided != first.double_sided
        {
            return Err(format!(
                "the materials \"{}\" and \"{}\" are of glass of two kinds (opacity, \
                 `{SEE_THROUGH}`, seen from both sides or one): the game draws all the glass \
                 with one",
                first.name, m.name
            ));
        }
    }
    let white = |a: f32| Color::srgba(1.0, 1.0, 1.0, a);
    Ok(Glass {
        tint: GlassTint {
            solid: white(first.colour[3]),
            see_through: white(faint),
        },
        two_sided: first.double_sided,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(name: &str, extras: Value) -> Node {
        Node {
            name: name.into(),
            at: Transform::from_xyz(0.1, 0.2, 0.3),
            parent: None,
            mesh: Default::default(),
            extras: Some(extras),
        }
    }

    fn file(nodes: Vec<Node>, extras: Value) -> ModelFile {
        ModelFile {
            file: "test.glb".into(),
            nodes,
            materials: Vec::new(),
            extras: Some(extras),
        }
    }

    #[test]
    fn a_needle_says_its_scale() {
        let said = |values: Value, deg: Value| {
            dial(&node(
                "needle_speed",
                json!({ DIAL_VALUES: values, DIAL_DEG: deg }),
            ))
        };
        let d = said(json!([0, 160]), json!([-135, 135])).unwrap();
        assert_eq!(d, DialScale::to(160.0));
        // (A dial that goes round the other way.)
        let d = said(json!([0.0, 120.0]), json!([90.0, -90.0])).unwrap();
        assert!((d.angle(0.0).to_degrees() - 90.0).abs() < 1e-4);
        assert!(d.angle(60.0).abs() < 1e-6);
        assert_eq!(d.angle(500.0), d.angle(120.0));
        for (values, deg) in [
            (json!([0]), json!([-135, 135])),
            (json!([0, "160"]), json!([-135, 135])),
            (json!([160, 0]), json!([-135, 135])),
            (json!([0, 160]), json!([10, 10])),
            (json!([0, 160]), json!([-300, 300])),
            (json!([0, 160]), Value::Null),
        ] {
            let e = said(values, deg).unwrap_err();
            assert!(e.contains("needle_speed"), "{e}");
        }
        // (The HUD's dial starts at 0, and would show another than the cabin's.)
        for start in [20.0, -20.0] {
            let e = said(json!([start, 120.0]), json!([-135, 135])).unwrap_err();
            assert!(
                e.contains("needle_speed") && e.contains("is to start at 0"),
                "{e}"
            );
        }
        let e = dial(&node("needle_revs", json!({}))).unwrap_err();
        assert!(e.contains(DIAL_VALUES) && e.contains("not there"), "{e}");
    }

    #[test]
    fn a_shift_lamp_says_where_it_lights() {
        let said = |v: Value| lamp(&node("shift_lamp_2", json!({ LAMP_BELOW: v })));
        assert_eq!(said(json!(1150)), Ok(1150.0));
        assert_eq!(said(json!(0.0)), Ok(0.0));
        for wrong in [json!(6050), json!(-400), json!("400"), json!([1, 2])] {
            let e = said(wrong).unwrap_err();
            assert!(e.contains(LAMP_BELOW) && e.contains("shift_lamp_2"), "{e}");
        }
        let e = lamp(&node("shift_lamp_2", json!({}))).unwrap_err();
        assert!(e.contains("not there"), "{e}");
    }

    /// The 4x4 lever has a lean for each place its car's transfer case has.
    #[test]
    fn a_transfer_lever_says_its_places() {
        let said = |k: CarKind, v: Value| transfer_gate(k, &node("transfer_lever", json!({ GATE: v })));
        let (two, three) = (json!([-3.5, 0, -10.5, 0]), json!([-3.5, 0, -10.5, 0, 10.5, 0]));
        let g = said(CarKind::Gipippa, three.clone()).unwrap();
        assert_eq!(g.len(), 3);
        assert_eq!(g[2], (10.5f32.to_radians(), 0.0));
        assert_eq!(said(CarKind::Camoscio, two.clone()).unwrap().len(), 2);
        for (k, v) in [(CarKind::Gipippa, two), (CarKind::Camoscio, three.clone()), (CarKind::Piera, three)] {
            let e = said(k, v).unwrap_err();
            assert!(e.contains("transfer_lever"), "{e}");
        }
    }

    #[test]
    fn a_rod_says_what_it_is_tied_to() {
        for (name, is) in [
            ("rod_shaft", true),
            ("rod_leaf_l", true),
            ("rod_", false),
            ("rod_2", false),
            ("rods", false),
        ] {
            assert_eq!(is_rod(name), is, "{name}");
        }
        let said = |extras: Value, axle: bool| {
            let mut nodes = vec![node("rod_shaft", extras)];
            nodes.extend(axle.then(|| node("axle_rear", json!({}))));
            let f = file(nodes, json!({}));
            rod(&f, &f.nodes[0])
        };
        let good = json!({ TIED_TO: "axle_rear", TIED_AT: [0.09, 0.0, 0.1], RADIUS: 0.022 });
        let r = said(good.clone(), true).unwrap();
        assert_eq!(TIES[r.to], "axle_rear");
        let f = file(
            vec![
                node("rod_shaft", json!({ TIED_TO: "axle_front", TIED_AT: [0.09, 0.0, 0.1], RADIUS: 0.022 })),
                node("axle_front", json!({})),
            ],
            json!({}),
        );
        assert_eq!(TIES[rod(&f, &f.nodes[0]).unwrap().to], "axle_front");
        assert_eq!(r.body, Vec3::new(0.1, 0.2, 0.3));
        assert_eq!(r.end, Vec3::new(0.1, 0.0, -0.09));
        assert_eq!(r.r, 0.022);
        assert!(said(good.clone(), false).is_err(), "no axle in the file");
        for (key, v) in [
            (TIED_TO, json!("wheel_rl")),
            (TIED_TO, Value::Null),
            (TIED_AT, json!([0.0, 1.0])),
            (RADIUS, json!(2.2)),
            (RADIUS, json!(0)),
        ] {
            let mut e = good.clone();
            e[key] = v;
            let e = said(e, true).err().unwrap();
            assert!(e.contains(key) && e.contains("rod_shaft"), "{e}");
        }
    }

    #[test]
    fn springs_and_shadows() {
        let f = |v: Value| file(Vec::new(), json!({ SPRINGS_HIDDEN: v }));
        assert_eq!(
            springs_hidden(&f(json!("wheel_fl wheel_rr"))),
            Ok(vec![0, 3])
        );
        assert!(springs_hidden(&f(json!("wheel_fl link_14"))).is_err());
        assert!(springs_hidden(&f(json!([14, 15]))).is_err());
        assert_eq!(springs_hidden(&file(Vec::new(), json!({}))), Ok(Vec::new()));

        let lit = |v: Value| {
            let cabins = vec![
                node("cabin", json!({})),
                node("cabin_trim", json!({ UNSHADOWED: v })),
            ];
            unshadowed(&file(cabins, json!({})))
        };
        assert_eq!(lit(json!(true)), Ok(true));
        assert_eq!(lit(json!(false)), Ok(false));
        assert!(lit(json!(1)).is_err());
    }

    #[test]
    fn the_glass_says_how_clear_it_is() {
        let glass_of = |list: &[(f32, bool, Value)]| {
            let mut f = file(Vec::new(), json!({}));
            f.materials = (list.iter())
                .map(|(a, double_sided, extras)| crate::model_read::Material {
                    name: "glass".into(),
                    is: MaterialIs::Glass,
                    colour: [0.1, 0.2, 0.3, *a],
                    roughness: 0.12,
                    double_sided: *double_sided,
                    extras: Some(extras.clone()),
                })
                .collect();
            glass(&f)
        };
        let g = glass_of(&[(0.62, false, json!({}))]).unwrap();
        assert!((g.tint.solid.alpha() - 0.62).abs() < 1e-6 && !g.two_sided);
        assert!((g.tint.see_through.alpha() - 0.15).abs() < 1e-6);
        let g = glass_of(&[(0.28, true, json!({ SEE_THROUGH: 0.12 }))]).unwrap();
        assert!((g.tint.see_through.alpha() - 0.12).abs() < 1e-6 && g.two_sided);
        assert!(glass_of(&[]).is_err());
        assert!(glass_of(&[(0.28, true, json!({ SEE_THROUGH: "a" }))]).is_err());
        let two = [(0.28, true, json!({})), (0.5, true, json!({}))];
        assert!(glass_of(&two).is_err());
        let two = [(0.28, true, json!({})), (0.28, false, json!({}))];
        assert!(glass_of(&two).is_err());
    }
}

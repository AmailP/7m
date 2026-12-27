//! The places of the world scene: where G and `--at NAME` put the car. One small list per
//! level-5 cell beside that cell's brick list (`osm/5/<token>.places`), JSON:
//!
//! ```text
//! {"format": 1,
//! "places": [
//! {"name":"Riva del Garda","kind":"town","point":[45.8858,10.8401],"at":[45.885,10.842],"heading_deg":270.0,"brick":"4782114","stop":true}
//! ],
//! "baked": ["4782114"],
//! "edits": [
//! {"do":"rename","name":"Riva del Garda","near":[45.885,10.842],"to":"Riva"}
//! ]}
//! ```
//!
//! `places` is what the map gives, brick by brick: a bake of a few bricks replaces theirs
//! (on the map in them, or starting there) and keeps the others'. `baked` are the bricks it answers for: a folder may hold others,
//! baked before places were listed, whose places the bricks' headers name. `edits` are the hand-edited file's ([`HAND`]) for the cell, put
//! on when the list is read ([`List::places`]), so that they are never lost to a bake nor
//! made twice, and a changed hand file holds for the whole cell at the next bake of any
//! brick of it. Nothing here bakes: the baker calls [`lists`] with a scene it has made.

use crate::format::{Place as MapPlace, Scene};
use crate::roads::{Part, Roads, Which};
use crate::s2cell::{latlon_of_xyz, xyz_of_latlon, Cell, MAX_LEVEL};
use crate::s2frame::S2Frame;
use crate::terrain::SceneTerrain;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

const FORMAT: u32 = 1;
/// The level of the bricks' cells (`world_bricks::BRICK_LEVEL` of the game; a test there
/// holds the two together).
pub const BRICK_LEVEL: u8 = 11;
/// How far from a place of the map its start may lie on a road [m]: as far as a jump from
/// the globe looks for one (`globe_jump::ROAD_REACH`) and as the baker takes a village to
/// be on its route.
pub const REACH: f64 = 1500.0;
/// The hand-edited file, for the whole world.
pub const HAND: &str = include_str!("../../../assets/places.json");

/// A place a car can be put at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    /// The map's word (town, village, hamlet, suburb, city_limit, ...), or `challenge`.
    pub kind: String,
    /// Where the map has it: latitude and longitude [deg]. The brick this lies in is the
    /// one it belongs to ([`Place::home`]), wherever on the roads beside it the car starts.
    pub point: [f64; 2],
    /// Where the car starts: latitude and longitude [deg].
    pub at: [f64; 2],
    /// The compass bearing it faces there [deg]; none: on the road nearest `at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading_deg: Option<f64>,
    /// The brick `at` lies in: with it absent, the place is not offered.
    #[serde(with = "token")]
    pub brick: Cell,
    /// Whether G stops there.
    pub stop: bool,
}

mod token {
    use super::Cell;
    use serde::{de::Error, Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(c: &Cell, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&c.token())
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Cell, D::Error> {
        brick(&String::deserialize(d)?).map_err(D::Error::custom)
    }
    pub fn all<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<Cell>, D::Error> {
        Vec::<String>::deserialize(d)?.iter().map(|t| brick(t).map_err(D::Error::custom)).collect()
    }
    fn brick(t: &str) -> Result<Cell, String> {
        Cell::from_token(t).filter(|c| c.level == super::BRICK_LEVEL).ok_or(format!("{t:?} is not a brick"))
    }
}

/// Whether G stops at places of this kind, unless the hand file says otherwise (`lot`: the
/// place a brick's own starts are about, such as the platform's lot, whose named starts,
/// `lot-start`, G passes by).
pub fn stops(kind: &str) -> bool {
    matches!(kind, "town" | "village" | "challenge" | "lot")
}

impl Place {
    pub fn new(name: &str, kind: &str, at: [f64; 2], heading_deg: Option<f64>) -> Place {
        Place { name: name.into(), kind: kind.into(), point: at, at, heading_deg, brick: Cell::of_latlon(at[0], at[1], BRICK_LEVEL), stop: stops(kind) }
    }

    /// This place with the start chosen for it.
    pub fn starting(&self, s: &crate::metadata::Start) -> Place {
        Place { stop: self.stop, point: self.point, ..Place::new(&self.name, &self.kind, s.at, Some(s.heading_deg)) }
    }

    /// The brick it lies in on the map.
    pub fn home(&self) -> Cell {
        Cell::of_latlon(self.point[0], self.point[1], BRICK_LEVEL)
    }

    /// Whether `o` is this place of the map, maybe with another start or a new name.
    fn same(&self, o: &Place) -> bool {
        metres(self.point, o.point) < 1.0
    }

    /// Its place in the order G goes through: along S2's curve, which goes from a cell to
    /// one beside it, then by name; the same whatever else is in the list.
    pub fn order(&self) -> (u64, &str) {
        (Cell::of_latlon(self.at[0], self.at[1], MAX_LEVEL).id(), &self.name)
    }
}

/// One change by hand. A place is named by its name (as the changes before left it) and a
/// point within [`REACH`] of where it starts: names come more than once in a country.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
pub enum Edit {
    Add { name: String, kind: String, at: [f64; 2], #[serde(default, skip_serializing_if = "Option::is_none")] heading_deg: Option<f64> },
    Move { name: String, near: [f64; 2], at: [f64; 2], #[serde(default, skip_serializing_if = "Option::is_none")] heading_deg: Option<f64> },
    Rename { name: String, near: [f64; 2], to: String },
    Hide { name: String, near: [f64; 2] },
    /// Whether G stops there.
    Stop { name: String, near: [f64; 2], stop: bool },
}

impl Edit {
    /// The place it changes, of `v`.
    fn target(&self, v: &[Place]) -> Option<usize> {
        let (name, near) = match self {
            Edit::Add { .. } => return None,
            Edit::Move { name, near, .. } | Edit::Rename { name, near, .. } | Edit::Hide { name, near } | Edit::Stop { name, near, .. } => (name, near),
        };
        let far = |p: &Place| metres(p.at, *near);
        (0..v.len()).filter(|&i| v[i].name == *name && far(&v[i]) <= REACH).min_by(|&a, &b| far(&v[a]).total_cmp(&far(&v[b])))
    }

    /// Whether it is about cell `c`, or changes one of `v`.
    fn concerns(&self, c: Cell, v: &[Place]) -> bool {
        let at = match self {
            Edit::Add { at, .. } => at,
            Edit::Move { near, .. } | Edit::Rename { near, .. } | Edit::Hide { near, .. } | Edit::Stop { near, .. } => near,
        };
        Cell::of_latlon(at[0], at[1], c.level) == c || self.target(v).is_some()
    }

    fn put_on(&self, v: &mut Vec<Place>) {
        if let Edit::Add { name, kind, at, heading_deg } = self {
            return v.push(Place::new(name, kind, *at, *heading_deg));
        }
        // (none: hidden, or its brick is not baked)
        let Some(i) = self.target(v) else { return };
        match self {
            Edit::Add { .. } => {}
            Edit::Move { at, heading_deg, .. } => {
                let (stop, point) = (v[i].stop, v[i].point);
                v[i] = Place { stop, point, ..Place::new(&v[i].name, &v[i].kind, *at, *heading_deg) };
            }
            Edit::Rename { to, .. } => v[i].name = to.clone(),
            Edit::Hide { .. } => drop(v.remove(i)),
            Edit::Stop { stop, .. } => v[i].stop = *stop,
        }
    }
}

/// Metres between two points of the earth, near enough for ones a few km apart.
pub fn metres(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (p, q) = (xyz_of_latlon(a[0], a[1]), xyz_of_latlon(b[0], b[1]));
    6_371_000.0 * (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f64>().sqrt()
}

/// The hand file's changes.
pub fn hand(text: &str) -> Result<Vec<Edit>, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Hand {
        edits: Vec<Edit>,
    }
    serde_json::from_str::<Hand>(text).map(|h| h.edits).map_err(|e| format!("places.json: {e}"))
}

/// The list of one level-5 cell (see the module's words).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct List {
    places: Vec<Place>,
    #[serde(deserialize_with = "token::all")]
    baked: Vec<Cell>,
    edits: Vec<Edit>,
}

impl List {
    /// The path of `c`'s list (a level-5 cell).
    pub fn path(c: Cell) -> String {
        format!("{}/{}/{}.places", crate::bricks::OSM, c.level, c.token())
    }

    /// The list of cell `c` with bricks `baked` baked again: `map`, the map's places now, for
    /// those on the map or starting in one of them, every other kept, and the hand file's
    /// `edits` as they are now. An old one the map no longer has goes when one of its name
    /// within [`REACH`] is taken (its point was moved on the map), and every one of the map
    /// near an old one that goes is taken.
    pub fn rebaked(mut self, c: Cell, baked: &[Cell], map: &[Place], edits: &[Edit]) -> List {
        let hit = |p: &Place| baked.contains(&p.home()) || baked.contains(&p.brick);
        let near = |p: &Place, q: &Place| p.same(q) || p.name == q.name && metres(p.point, q.point) <= REACH;
        let mine: Vec<&Place> = map.iter().filter(|p| c.contains(p.home())).collect();
        let (mut gone, kept): (Vec<Place>, Vec<Place>) = self.places.into_iter().partition(hit);
        let take = |gone: &[Place]| -> Vec<&Place> { mine.iter().copied().filter(|p| hit(p) || gone.iter().any(|o| near(o, p))).collect() };
        let first = take(&gone);
        let (moved, mut kept): (Vec<Place>, Vec<Place>) = kept.into_iter().partition(|o| !mine.iter().any(|p| p.same(o)) && first.iter().any(|p| near(p, o)));
        gone.extend(moved);
        let taken = take(&gone);
        kept.retain(|o| !taken.iter().any(|p| p.same(o)));
        kept.extend(taken.into_iter().cloned());
        kept.sort_by(|a, b| a.order().cmp(&b.order()));
        self.places = kept;
        self.baked.extend(baked.iter().filter(|b| c.contains(**b)));
        self.baked.sort();
        self.baked.dedup();
        // (in their order, each on what the ones before it left)
        let mut now = self.places.clone();
        self.edits = edits.iter().filter(|e| e.concerns(c, &now) && { e.put_on(&mut now); true }).cloned().collect();
        self
    }

    /// The places, the changes by hand put on, in G's order; with those of `headers` (what
    /// the headers name) in bricks this list does not answer for and does not have.
    pub fn places(&self, headers: &[Place]) -> Vec<Place> {
        let mut v = self.places.clone();
        let known = |h: &Place| self.baked.contains(&h.home()) || self.places.iter().any(|p| p.same(h));
        v.extend(headers.iter().filter(|h| !known(h)).cloned());
        self.edits.iter().for_each(|e| e.put_on(&mut v));
        v.sort_by(|a, b| a.order().cmp(&b.order()));
        v
    }

    /// A line each, so that a change shows as one.
    pub fn to_bytes(&self) -> Vec<u8> {
        fn lines<T: Serialize>(v: &[T]) -> String {
            v.iter().map(|x| serde_json::to_string(x).expect("plain values")).collect::<Vec<_>>().join(",\n")
        }
        let baked: Vec<String> = self.baked.iter().map(|c| c.token()).collect();
        format!(
            "{{\"format\": {FORMAT},\n\"places\": [\n{}\n],\n\"baked\": [\n{}\n],\n\"edits\": [\n{}\n]}}\n",
            lines(&self.places),
            lines(&baked),
            lines(&self.edits)
        )
        .into_bytes()
    }

    pub fn from_bytes(b: &[u8]) -> Result<List, String> {
        #[derive(Deserialize)]
        struct Head {
            format: u32,
        }
        let bad = |e: serde_json::Error| format!("places: {e}");
        let h: Head = serde_json::from_slice(b).map_err(bad)?;
        if h.format != FORMAT {
            return Err(format!("places: format {}, this build reads {FORMAT}", h.format));
        }
        serde_json::from_slice(b).map_err(bad)
    }
}

/// What the start of a place is looked for on: a scene's roads and places, its surface.
struct Whole {
    scene: Scene,
    terrain: Arc<SceneTerrain>,
}

impl Part for Whole {
    fn scene(&self) -> &Scene {
        &self.scene
    }
    fn terrain(&self) -> &SceneTerrain {
        &self.terrain
    }
}

/// Where a car starts for a place of the map (the point and its yaw), as `--at` puts it in
/// a scene file: the place's own start; else its route at its station, facing west; for a
/// place on no route the road nearest it, facing its longer part. None: no road in reach.
fn start(roads: &dyn Roads, p: &MapPlace) -> Option<([f64; 2], f64)> {
    if let Some([x, z, yaw]) = p.start {
        return Some(([x, z], yaw));
    }
    let (q, yaw, _) = match roads.route_of(p).and_then(|(id, near)| roads.road_at(id, p.s, near)) {
        Some(on) => roads.lane(&on, false),
        None => {
            let on = roads.street_at(p.p[0], p.p[1], REACH, Which::Any)?;
            roads.lane(&on, on.whole().s1 - on.s >= on.s - on.whole().s0)
        }
    };
    Some((q, yaw))
}

/// A place at the frame's point `p`, facing `yaw`: to 0.1 mm and a millionth of a degree.
fn placed(f: &S2Frame, m: &MapPlace, p: [f64; 2], yaw: f64) -> Place {
    let latlon = |x: f64, z: f64| latlon_of_xyz(f.xyz(x, z));
    let (a, b) = (latlon(p[0], p[1]), latlon(p[0] + yaw.cos(), p[1] - yaw.sin()));
    let deg = ((b[1] - a[1]) * a[0].to_radians().cos()).atan2(b[0] - a[0]).to_degrees();
    let round = |v: f64, k: f64| (v * k).round() / k;
    let point = latlon(m.p[0], m.p[1]).map(|v| round(v, 1e9));
    Place { point, ..Place::new(&m.name, &m.kind, a.map(|v| round(v, 1e9)), Some(round(deg.rem_euclid(360.0), 1e6))) }
}

/// The lists that change with `baked`, the bricks just baked from `scene` (in frame `f`, with
/// its surface) into the version folder `root`: their paths and bytes, for the bake to write
/// with its bricks, and what is said of them.
pub fn lists(root: &Path, f: &S2Frame, scene: &Scene, terrain: &Arc<SceneTerrain>, baked: &[Cell]) -> Result<(Vec<(String, Vec<u8>)>, String), String> {
    let light = Scene { roads: scene.roads.clone(), world: scene.world.clone(), ..crate::world::bare_scene(scene, "") };
    let roads = Arc::new(Whole { scene: light, terrain: terrain.clone() });
    let (mut map, mut roadless) = (Vec::new(), Vec::new());
    for p in &scene.places {
        match start(&roads, p) {
            Some((q, yaw)) => map.push(placed(f, p, q, yaw)),
            None => roadless.push(p.name.as_str()),
        }
    }
    let edits = hand(HAND)?;
    let five = |c: Cell| c.parent(crate::bricks::LIST_LEVEL);
    let own: BTreeSet<Cell> = baked.iter().map(|c| five(*c)).collect();
    // (a place starts in a brick of `baked` and lies over the edge of their level-5 cell:
    // the list beside theirs has it)
    let mut fives = own.clone();
    fives.extend(map.iter().map(|p| five(p.home())));
    let (mut files, mut said) = (Vec::new(), String::from("places:"));
    for c in fives {
        let path = root.join(List::path(c));
        let old = match std::fs::read(&path) {
            Ok(b) => List::from_bytes(&b).map_err(|e| format!("{}: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => List::default(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let starts_here = |p: &Place| five(p.home()) == c && baked.contains(&p.brick);
        if !own.contains(&c) && !old.places.iter().chain(&map).any(starts_here) {
            continue;
        }
        let new = old.rebaked(c, baked, &map, &edits);
        said += &format!(" cell {}: {} of the map, {} changes by hand;", c.token(), new.places.len(), new.edits.len());
        files.push((List::path(c), new.to_bytes()));
    }
    if !roadless.is_empty() {
        said += &format!(" no road within {REACH:.0} m of {};", roadless.join(", "));
    }
    Ok((files, said.trim_end_matches(';').to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIVA: [f64; 2] = [45.885, 10.842];
    const ARCO: [f64; 2] = [45.917, 10.886];

    fn names(l: &List) -> Vec<String> {
        l.places(&[]).into_iter().map(|p| p.name).collect()
    }

    /// A list of `v`, every brick of theirs baked.
    fn list(v: Vec<Place>, edits: &[Edit]) -> List {
        let bricks: Vec<Cell> = v.iter().map(|p| p.brick).collect();
        List::default().rebaked(five(), &bricks, &v, edits)
    }

    fn five() -> Cell {
        Cell::of_latlon(RIVA[0], RIVA[1], 5)
    }

    fn riva_and_arco() -> Vec<Place> {
        let v = vec![Place::new("Riva", "town", RIVA, Some(270.5)), Place::new("Arco", "town", ARCO, None), Place::new("Varone", "hamlet", [45.9, 10.84], Some(1.25))];
        assert_ne!(v[0].brick, v[1].brick);
        v
    }

    /// A town on the map in one brick and its start in the next is listed whichever of the
    /// two is baked, once, wherever its start moves; and the next level-5 cell's list has it
    /// not.
    #[test]
    fn a_place_over_a_bricks_edge_is_listed_once() {
        let far = Place::new("Arco", "town", ARCO, None);
        let beside = |k: f64| Place::new("", "", [RIVA[0] + k, RIVA[1]], None);
        let over = (1..60).map(|k| beside(1e-3 * k as f64)).find(|p| p.brick != beside(0.0).brick).unwrap();
        let (x, y) = (beside(0.0).brick, over.brick);
        let riva = |starts: &Place| Place { point: RIVA, ..Place::new("Riva", "town", starts.at, None) };
        for again in [x, y] {
            let l = List::default().rebaked(five(), &[again], &[riva(&over), far.clone()], &[]);
            assert_eq!(names(&l), ["Riva"], "brick {} baked", again.token());
            // (what the headers of a brick from before the lists say adds no second one)
            assert_eq!(l.places(&[Place::new("Riva", "town", RIVA, None)]).len(), 1);
            for (to, then) in [(&over, x), (&over, y), (&beside(0.0), x), (&beside(0.0), y)] {
                let l = l.clone().rebaked(five(), &[then], &[riva(to), far.clone()], &[]);
                assert_eq!(l.places, [riva(to)], "then {} baked", then.token());
            }
        }
        // (a start over the edge of the level-5 cell: in the list of the place's own)
        let there = Cell::of_latlon(38.02, 14.16, BRICK_LEVEL);
        let r = Place { brick: there, ..riva(&over) };
        assert_eq!(names(&List::default().rebaked(five(), &[there], &[r.clone()], &[])), ["Riva"]);
        assert!(names(&List::default().rebaked(there.parent(5), &[there], &[r], &[])).is_empty());
    }

    /// Two places of one name close by are two, in whatever order their bricks are baked; one
    /// whose point was moved on the map is one.
    #[test]
    fn places_of_one_name_are_told_apart_by_their_points() {
        let a = Place::new("Molini", "hamlet", RIVA, None);
        let b = (1..14).map(|k| Place::new("Molini", "suburb", [RIVA[0] + 1e-3 * k as f64, RIVA[1]], None)).find(|p| p.brick != a.brick).expect("another brick within reach");
        let two = [a.clone(), b.clone()];
        for order in [[a.brick, b.brick], [b.brick, a.brick]] {
            let l = order.iter().fold(List::default(), |l, c| l.rebaked(five(), &[*c], &two, &[]));
            assert_eq!(l.places.len(), 2);
        }
        for again in [a.brick, b.brick] {
            let l = List::default().rebaked(five(), &[a.brick], &[a.clone()], &[]).rebaked(five(), &[again], &[b.clone()], &[]);
            assert_eq!(l.places, [b.clone()]);
        }
        // (one of the two moved a little on the map, the other's brick baked for the first
        // time: both, the moved one where it is now)
        let nudged = Place::new("Molini", "hamlet", [RIVA[0] - 3e-4, RIVA[1]], None);
        assert_eq!(nudged.brick, a.brick);
        let l = List::default().rebaked(five(), &[a.brick], &[a.clone()], &[]).rebaked(five(), &[b.brick], &[nudged.clone(), b.clone()], &[]);
        assert!(l.places.len() == 2 && l.places.contains(&nudged) && l.places.contains(&b));
        // (a new name on the map and a start in another brick: once, by the new name, with
        // the bake of any of the three bricks)
        let c = Place::new("", "", ARCO, None);
        let was = Place { point: RIVA, ..Place::new("Molini", "hamlet", b.at, None) };
        let now = Place { point: RIVA, ..Place::new("Mulini", "hamlet", c.at, None) };
        for again in [a.brick, b.brick, c.brick] {
            let l = List::default().rebaked(five(), &[a.brick], &[was.clone()], &[]).rebaked(five(), &[again], &[now.clone()], &[]);
            assert_eq!(l.places, [now.clone()], "brick {} baked", again.token());
        }
    }

    /// A change that names a place where an earlier one moved it to holds, over the edge of
    /// the level-5 cell too.
    #[test]
    fn changes_by_hand_follow_one_another() {
        let to = [38.02, 14.16];
        let edits = [
            Edit::Move { name: "Riva".into(), near: RIVA, at: to, heading_deg: None },
            Edit::Stop { name: "Riva".into(), near: to, stop: false },
        ];
        let l = list(vec![Place::new("Riva", "town", RIVA, None)], &edits);
        assert_eq!(l.edits.len(), 2);
        let p = &l.places(&[])[0];
        assert!(p.at == to && !p.stop);
    }

    #[test]
    fn a_list_reads_back_and_refuses_what_it_is_not() {
        let edits = hand(
            r#"{"edits": [
            {"do": "add", "name": "Pass", "kind": "hamlet", "at": [45.9, 10.9]},
            {"do": "move", "name": "Arco", "near": [45.917, 10.886], "at": [45.92, 10.88], "heading_deg": 90.0},
            {"do": "rename", "name": "Riva", "near": [45.885, 10.842], "to": "Riva del Garda"},
            {"do": "hide", "name": "Varone", "near": [45.9, 10.84]},
            {"do": "stop", "name": "Pass", "near": [45.9, 10.9], "stop": true}]}"#,
        )
        .unwrap();
        assert_eq!(edits.len(), 5);
        let l = list(riva_and_arco(), &edits);
        let b = l.to_bytes();
        assert_eq!(List::from_bytes(&b).unwrap(), l);
        let empty = List::default();
        assert_eq!(List::from_bytes(&empty.to_bytes()).unwrap(), empty);
        let text = String::from_utf8(b.clone()).unwrap();
        assert!(List::from_bytes(&b[..b.len() - 4]).is_err());
        assert!(List::from_bytes(text.replace("\"format\": 1", "\"format\": 2").as_bytes()).unwrap_err().contains("format 2"));
        // (a brick is a cell of the bricks' level)
        let brick = l.places[0].brick;
        assert!(List::from_bytes(text.replace(&brick.token(), &brick.parent(9).token()).as_bytes()).is_err());
        assert!(hand(r#"{"edits": [{"do": "hide", "name": "Riva"}]}"#).is_err(), "no point: which Riva?");
        assert!(hand(r#"{"edits": [{"do": "hide", "name": "Riva", "near": [1, 2], "too": 1}]}"#).is_err());
        assert!(List::path(brick.parent(5)).starts_with("osm/5/"));
    }

    #[test]
    fn the_hand_file_adds_moves_renames_and_hides() {
        let near = |n: &str, near| (n.to_string(), near);
        let ((riva, r), (arco, a)) = (near("Riva", RIVA), near("Arco", ARCO));
        let there = [45.92, 10.88];
        let edits = vec![
            Edit::Add { name: "Pass".into(), kind: "village".into(), at: [45.87, 10.9], heading_deg: Some(10.0) },
            Edit::Move { name: arco, near: a, at: there, heading_deg: Some(90.0) },
            Edit::Rename { name: riva.clone(), near: r, to: "Riva del Garda".into() },
            Edit::Stop { name: "Riva del Garda".into(), near: r, stop: false },
            Edit::Hide { name: "Varone".into(), near: [45.9, 10.84] },
            // (one of that name, but 97 km off: another place)
            Edit::Hide { name: "Pass".into(), near: [45.0, 10.9] },
        ];
        let l = list(riva_and_arco(), &edits);
        let v = l.places(&[]);
        let of = |n: &str| v.iter().find(|p| p.name == n);
        assert_eq!(v.len(), 3, "{v:?}");
        assert_eq!(of("Pass").unwrap(), &Place::new("Pass", "village", [45.87, 10.9], Some(10.0)));
        assert_eq!(of("Arco").unwrap(), &Place { point: ARCO, ..Place::new("Arco", "town", there, Some(90.0)) }, "moved, with the brick it is in now");
        assert!(!of("Riva del Garda").unwrap().stop && of("Arco").unwrap().stop);
        assert!(of("Riva").is_none() && of("Varone").is_none());
        // Baked again, the changes hold and are not made twice; taken out of the hand file,
        // they are gone, also for bricks not baked again.
        let brick = l.places[0].brick;
        let map: Vec<Place> = riva_and_arco();
        assert_eq!(l.clone().rebaked(five(), &[brick], &map, &edits).places(&[]), v);
        let mut plain = names(&l.rebaked(five(), &[brick], &map, &[]));
        plain.sort();
        assert_eq!(plain, ["Arco", "Riva", "Varone"]);
    }

    #[test]
    fn a_few_bricks_baked_again_keep_the_rest() {
        let all = riva_and_arco();
        let l = list(all.clone(), &[]);
        // Riva's brick baked again: a new name there; the map's window also saw Arco,
        // changed, whose brick is not baked.
        let mut map = vec![Place::new("Riva Nuova", "town", RIVA, None), Place { stop: false, ..all[1].clone() }];
        let new = l.clone().rebaked(five(), &[all[0].brick], &map, &[]);
        assert!(new.places.contains(&all[1]), "Arco as it was");
        assert!(names(&new).contains(&"Riva Nuova".to_string()) && !names(&new).contains(&"Riva".to_string()));
        // Gone from the map: gone from the list, its brick's neighbours kept.
        map.clear();
        let gone = l.rebaked(five(), &[all[0].brick], &map, &[]);
        assert!(!names(&gone).contains(&"Riva".to_string()) && gone.places.contains(&all[1]));
    }

    /// A folder baked before places were listed, one brick of it baked again: the others'
    /// places are the headers', a change by hand holds for them too, and what the new list
    /// answers for is not taken from the headers.
    #[test]
    fn bricks_a_list_does_not_answer_for_keep_their_headers_places() {
        let all = riva_and_arco();
        let rename = Edit::Rename { name: "Arco".into(), near: ARCO, to: "Arco di Trento".into() };
        let gone = Place::new("Gone", "town", RIVA, None);
        let l = List::default().rebaked(five(), &[all[0].brick], &all, &[rename]);
        assert_eq!(names(&l), ["Riva"]);
        let mut headers = all.clone();
        headers.push(gone);
        let v: Vec<String> = l.places(&headers).into_iter().map(|p| p.name).collect();
        assert!(v.contains(&"Arco di Trento".into()) && v.contains(&"Varone".into()) && v.contains(&"Riva".into()), "{v:?}");
        assert_eq!(v.len(), 3, "{v:?}");
    }

    /// A bake over the border of two level-5 cells: each list takes its own.
    #[test]
    fn a_list_takes_only_its_own_cells_places() {
        let v = vec![Place::new("Riva", "town", RIVA, None), Place::new("Finale", "village", [38.02, 14.16], None)];
        let bricks = [v[0].brick, v[1].brick];
        assert_ne!(five(), bricks[1].parent(5));
        assert_eq!(names(&List::default().rebaked(five(), &bricks, &v, &[])), ["Riva"]);
        assert_eq!(names(&List::default().rebaked(bricks[1].parent(5), &bricks, &v, &[])), ["Finale"]);
    }

    #[test]
    fn the_order_is_the_same_whatever_the_list_was_made_from() {
        let mut v = riva_and_arco();
        let a = list(v.clone(), &[]);
        v.reverse();
        assert_eq!(list(v.clone(), &[]).to_bytes(), a.to_bytes());
        // (one more leaves the others' order)
        v.push(Place::new("Nago", "village", [45.876, 10.89], None));
        let mut more = names(&list(v, &[]));
        more.retain(|n| n != "Nago");
        assert_eq!(more, names(&a));
    }

    /// The hand file in the repository reads, and each change it makes to a place says which.
    #[test]
    fn the_hand_file_reads() {
        hand(HAND).unwrap();
    }
}

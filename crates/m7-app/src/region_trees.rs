//! What the places' files of a set say of the trees of one region (`overrides::Places`), in the region's own metres:
//! the areas that give shares of the kinds, and the trees given one by one. A list is read when a brick that it
//! reaches is joined ([`Region::trees`]).

use crate::area_look::{local, near, size};
use crate::overrides::Places;
use m7_scene::join::{self, TreeArea, TreeList, Trees};
use m7_scene::s2cell::{xyz_of_latlon, Cell};
use m7_scene::s2frame::S2Frame;
use m7_scene::tree_rules::On;
use m7_scene::world::grow;
use std::sync::Arc;

pub(crate) struct Region {
    places: Arc<Places>,
    frame: S2Frame,
    /// Largest first.
    areas: Vec<TreeArea>,
    /// Each list's number among the places', and its outline [m].
    lists: Vec<(usize, Vec<[f64; 2]>)>,
}

/// Whether an outline's box meets the box [x0, x1, z0, z1].
fn reaches(outline: &[[f64; 2]], b: [f64; 4]) -> bool {
    let span = |k: usize| outline.iter().map(|p| p[k]).fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(v), s.1.max(v)));
    let (x, z) = (span(0), span(1));
    x.0 <= b[1] && x.1 >= b[0] && z.0 <= b[3] && z.1 >= b[2]
}

impl Region {
    /// What `places` say of the region of level-5 cell `home`, in its frame. (And of what lies beside it: a brick at its
    /// side has the trees over the line.) An outline's sides are straight in these metres.
    pub fn of(home: Cell, frame: S2Frame, places: Arc<Places>) -> Region {
        // (to a square metre, as the ground's look has it: of two as large the later one has the word)
        let mut order: Vec<_> = places.rules.areas.iter().filter(|a| near(&a.outline, home)).collect();
        order.sort_by_key(|a| -size(&a.outline).round() as i64);
        let areas = order.iter().map(|a| TreeArea { shares: a.shares.clone(), to: a.to.clone(), any: a.on == On::Any, outline: local(&a.outline, &frame) }).collect();
        let lists = places.trees.iter().enumerate().filter(|(_, t)| near(&t.outline, home)).map(|(n, t)| (n, local(&t.outline, &frame))).collect();
        Region { places, frame, areas, lists }
    }

    /// What reaches brick `c` or its margin. An error names every list that did not answer.
    pub fn trees(&self, c: Cell) -> Result<Trees, String> {
        let b = grow(self.frame.bbox(c), join::MARGIN);
        let (mut lists, mut silent) = (Vec::new(), Vec::new());
        for (n, outline) in self.lists.iter().filter(|l| reaches(&l.1, b)) {
            match self.places.list(*n) {
                Err(e) => silent.push(e),
                // (it has said why)
                Ok(None) => {}
                Ok(Some(all)) => {
                    let one = |t: &m7_scene::tree_rules::Listed| (self.frame.local_of(xyz_of_latlon(t.at[0], t.at[1])), t.height, t.kind);
                    lists.push(TreeList { outline: outline.clone(), trees: all.iter().map(one).collect() });
                }
            }
        }
        if !silent.is_empty() {
            return Err(silent.join("; "));
        }
        Ok(Trees { areas: self.areas.iter().filter(|a| reaches(&a.outline, b)).cloned().collect(), lists })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::landmarks::tests::latlon;
    use crate::made::{cell, middle};
    use crate::overrides::tests::places;
    use crate::world_bricks::Bricks;
    use m7_scene::overrides::Part;

    type P2 = [f64; 2];

    /// A box as an outline, its corners `a` and `b` [m] east and south of the made-up brick's middle.
    fn boxed(a: P2, b: P2) -> String {
        let corner = |x: f64, z: f64| {
            let p = latlon([x, z]);
            format!("({:.9}, {:.9})", p[0], p[1])
        };
        format!("[{}, {}, {}, {}]", corner(a[0], a[1]), corner(b[0], a[1]), corner(b[0], b[1]), corner(a[0], b[1]))
    }

    fn rules(areas: &[(&str, &str, String)]) -> String {
        let one = |(label, more, outline): &(&str, &str, String)| format!("(label: \"{label}\", {more}, outline: {outline})");
        format!("(drawn_from: \"a test\", areas: [{}])", areas.iter().map(one).collect::<Vec<_>>().join(","))
    }

    fn region(files: Vec<(Part, &'static str, Option<Vec<u8>>)>) -> (Region, Arc<std::sync::Mutex<Vec<String>>>) {
        let (p, faults, asked) = places(files);
        assert!(faults.is_empty(), "{faults:?}");
        (Region::of(cell().parent(5), m7_open_format::frame_of(cell()), Arc::new(p)), asked)
    }

    /// The areas come largest first, of two as large the later one last, in the region's metres.
    #[test]
    fn the_smallest_area_comes_last() {
        let all = rules(&[
            ("small", "kinds: { \"olive\": 100 }", boxed([-10.0, -10.0], [10.0, 10.0])),
            ("large", "kinds: { \"cypress\": 25 }, to_m: { \"cypress\": 9.5 }, on: Any", boxed([-400.0, -300.0], [400.0, 300.0])),
            ("as small", "kinds: { \"palm\": 100 }", boxed([-10.0, -10.0], [10.0, 10.0])),
        ]);
        let (r, _) = region(vec![(Part::Ours, "trees.ron", Some(all.into()))]);
        let t = r.trees(cell()).unwrap();
        assert_eq!(t.areas.iter().map(|a| (a.shares.clone(), a.to.clone(), a.any)).collect::<Vec<_>>(), [(vec![(2, 0.25)], vec![(2, 9.5)], true), (vec![(6, 1.0)], vec![], false), (vec![(8, 1.0)], vec![], false)]);
        let m = middle(cell());
        let near = |p: P2, x: f64, z: f64| (p[0] - m[0] - x).hypot(p[1] - m[1] - z) < 0.01;
        assert!(near(t.areas[0].outline[0], -400.0, -300.0) && near(t.areas[0].outline[2], 400.0, 300.0), "{:?}", t.areas[0].outline);
    }

    /// One that no corner has near the region is there when it goes round it, and is not when it lies elsewhere.
    #[test]
    fn an_area_as_large_as_a_country_reaches_the_region_in_it() {
        let p = latlon([0.0, 0.0]);
        let wide = |lat: f64, lon: f64| format!("[({}, {}), ({}, {}), ({}, {}), ({}, {})]", lat - 14.0, lon - 14.0, lat - 14.0, lon + 14.0, lat + 14.0, lon + 14.0, lat + 14.0, lon - 14.0);
        let of = |outline: String| {
            let (r, _) = region(vec![(Part::Ours, "trees.ron", Some(rules(&[("a country", "kinds: { \"olive\": 5 }", outline)]).into()))]);
            r.trees(cell()).unwrap().areas.len()
        };
        assert_eq!((of(wide(p[0], p[1])), of(wide(p[0] - 40.0, p[1]))), (1, 0));
    }

    const LIST: &str = "grove.tsv";

    fn grove(a: P2, b: P2) -> String {
        format!("(drawn_from: \"a test\", trees: [(label: \"a grove\", list: \"{LIST}\", outline: {})])", boxed(a, b))
    }

    /// The text of a list of trees, their places [m] from the made-up brick's middle.
    fn list(trees: &[(P2, f64, &str)]) -> String {
        let one = |(p, h, kind): &(P2, f64, &str)| {
            let p = latlon(*p);
            format!("{:.9}\t{:.9}\t{h}\t{kind}\n", p[0], p[1])
        };
        format!("lat\tlon\theight\tkind\n{}", trees.iter().map(one).collect::<String>())
    }

    /// A brick that a list reaches reads it, and no other brick does. An unanswered one is an error, which the areas do not hide.
    #[test]
    fn a_brick_reads_the_lists_that_reach_it() {
        let text = list(&[([5.0, 7.0], 6.5, "olive"), ([90.0, 7.0], 6.5, "olive")]);
        let of = |list: Option<Vec<u8>>| region(vec![(Part::Open, "grove.ron", Some(grove([-50.0, -50.0], [50.0, 50.0]).into())), (Part::Open, LIST, list)]);
        let (r, asked) = of(Some(text.into()));
        let far = cell().neighbours()[0].unwrap();
        assert!(r.trees(far).unwrap() == join::Trees::default() && asked.lock().unwrap().len() == 1, "a brick out of reach asks for it");
        let t = r.trees(cell()).unwrap();
        assert_eq!((t.lists.len(), asked.lock().unwrap().len()), (1, 2));
        let (p, height, kind) = t.lists[0].trees[0];
        let m = middle(cell());
        assert!((p[0] - m[0] - 5.0).hypot(p[1] - m[1] - 7.0) < 0.01 && (height, kind) == (6.5, 6));
        let e = of(None).0.trees(cell()).unwrap_err();
        assert!(e.contains(LIST) && e.contains("no connection"), "{e}");
    }

    /// Writes files into the overrides of the set at `root`.
    pub(crate) fn put(root: &std::path::Path, files: &[(&str, String)]) {
        for (rel, text) in files {
            let at = root.join("overrides").join(rel);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
        m7_scene::overrides::write_lists(&root.join("overrides")).unwrap();
    }

    /// How many trees of each kind the made-up brick of the set at `root` has within 200 m of its middle.
    fn kinds(root: &std::path::Path) -> [usize; 10] {
        let full = Bricks::open_uncached(root).unwrap().full(cell()).unwrap();
        let m = middle(cell());
        let near = |t: &&m7_scene::format::Tree| (t.p[0] as f64 - m[0]).abs() < 200.0 && (t.p[2] as f64 - m[1]).abs() < 200.0;
        std::array::from_fn(|k| full.scene.trees.iter().filter(near).filter(|t| t.kind as usize == k).count())
    }

    /// On a hillside the game strews olive crowns over an orchard, and none among vines. The vines' leaves are a mesh of the
    /// brick's picture, with their places on their own.
    #[test]
    fn no_olives_among_the_vines() {
        use m7_osm_format::{grows, key, land, Brick, Land, Tags};
        let m = middle(cell());
        let ring = [[-150.0, -150.0], [150.0, -150.0], [150.0, 150.0], [-150.0, 150.0]].map(|p: [f64; 2]| [0, 1].map(|k| ((m[k] + p[k]) * 100.0).round() as i32));
        let olives = |vines: bool| {
            let mut tags = Tags::default();
            tags.say(key::GROWS, vines.then_some(grows::VINES));
            let map = Brick { land: vec![Land { kind: land::ORCHARD, tags, rings: vec![ring.to_vec()] }], ..Default::default() };
            let root = crate::world_folders::set_of(if vines { "slope-vines" } else { "slope-orchard" }, map, crate::made::ground(cell(), |p| Some(80.0 + 0.3 * (p[0] - m[0])), |_| 0.0, |_| None));
            let b = crate::brick_pictures::Pictures::open_uncached(&root).unwrap();
            let c = b.frame.cell(m[0], m[1], crate::world_bricks::CHUNK_LEVEL);
            let o = b.chunk(c, m7_scene::picture::Kind::ChunkFull).unwrap();
            let origin = crate::world_bake::build_origin(&b.frame, c);
            // (the picture reaches past the field, over wild ground)
            let inside = |v: bevy::math::Vec3| (v.x as f64 + origin[0] - m[0]).abs() < 140.0 && (v.z as f64 + origin[1] - m[1]).abs() < 140.0;
            let n = o.calls.iter().filter(|c| matches!(crate::road_view::Call::from_words(c.kind, &c.words), Some(crate::road_view::Call::Olive { base, .. }) if inside(base))).count();
            let drawn = crate::world_view::whole_read(&b, o, origin, "");
            let leaves: Vec<_> = drawn.1.iter().filter(|p| p.0 == crate::leaves_view::LAYER_LEAVES).collect();
            assert_eq!(leaves.len(), usize::from(vines));
            assert!(leaves.iter().all(|p| p.1.attribute(bevy::mesh::Mesh::ATTRIBUTE_UV_0).is_some_and(|u| u.len() == 3 * p.2)));
            std::fs::remove_dir_all(root).unwrap();
            n
        };
        assert!(olives(false) > 20, "{} in the orchard", olives(false));
        assert_eq!(olives(true), 0);
    }

    /// The whole way from the files to the brick's scene, and to its pictures without a model of the kind.
    #[test]
    fn a_set_has_the_trees_its_files_give_it() {
        use crate::overrides::tests::wooded;
        let near = |more: &str| rules(&[("round about", more, boxed([-200.0, -200.0], [200.0, 200.0]))]);
        let bare = wooded("rules-none");
        let today = kinds(&bare);
        assert!(today[0] > 30 && today.iter().sum::<usize>() == today[0], "{today:?}");
        // (the map calls that ground no wood)
        let woods = wooded("rules-woods");
        put(&woods, &[("ours/trees.ron", near("kinds: { \"olive\": 100 }"))]);
        assert_eq!(kinds(&woods), today);
        let any = wooded("rules-any");
        put(&any, &[("ours/trees.ron", near("kinds: { \"olive\": 100 }, on: Any"))]);
        assert_eq!(kinds(&any)[6], today[0]);
        let b = crate::brick_pictures::Pictures::open_uncached(&any).unwrap();
        let q = middle(cell());
        let c = b.frame.cell(q[0], q[1], crate::world_bricks::CHUNK_LEVEL);
        let o = b.chunk(c, m7_scene::picture::Kind::ChunkFull).unwrap();
        let olives = o.calls.iter().filter(|c| matches!(crate::road_view::Call::from_words(c.kind, &c.words), Some(crate::road_view::Call::Tree { tr, .. }) if tr.kind == 6)).count();
        assert!(olives > 0 && b.overrides().trees.is_empty());
        let drawn = crate::world_view::whole_read(&b, o, crate::world_bake::build_origin(&b.frame, c), "");
        assert!(!drawn.1.is_empty());
        let one = wooded("rules-list");
        put(&one, &[("open/grove.ron", grove([-200.0, -200.0], [200.0, 200.0])), ("open/grove.tsv", list(&[([100.0, 100.0], 8.5, "palm")]))]);
        let mut want = [0; 10];
        want[8] = 1;
        assert_eq!(kinds(&one), want);
        for root in [bare, woods, any, one] {
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    /// The made-up area in the game (`tools/test-made-up-area.sh` bakes it): with its overrides the one tree of its heights is
    /// an olive and the listed ones stand, each in every brick within whose margin it lies; without them it is round and alone.
    #[test]
    #[ignore = "reads the made-up area's bricks: M7_MADE_UP and M7_MADE_UP_PLAIN"]
    fn the_made_up_village_has_its_trees() {
        let area = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/made-up-area/expected.json");
        let want: serde_json::Value = serde_json::from_slice(&std::fs::read(area).unwrap()).unwrap();
        let want = &want["trees"];
        let at = |v: &serde_json::Value| [0, 1].map(|k| v[k].as_f64().unwrap());
        let kind = |v: &serde_json::Value| m7_scene::format::tree_kind(v.as_str().unwrap()).unwrap();
        let listed: Vec<(P2, f32, u8)> = want["list"].as_array().unwrap().iter().map(|t| (at(&t["at"]), t["height"].as_f64().unwrap() as f32, kind(&t["kind"]))).collect();
        let level = crate::world_bricks::BRICK_LEVEL;
        let homes: std::collections::BTreeSet<Cell> = listed.iter().map(|t| Cell::of_latlon(t.0[0], t.0[1], level)).collect();
        assert_eq!(homes.len(), 2, "the grove lies over the line between two bricks");
        for (set, there) in [("M7_MADE_UP", true), ("M7_MADE_UP_PLAIN", false)] {
            let root = std::path::PathBuf::from(std::env::var(set).expect(set));
            let near = |c: Cell, p: P2, by: f64| {
                let b = crate::world_bricks::of(&root, c).unwrap();
                let q = b.frame.local_of(xyz_of_latlon(p[0], p[1]));
                let trees = b.full(c).unwrap().scene.trees.clone();
                let near: Vec<_> = trees.into_iter().filter(|t| (t.p[0] as f64 - q[0]).hypot(t.p[2] as f64 - q[1]) < by).collect();
                (near, join::known(c)(q))
            };
            let p = at(&want["olive"]);
            let (one, _) = near(Cell::of_latlon(p[0], p[1], level), p, 4.0);
            assert_eq!(one.iter().map(|t| t.kind).collect::<Vec<_>>(), [if there { 6 } else { 0 }], "{set}");
            for (p, height, kind) in &listed {
                for c in &homes {
                    let (got, known) = near(*c, *p, 0.2);
                    let want: &[(f32, u8)] = if there && known { &[(*height, *kind)] } else { &[] };
                    assert_eq!(got.iter().map(|t| (t.height, t.kind)).collect::<Vec<_>>(), want, "{set}, {}", c.token());
                }
            }
        }
    }
}

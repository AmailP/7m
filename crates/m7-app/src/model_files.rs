//! The game's own car models: where each lies, and the commands that write them to a folder
//! (`--export-car`, `--export-models`). A car's file lies in its folder with its `car.ron`
//! (`assets/cars/<key>/<key>.glb`, read by `car_files`), a vehicle's that is only parked too; a car is
//! parked from its one file. The figures in the cars' seats (`PEOPLE`), of `assets/models`, are
//! compiled in, on every platform and in the web build. All are what every run draws
//! (`models::install`), read by the code that reads a folder's.
//!
//! They are the cars as modelled, built from their sources in `models/` (`models/README.md`).
//! The van's is still the model once built in code, and a test holds it to that.
//! `packaging/models.txt` lists the checksums.

use crate::cars::CarKind;
use crate::vehicles::VehicleKind;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

macro_rules! file {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/models/", $name))
    };
}

/// A driven car's file, `<key>.glb` in its own folder (`car_files`).
pub fn car(kind: CarKind) -> &'static [u8] {
    &kind.folder().model
}

/// The figures' files, `people/<name>`, in name order: each file's name and its bytes.
pub const PEOPLE: [(&str, &[u8]); 1] = [("figure.glb", file!("people/figure.glb"))];

/// Write a file of the game's to `path`, byte for byte, its folder made if needed.
#[cfg(not(target_arch = "wasm32"))]
fn save(bytes: &[u8], path: &Path) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    std::fs::write(path, bytes).map_err(fail)?;
    println!("{}: {} bytes, the game's own file", path.display(), bytes.len());
    Ok(())
}

/// The vehicles that are only parked, with their files.
fn only_parked() -> impl Iterator<Item = (VehicleKind, &'static [u8])> {
    VehicleKind::all().filter_map(|k| Some((k, k.folder().model.as_ref()?.1.as_slice())))
}

/// The names that `--export-car` takes: every car, then every vehicle that is only parked.
pub fn names() -> Vec<String> {
    let cars = CarKind::all().map(|k| k.key().to_string());
    cars.chain(only_parked().map(|(k, _)| k.name().to_string())).collect()
}

/// The export options of a checked command line, carried out (None: none given). `--export-models`
/// writes the folder that `--models` reads (`models::load_over`).
#[cfg(not(target_arch = "wasm32"))]
pub fn from_args(args: &[String]) -> Option<Result<(), String>> {
    let one = crate::cli::value_and_file(args, "--export-car");
    let all = crate::cli::value(args, "--export-models");
    if one.is_none() && all.is_none() {
        return None;
    }
    let run = || {
        if let Some((what, out)) = one {
            let driven = CarKind::parse(&what).map(car);
            let parked = || only_parked().find(|(k, _)| Some(*k) == VehicleKind::parse(&what)).map(|(_, bytes)| bytes);
            let bytes = driven.or_else(parked).ok_or_else(|| format!("unknown car '{what}'"))?;
            save(bytes, Path::new(&out))?;
        }
        if let Some(dir) = all {
            let to = |folder: &str, name: &str| Path::new(&dir).join(folder).join(format!("{name}.glb"));
            for k in CarKind::all() {
                save(car(k), &to("cars", k.key()))?;
            }
            for (k, bytes) in only_parked() {
                save(bytes, &to("parked", k.name()))?;
            }
        }
        Ok(())
    };
    Some(run())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::glb;
    use crate::model_contract as contract;
    use crate::model_export::{driven_scene, parked_scene};
    use crate::models::{built_in, read};
    use crate::vehicles::{self, PALETTE};
    use serde_json::Value;
    use std::collections::HashSet;

    /// The file of a kind that is only parked.
    fn parked(kind: VehicleKind) -> Option<&'static [u8]> {
        Some(&kind.folder().model.as_ref()?.1)
    }

    /// Every model as the export writes it: its name under a models folder
    /// and its scene.
    fn all() -> Vec<(String, glb::Scene)> {
        let cars = CarKind::ALL.map(|k| (format!("cars/{}.glb", k.key()), driven_scene(k)));
        let kinds =
            VehicleKind::ALL.map(|k| (format!("parked/{}.glb", k.name()), parked_scene(k, 0)));
        cars.into_iter().chain(kinds).collect()
    }

    /// The files here that are still the model built in code: the van's.
    const FROM_CODE: [VehicleKind; 1] = [VehicleKind::Berta];

    /// The files of `FROM_CODE` are the models built in code, as the export writes them now: the same to the
    /// bit where they were made (macOS on ARM), but for what the card writes into the kept file (`model_cards_tests`). Elsewhere the system's maths library may round
    /// the last digit of a sine another way, so there the same model, a rounding apart, is asked
    /// for (`alike`).
    #[test]
    fn the_files_are_the_export() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let made_here = cfg!(all(target_os = "macos", target_arch = "aarch64"));
        let mut old = Vec::new();
        for kind in FROM_CODE {
            let name = format!("parked/{}.glb", kind.name());
            let here = parked(kind).expect("a kind built in code has its own file");
            let fresh = glb::write(&parked_scene(kind, 0));
            if apart(here) != apart(&fresh) && (made_here || !alike(&name, here, &fresh)) {
                old.push(name);
            }
        }
        assert!(
            old.is_empty(),
            "not what the export writes now: {old:?} (the van's body in \
             vehicles/in_code.rs is held by its hash: it is not edited)"
        );
    }

    /// A file's text without what the card writes into it, and its numbers.
    fn apart(file: &[u8]) -> (Value, &[u8]) {
        let length = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
        let (text, numbers) = file[20..].split_at(length);
        let mut text: Value = serde_json::from_slice(text).unwrap();
        let asset = text["asset"].as_object_mut().unwrap();
        asset.remove("copyright");
        asset.remove("extras");
        (text, numbers)
    }

    /// The same model, a rounding apart. Compared, in the files' order:
    /// - the root's custom properties, and of each node its name, place (0.01 mm), turn
    ///   (0.001 rad), custom properties and camera (field of view, aspect, near plane);
    /// - of each triangle its corners (0.01 mm), normals, colours (the corner's own, and with
    ///   the material's) and material: its name, its kind (which share of the paint, glass or
    ///   fixed), colour, roughness, and whether it is blended and two-sided.
    ///
    /// Numbers without a figure here are within 0.00001, normals within 0.001. Not compared:
    /// materials that no triangle has, and names of meshes and cameras, which nothing reads.
    fn alike(name: &str, a: &[u8], b: &[u8]) -> bool {
        let contract = (CarKind::ALL.iter())
            .find(|k| name == format!("cars/{}.glb", k.key()))
            .map(|k| contract::driven(*k))
            .or_else(|| {
                let mut kinds = VehicleKind::ALL.iter();
                let kind = kinds.find(|k| name == format!("parked/{}.glb", k.name()))?;
                Some(contract::parked(*kind))
            })
            .unwrap();
        let of = |bytes: &[u8]| {
            let f = read(name, bytes, &contract).unwrap_or_else(|e| panic!("{e}"));
            (f, gltf::Gltf::from_slice(bytes).unwrap())
        };
        let ((a, a_doc), (b, b_doc)) = (of(a), of(b));
        let near = |a: &[f32], b: &[f32], off: f32| {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= off)
        };
        let material = |i: usize, j: usize| {
            let (x, y) = (&a.materials[i], &b.materials[j]);
            let file = |d: &gltf::Gltf, i: usize| {
                let m = d.materials().nth(i).unwrap();
                let name = m.name().unwrap_or_default().to_string();
                (name, m.alpha_mode(), m.double_sided())
            };
            x.is == y.is
                && near(&x.colour, &y.colour, 1e-5)
                && near(&[x.roughness], &[y.roughness], 1e-5)
                && file(&a_doc, i) == file(&b_doc, j)
                && same_data(&x.extras, &y.extras)
        };
        let camera = |d: &gltf::Gltf, node: &str| -> Option<Vec<f32>> {
            let n = d.nodes().find(|n| n.name() == Some(node))?;
            Some(match n.camera()?.projection() {
                gltf::camera::Projection::Perspective(p) => {
                    vec![p.yfov(), p.aspect_ratio().unwrap_or(0.0), p.znear()]
                }
                gltf::camera::Projection::Orthographic(_) => Vec::new(),
            })
        };
        let same_camera = |node: &str| match (camera(&a_doc, node), camera(&b_doc, node)) {
            (Some(x), Some(y)) => near(&x, &y, 1e-5),
            (x, y) => x == y,
        };
        a.nodes.len() == b.nodes.len()
            && same_data(&a.extras, &b.extras)
            && a.nodes.iter().zip(&b.nodes).all(|(x, y)| {
                let (p, q) = (&x.mesh, &y.mesh);
                // (Few pairs of materials, many triangles.)
                let pairs: HashSet<_> = p.material.iter().zip(&q.material).collect();
                x.name == y.name
                    && x.at.translation.distance(y.at.translation) <= 1e-5
                    && x.at.rotation.angle_between(y.at.rotation) <= 1e-3
                    && same_data(&x.extras, &y.extras)
                    && same_camera(&x.name)
                    && near(p.pos.as_flattened(), q.pos.as_flattened(), 1e-5)
                    && near(p.nor.as_flattened(), q.nor.as_flattened(), 1e-3)
                    && near(p.col.as_flattened(), q.col.as_flattened(), 1e-5)
                    && near(p.own.as_flattened(), q.own.as_flattened(), 1e-5)
                    && p.material.len() == q.material.len()
                    && pairs.into_iter().all(|(i, j)| material(*i, *j))
            })
    }

    /// The same custom properties, their numbers within 0.00001.
    fn same_data(a: &Option<Value>, b: &Option<Value>) -> bool {
        fn same(a: &Value, b: &Value) -> bool {
            match (a, b) {
                (Value::Number(x), Value::Number(y)) => {
                    let of = |n: &serde_json::Number| n.as_f64().unwrap();
                    (of(x) - of(y)).abs() <= 1e-5
                }
                (Value::Array(x), Value::Array(y)) => {
                    x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y))
                }
                (Value::Object(x), Value::Object(y)) => {
                    let has = |k: &String, x: &Value| y.get(k).is_some_and(|y| same(x, y));
                    x.len() == y.len() && x.iter().all(|(k, x)| has(k, x))
                }
                _ => a == b,
            }
        }
        match (a, b) {
            (Some(a), Some(b)) => same(a, b),
            _ => a == b,
        }
    }

    /// The looser comparison takes a rounding and nothing more.
    #[test]
    fn alike_is_a_rounding() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        type Edit = fn(&mut glb::Scene);
        let berta = |edit: Edit| {
            let mut s = parked_scene(VehicleKind::Berta, 0);
            edit(&mut s);
            glb::write(&s)
        };
        let here = berta(|_| ());
        let rounded = berta(|s| s.meshes[0].primitives[0].pos[0][1] += 2e-6);
        assert!(alike("parked/berta.glb", &here, &rounded));
        /// The first material of the van's body that is a colour of its own.
        fn fixed(s: &glb::Scene) -> usize {
            let is = |p: &glb::Primitive| contract::material(&s.materials[p.material].name);
            let mut all = s.meshes[0].primitives.iter();
            let one = all.find(|p| is(p) == Ok(contract::MaterialIs::Fixed));
            one.unwrap().material
        }
        let edits: [(&str, Edit); 5] = [
            ("a corner 1 mm off", |s| {
                s.meshes[0].primitives[0].pos[0][1] += 1e-3
            }),
            ("a fixed colour made paint, the same colour", |s| {
                let from = fixed(s);
                let m = &s.materials[from];
                let paint = glb::Material {
                    name: "paint_099".into(),
                    ..m.clone()
                };
                s.materials.push(paint);
                let new = s.materials.len() - 1;
                let mut all = s.meshes[0].primitives.iter_mut();
                all.find(|p| p.material == from).unwrap().material = new;
            }),
            ("another roughness", |s| {
                let i = fixed(s);
                s.materials[i].roughness += 0.01;
            }),
            ("a renamed material", |s| {
                let i = fixed(s);
                s.materials[i].name = "c_123456".into();
            }),
            ("a node with data of its own", |s| {
                let i = s.nodes.iter().position(|n| n.name == "body").unwrap();
                s.nodes[i].extras = Some(serde_json::json!({ "a": 1 }));
            }),
        ];
        for (what, edit) in edits {
            assert!(!alike("parked/berta.glb", &here, &berta(edit)), "{what}");
        }

        let paciosa = |edit: Edit| {
            let mut s = driven_scene(CarKind::Paciosa);
            edit(&mut s);
            glb::write(&s)
        };
        let (name, here) = ("cars/paciosa.glb", paciosa(|_| ()));
        assert!(alike(name, &here, &here));
        let wider = paciosa(|s| s.cameras[0].yfov += 0.01);
        assert!(!alike(name, &here, &wider), "another field of view");
        let data = paciosa(|s| {
            let root = s.nodes.iter_mut().find(|n| n.parent.is_none()).unwrap();
            let map = root.extras.as_mut().unwrap().as_object_mut().unwrap();
            map.insert("more".into(), true.into());
        });
        assert!(!alike(name, &here, &data), "the root's data");
    }

    /// Every number of the 13 models, written and read as the game reads it,
    /// has the bits of the f32 it was written from: the places, turns, colours, cameras and
    /// properties, which are text in the file (`glb`'s shortest), and the corners, which are
    /// not. So nothing moves by being written.
    #[test]
    fn every_number_comes_back_to_the_bit() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        /// The numbers in a node's properties, in order.
        fn numbers(v: &Value, out: &mut Vec<f32>) {
            match v {
                Value::Number(n) => out.push(n.as_f64().unwrap() as f32),
                Value::Array(a) => a.iter().for_each(|v| numbers(v, out)),
                Value::Object(o) => o.values().for_each(|v| numbers(v, out)),
                _ => {}
            }
        }
        let (mut files, mut count) = (0, 0);
        for (name, s) in all() {
            let mut same = |what: &str, got: &[f32], want: &[f32]| {
                let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
                assert!(bits(got) == bits(want), "{name}: {what}");
                count += got.len();
            };
            let bytes = glb::write(&s);
            let file = gltf::Gltf::from_slice(&bytes).unwrap();
            assert_eq!(file.nodes().count(), s.nodes.len());
            for (n, want) in file.nodes().zip(&s.nodes) {
                let (t, r, scale) = n.transform().decomposed();
                // (-0 is written as 0.)
                let plain = |v: &[f32]| v.iter().map(|x| x + 0.0).collect::<Vec<f32>>();
                same(&want.name, &plain(&t), &plain(&want.translation));
                same(&want.name, &plain(&r), &plain(&want.rotation));
                same(&want.name, &scale, &want.scale);
                let (mut got, mut data) = (Vec::new(), Vec::new());
                if let Some(text) = n.extras() {
                    numbers(&serde_json::from_str(text.get()).unwrap(), &mut got);
                }
                want.extras.iter().for_each(|v| numbers(v, &mut data));
                same(&want.name, &got, &data);
            }
            assert_eq!(file.materials().count(), s.materials.len());
            for (m, want) in file.materials().zip(&s.materials) {
                let m = m.pbr_metallic_roughness();
                same(&want.name, &m.base_color_factor(), &want.colour);
                same(&want.name, &[m.roughness_factor()], &[want.roughness]);
            }
            assert_eq!(file.cameras().count(), s.cameras.len());
            for (c, want) in file.cameras().zip(&s.cameras) {
                let gltf::camera::Projection::Perspective(p) = c.projection() else {
                    panic!("{name}: {}", want.name)
                };
                let got = [p.yfov(), p.aspect_ratio().unwrap(), p.znear()];
                same(&want.name, &got, &[want.yfov, want.aspect, want.znear]);
            }
            assert_eq!(file.meshes().count(), s.meshes.len());
            for (m, want) in file.meshes().zip(&s.meshes) {
                assert_eq!(m.primitives().count(), want.primitives.len());
                for (p, w) in m.primitives().zip(&want.primitives) {
                    let r = p.reader(|_| file.blob.as_deref());
                    let idx: Vec<usize> = (r.read_indices().unwrap().into_u32())
                        .map(|i| i as usize)
                        .collect();
                    let pos: Vec<_> = r.read_positions().unwrap().collect();
                    let nor: Vec<_> = r.read_normals().unwrap().collect();
                    let pos: Vec<_> = idx.iter().map(|i| pos[*i]).collect();
                    let nor: Vec<_> = idx.iter().map(|i| nor[*i]).collect();
                    same(&want.name, pos.as_flattened(), w.pos.as_flattened());
                    same(&want.name, nor.as_flattened(), w.nor.as_flattened());
                    let col: Option<Vec<_>> = (r.read_colors(0)).map(|c| {
                        let c: Vec<_> = c.into_rgba_f32().collect();
                        idx.iter().map(|i| c[*i]).collect()
                    });
                    assert_eq!(col.is_some(), w.col.is_some());
                    if let (Some(got), Some(want_col)) = (&col, &w.col) {
                        same(&want.name, got.as_flattened(), want_col.as_flattened());
                    }
                }
            }
            files += 1;
        }
        println!("{files} files, {count} numbers");
        assert_eq!(files, 14);
    }

    /// `packaging/models.txt` lists every built-in file with its checksum.
    #[test]
    fn the_list_has_every_checksum() {
        // (The standard's own example.)
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let cars = CarKind::ALL.map(|k| (format!("cars/{0}/{0}.glb", k.key()), car(k)));
        let kinds = VehicleKind::ALL
            .into_iter()
            .filter_map(|k| Some((format!("cars/{0}/{0}.glb", k.name()), parked(k)?)));
        let people = PEOPLE.map(|(name, bytes)| (format!("models/people/{name}"), bytes));
        let mut want: Vec<String> = (cars.into_iter().chain(kinds).chain(people))
            .map(|(name, bytes)| format!("{}  {name}", sha256(bytes)))
            .collect();
        want.sort_by(|a, b| a[66..].cmp(&b[66..]));
        let list = include_str!("../../../packaging/models.txt");
        let lines = list
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'));
        let listed: Vec<&str> = lines.collect();
        assert_eq!(listed, want, "the lines should be:\n{}", want.join("\n"));
        // The built-in families hold these files and no other (`.DS_Store` apart).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let names_in = |folder: &str| -> Vec<String> {
            let all = std::fs::read_dir(root.join(folder)).unwrap();
            let names = all.map(|e| e.unwrap().file_name().to_string_lossy().into_owned());
            names.filter(|n| n != ".DS_Store").collect()
        };
        let mut there = Vec::new();
        for folder in ["models/people"] {
            there.extend(names_in(folder).iter().map(|n| format!("{folder}/{n}")));
        }
        for key in names_in("cars") {
            let models = names_in(&format!("cars/{key}")).into_iter().filter(|n| n.ends_with(".glb"));
            there.extend(models.map(|n| format!("cars/{key}/{n}")));
        }
        there.sort();
        let names: Vec<&str> = want.iter().map(|l| &l[66..]).collect();
        assert_eq!(
            there, names,
            "the built-in model folders hold other files than the game's"
        );
    }

    /// Read as a run reads them, they are every kind and every car; a kind still built in
    /// code draws what the code builds.
    #[test]
    fn built_in_files_are_every_model() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let files = built_in().unwrap_or_else(|e| panic!("{e}"));
        for k in CarKind::ALL {
            assert!(files.car(k).is_some(), "{k:?}");
        }
        let mut over = Vec::new();
        for k in VehicleKind::ALL {
            let a = files.vehicle(k, 0, true).unwrap_or_else(|| panic!("{k:?}"));
            if FROM_CODE.contains(&k) {
                let b = vehicles::assemble_with(None, k, 0, true);
                assert_eq!(a.triangles(), b.triangles(), "{k:?} {}", PALETTE[0].0);
            }
            if a.triangles() > vehicles::budget(k) {
                over.push((k, a.triangles()));
            }
        }
        // A parked car within its kind's budget, but la Piera: her whole file gives 3,486
        // triangles parked against 3,000, which the run says at its start. A known miss,
        // held here so that it does not grow and no other joins it.
        let kinds: Vec<VehicleKind> = over.iter().map(|o| o.0).collect();
        assert_eq!(kinds, [VehicleKind::Piera], "over their budget: {over:?}");
        // The lot on `low` draws its parked cars with these models: what they cost over the
        // ones built in code fits the room the lot had with those, on 19 December 2026 (the tests of
        // the lot's budget count the cars built in code).
        let (_, now) = crate::models::lot_triangles(&files);
        let lot = crate::layout::Layout::parking_lot().parked;
        let in_code = lot.iter().map(|p| vehicles::assemble_with(None, p.kind, p.colour, true).triangles());
        let more = now.saturating_sub(in_code.sum());
        assert!(
            more <= 23_175,
            "the lot's parked cars: {more} more"
        );
        for (_, tris) in over {
            assert!(tris <= 3486, "{tris}");
        }
    }

    /// The triangles of a driven car's file, the driver apart: `models::DRIVEN_BUDGET` (the most
    /// of the five plain cars is la Peperina's 2,841 on 25 December 2026), and 9,000 for la Piera,
    /// whose cabin is in the file twice, under the closed roof and the open one (8,516). Both
    /// are assumptions, to find a model that grows unseen: no frame rate was measured for them.
    #[test]
    fn a_driven_car_is_within_its_triangles() {
        let mut over = Vec::new();
        for kind in CarKind::ALL {
            let s = glb::read(car(kind));
            let of = |mesh: usize| s.meshes[mesh].primitives.iter().map(|p| p.pos.len() / 3);
            let all: usize = s.nodes.iter().filter_map(|n| n.mesh).flat_map(of).sum();
            let most = match kind {
                CarKind::Piera => 9000,
                _ => crate::models::DRIVEN_BUDGET,
            };
            println!("{}: {all} triangles of {most}", kind.key());
            if all > most {
                over.push(format!("{}: {all} triangles, over {most}", kind.key()));
            }
        }
        assert!(over.is_empty(), "{}", over.join("\n"));
    }

    /// A model's `built.txt`, written by `models/build.sh`, lists what its GLB was built from.
    /// A source changed without a new build, or a GLB changed by hand, fails the checksum check.
    /// Each list names the GLB, the build script, the model's own scripts and the shared ones.
    /// (Starting files and another car's sources are `build.sh`'s to list: its `reads`.)
    #[test]
    fn built_txt_holds_the_files() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: &str| std::fs::read(root.join(path)).unwrap_or_default();
        let scripts = |dir: &str| -> Vec<String> {
            let entries =
                std::fs::read_dir(root.join(dir)).unwrap_or_else(|e| panic!("{dir}: {e}"));
            let names = entries.map(|e| e.unwrap().file_name().to_string_lossy().into_owned());
            names
                .filter(|n| n.ends_with(".py"))
                .map(|n| format!("{dir}/{n}"))
                .collect()
        };
        let cars = CarKind::ALL.map(|k| {
            let key = k.key();
            (format!("models/cars/{key}"), format!("assets/cars/{key}/{key}.glb"))
        });
        let kinds = VehicleKind::ALL
            .into_iter()
            .filter(|k| !FROM_CODE.contains(k));
        let kinds = kinds.filter(|k| parked(*k).is_some());
        let kinds = kinds.map(|k| {
            let name = k.name();
            (format!("models/cars/{name}"), format!("assets/cars/{name}/{name}.glb"))
        });
        let trees = crate::tree_models::TREES.map(|k| {
            (
                format!("models/trees/{k}"),
                format!("assets/overrides/ours/models/{k}.glb"),
            )
        });
        let landmarks = crate::landmark_models::LANDMARKS.map(|k| {
            (
                format!("models/landmarks/{k}"),
                format!("assets/overrides/open/models/{k}.glb"),
            )
        });
        let placed = crate::placed_models_tests::MODELS
            .map(|m| (format!("models/landmarks/{}", m.key), m.path()));
        let mut wrong = Vec::new();
        for (folder, file) in cars
            .into_iter()
            .chain(kinds)
            .chain(trees)
            .chain(landmarks)
            .chain(placed)
        {
            let list = format!("{folder}/built.txt");
            let text = String::from_utf8(read(&list)).unwrap();
            let mut lines = text.lines();
            let first = lines.next().unwrap_or_default();
            assert!(first.starts_with("blender "), "{list}: begins {first:?}");
            let (mut ins, mut out) = (Vec::new(), Vec::new());
            for line in lines {
                let mut words = line.split_whitespace();
                let (Some(what), Some(sum), Some(path), None) =
                    (words.next(), words.next(), words.next(), words.next())
                else {
                    panic!("{list}: {line:?}");
                };
                // (A card's line is of the README's list alone: `model_cards_tests`.)
                if what != "card" && sha256(&read(path)) != sum {
                    wrong.push(format!("{list}: {path} is not the file of this line"));
                }
                match what {
                    "in" => ins.push(path.to_string()),
                    "out" => out.push(path.to_string()),
                    "card" => assert_eq!(path, format!("{folder}/README.md"), "{list}"),
                    _ => panic!("{list}: {line:?}"),
                }
            }
            assert_eq!(out, [file], "{list}");
            let mut need = scripts(&format!("{folder}/build"));
            need.extend(scripts("models/shared"));
            need.push("models/build.sh".to_string());
            let own = scripts(&format!("{folder}/build"));
            let shares = |p: &String| String::from_utf8_lossy(&read(p)).contains("tree.py");
            if folder.starts_with("models/trees/") && own.iter().any(shares) {
                need.push("models/trees/tree.py".to_string());
            }
            if folder == "models/landmarks/arco-castle" {
                need.push(format!("{folder}/rock.json"));
            } else if folder.starts_with("models/landmarks/") {
                need.push("models/landmarks/landmark.py".to_string());
            }
            for path in need.iter().filter(|p| !ins.contains(p)) {
                wrong.push(format!("{list}: no line for {path}"));
            }
        }
        assert!(
            wrong.is_empty(),
            "build the affected models again (models/build.sh MODEL):\n{}",
            wrong.join("\n")
        );
    }

    /// A new kind of tree is a new folder and nothing else of `models/`: `build.sh` finds the trees by
    /// their folders and names none, and no other model's `built.txt` has a line for a tree's file.
    #[test]
    fn a_tree_is_in_no_other_models_list() {
        let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models");
        let text = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_default();
        let folders = |of: &str| -> Vec<String> {
            let all = std::fs::read_dir(models.join(of))
                .unwrap()
                .map(|e| e.unwrap().path());
            let all = all.filter(|p| {
                p.join("build/001-build.py").is_file() || p.join("built.txt").is_file()
            });
            all.map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        let mut trees = folders("trees");
        trees.sort();
        let mut known = crate::tree_models::TREES.map(String::from);
        known.sort();
        assert_eq!(trees, known);
        let script = text(&models.join("build.sh"));
        for key in &trees {
            let named = script
                .split(|c: char| !c.is_alphanumeric() && c != '-')
                .any(|w| w == key);
            assert!(!named, "build.sh names {key}");
        }
        for of in ["cars", "landmarks", "trees"] {
            for key in folders(of) {
                let list = text(&models.join(of).join(&key).join("built.txt"));
                let own = format!("models/{of}/{key}/");
                for path in list
                    .lines()
                    .filter_map(|l| l.strip_prefix("in ")?.split_whitespace().nth(1))
                {
                    let one = path == "models/trees/tree.py" && of == "trees";
                    assert!(
                        !path.starts_with("models/trees/") || path.starts_with(&own) || one,
                        "{of}/{key}: {path}"
                    );
                }
            }
        }
    }

    /// SHA-256 (FIPS 180-4), for the lists and the cards.
    pub(crate) fn sha256(bytes: &[u8]) -> String {
        // The first 32 bits of the fractional parts of the cube roots (and, for the start,
        // the square roots) of the first primes.
        let primes = (2u64..).filter(|n| (2..*n).all(|d| n % d != 0));
        let part = |n: u64, power: u32| -> u32 {
            // (The whole root of n * 2^(32 power), whose low 32 bits are the part.)
            let n = (n as u128) << (32 * power);
            let (mut lo, mut hi) = (0u128, 1u128 << 36);
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                if mid.pow(power) <= n {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            lo as u32
        };
        let k: Vec<u32> = primes.clone().take(64).map(|n| part(n, 3)).collect();
        let mut h: Vec<u32> = primes.take(8).map(|n| part(n, 2)).collect();
        let mut text = bytes.to_vec();
        text.push(0x80);
        while text.len() % 64 != 56 {
            text.push(0);
        }
        text.extend((8 * bytes.len() as u64).to_be_bytes());
        for block in text.chunks(64) {
            let mut w: Vec<u32> = (block.chunks(4))
                .map(|b| u32::from_be_bytes(b.try_into().unwrap()))
                .collect();
            for i in 16..64 {
                let (a, b) = (w[i - 15], w[i - 2]);
                let s0 = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
                let s1 = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
                w.push(
                    (w[i - 16].wrapping_add(s0))
                        .wrapping_add(w[i - 7])
                        .wrapping_add(s1),
                );
            }
            let mut v = h.clone();
            for i in 0..64 {
                let (a, e) = (v[0], v[4]);
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let choice = (e & v[5]) ^ (!e & v[6]);
                let t1 = (v[7].wrapping_add(s1))
                    .wrapping_add(choice)
                    .wrapping_add(k[i])
                    .wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let most = (a & v[1]) ^ (a & v[2]) ^ (v[1] & v[2]);
                v.rotate_right(1);
                v[4] = v[4].wrapping_add(t1);
                v[0] = t1.wrapping_add(s0).wrapping_add(most);
            }
            for (h, v) in h.iter_mut().zip(v) {
                *h = h.wrapping_add(v);
            }
        }
        h.iter().map(|x| format!("{x:08x}")).collect()
    }
}

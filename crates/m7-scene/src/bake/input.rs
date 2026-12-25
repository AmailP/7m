//! Raw inputs of a bake: the manifest (`window.json`), OpenStreetMap ways (Overpass JSON with
//! geometry; `m7_osm`), the terrain and surface models on the scene's 2 m grid (`m7_open`)
//! and the reference orthophoto tiles (JPEG).

use crate::geo::LocalFrame;
use crate::tiff;
pub use m7_open::lidar::{resample, Dem, Lidar, TerrainFormat};
use m7_open::lidar::{numbers, Window};
use std::path::Path;

pub struct Manifest {
    pub zone: u32,
    pub origin_utm: [f64; 2],
    pub origin_latlon: [f64; 2],
    /// [xmin, ymin, xmax, ymax] UTM.
    pub bbox: [f64; 4],
    pub tiles: Vec<(String, [f64; 4])>,
    pub ortho_px: f64,
    /// Terrain grid cell [m].
    pub cell: f64,
    /// Folders (relative to the data folder) of the bare-earth terrain model tiles and of
    /// the first-return surface model tiles.
    pub dtm_dir: String,
    pub dsm_dir: String,
    /// Folder of the Copernicus DEM tiles for the panorama (relative to the data folder).
    pub pano_dir: String,
    /// How the terrain and surface model tiles are stored.
    pub terrain_format: TerrainFormat,
    /// What the OSM files of the data folder must hold: (file, [`osm_content`] checksum),
    /// from `osm_content` in `window.json`. Empty: not checked.
    pub osm_content: Vec<(String, u64)>,
}

pub fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let p = dir.join("window.json");
    let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
    let w = Window::of(&v)?;
    let o = numbers(&v["origin_utm"], 2, "origin_utm")?;
    let ll = numbers(&v["origin_latlon"], 2, "origin_latlon")?;
    let mut tiles = Vec::new();
    if let Some(ts) = v["ortho"]["tiles"].as_array() {
        for t in ts {
            let f = t["file"].as_str().ok_or("window.json: tile without file")?;
            let b = numbers(&t["bbox"], 4, "tile bbox")?;
            tiles.push((f.to_string(), [b[0], b[1], b[2], b[3]]));
        }
    }
    tiles.sort_by(|a, b| a.0.cmp(&b.0));
    let ortho_px = v["ortho"]["px"].as_f64().unwrap_or(0.4);
    let mut osm_content = Vec::new();
    if let Some(o) = v["osm_content"].as_object() {
        for (file, sum) in o {
            let sum = sum.as_str().and_then(|x| u64::from_str_radix(x, 16).ok()).ok_or(format!("window.json: osm_content of {file} is not a hexadecimal checksum"))?;
            osm_content.push((file.clone(), sum));
        }
    }
    let Window { zone, bbox, cell, dtm_dir, dsm_dir, pano_dir, terrain_format } = w;
    Ok(Manifest { zone, origin_utm: [o[0], o[1]], origin_latlon: [ll[0], ll[1]], bbox, tiles, ortho_px, cell, dtm_dir, dsm_dir, pano_dir, terrain_format, osm_content })
}

/// The elevation models of a manifest's window ([`m7_open::lidar::read_lidar`]).
pub fn read_lidar(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<Lidar, String> {
    let w = Window {
        zone: m.zone,
        bbox: m.bbox,
        cell: m.cell,
        dtm_dir: m.dtm_dir.clone(),
        dsm_dir: m.dsm_dir.clone(),
        pano_dir: m.pano_dir.clone(),
        terrain_format: m.terrain_format,
    };
    m7_open::lidar::read_lidar(dir, frame, &w)
}

/// An OSM way projected to the local frame.
#[derive(Clone, Debug)]
pub struct Way {
    pub id: u64,
    pub tags: Vec<(String, String)>,
    pub pts: Vec<[f64; 2]>,
}

impl Way {
    pub fn tag(&self, k: &str) -> Option<&str> {
        self.tags.iter().find(|t| t.0 == k).map(|t| t.1.as_str())
    }
}

/// An OSM node (with tags) projected to the local frame.
#[derive(Clone, Debug)]
pub struct Node {
    pub id: u64,
    pub tags: Vec<(String, String)>,
    pub p: [f64; 2],
}

impl Node {
    pub fn tag(&self, k: &str) -> Option<&str> {
        self.tags.iter().find(|t| t.0 == k).map(|t| t.1.as_str())
    }
}

fn tags_of(e: &serde_json::Value) -> Vec<(String, String)> {
    let mut tags: Vec<(String, String)> =
        e["tags"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default();
    tags.sort();
    tags
}

/// A checksum of what an Overpass JSON document holds: its elements with their type, id,
/// tags, positions and members, whatever the order of the elements and of the tags in
/// them and whatever the document's header says. (The Overpass API gives the same data
/// for a query with a `date`, but not always with the tags in the same order, and its
/// header carries the time of the request: the file's own bytes cannot be checked.)
pub fn osm_content(v: &serde_json::Value) -> u64 {
    fn text(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    }
    fn points(out: &mut Vec<u8>, g: &serde_json::Value) {
        for q in g.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            match (q["lat"].as_f64(), q["lon"].as_f64()) {
                (Some(lat), Some(lon)) => {
                    out.push(1);
                    out.extend_from_slice(&lat.to_bits().to_le_bytes());
                    out.extend_from_slice(&lon.to_bits().to_le_bytes());
                }
                _ => out.push(0),
            }
        }
        out.push(2);
    }
    let mut parts: Vec<(String, u64, Vec<u8>)> = Vec::new();
    for e in v["elements"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let (kind, id) = (e["type"].as_str().unwrap_or("").to_string(), e["id"].as_u64().unwrap_or(0));
        let mut b = Vec::new();
        text(&mut b, &kind);
        b.extend_from_slice(&id.to_le_bytes());
        for (k, val) in tags_of(e) {
            text(&mut b, &k);
            text(&mut b, &val);
        }
        b.push(3);
        points(&mut b, &serde_json::json!([{ "lat": e["lat"], "lon": e["lon"] }]));
        points(&mut b, &e["geometry"]);
        for m in e["members"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            text(&mut b, m["type"].as_str().unwrap_or(""));
            b.extend_from_slice(&m["ref"].as_u64().unwrap_or(0).to_le_bytes());
            text(&mut b, m["role"].as_str().unwrap_or(""));
            points(&mut b, &m["geometry"]);
        }
        parts.push((kind, id, b));
    }
    parts.sort();
    crate::format::fnv1a(&parts.into_iter().flat_map(|p| p.2).collect::<Vec<u8>>())
}

/// The files of a data folder the repository may keep and a bake reads.
const TRACKED: [&str; 5] = ["window.json", "ortho.json", "osm.json", "osm_extra.json", "osm_water.json"];

/// Check a data folder against the inputs of its scene that are kept in the repository
/// (`data/<scene>/` of the checkout this baker was built in): the window, the photo's tiles and
/// the map must be the same, so a bake is of what the repository describes. An error names each
/// file that differs or is missing; else what was compared, to print.
pub fn check_tracked(dir: &Path, scene: &str) -> Result<String, String> {
    let tracked = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data").join(scene);
    let Ok(tracked) = tracked.canonicalize() else {
        return Ok(format!("inputs: NOT COMPARED, there is no {} (the checkout this baker was built in)", tracked.display()));
    };
    check_against(&tracked, dir)
}

/// `check_tracked` with the tracked folder given.
fn check_against(tracked: &Path, dir: &Path) -> Result<String, String> {
    if !dir.is_dir() {
        return Err(format!("{}: no such folder", dir.display()));
    }
    if dir.canonicalize().is_ok_and(|d| d == tracked) {
        return Ok(format!("inputs: the checkout's own folder, as it is now ({})", tracked.display()));
    }
    let same = same_inputs(tracked, dir).map_err(|e| {
        // (the folder that was meant is mostly the one beside it)
        let beside = dir.canonicalize().ok().and_then(|d| Some(std::fs::read_dir(d.parent()?).ok()?.flatten().map(|e| e.path()).collect::<Vec<_>>())).unwrap_or_default();
        let right: Vec<String> = beside.iter().filter(|p| same_inputs(tracked, p).is_ok_and(|s| !s.is_empty())).map(|p| p.display().to_string()).collect();
        let bake_from = if right.is_empty() { format!("a folder with the files of {}", tracked.display()) } else { right.join(" or ") };
        format!("{e}\n  expected: {bake_from}\n  (--own-inputs goes on with these)")
    })?;
    Ok(format!("inputs: the same as in {} ({})", tracked.display(), same.join(", ")))
}

/// `dir` holds the inputs of `tracked`: the same files, and the map's content by its checksums.
fn same_inputs(tracked: &Path, dir: &Path) -> Result<Vec<String>, String> {
    let same = same_files(tracked, dir)?;
    check_osm_content(dir, &read_manifest(dir)?)?;
    Ok(same)
}

/// Every one of `TRACKED` that `tracked` has is in `dir` with the same bytes, and `dir` has no
/// other: the bake would read it. A map file whose content `window.json` gives a checksum of is left to that (`check_osm_content`): two fetches
/// of one map differ in their bytes.
fn same_files(tracked: &Path, dir: &Path) -> Result<Vec<String>, String> {
    let summed: Vec<String> = read_manifest(tracked)?.osm_content.into_iter().map(|c| c.0).collect();
    let (mut same, mut differ) = (Vec::new(), Vec::new());
    for name in TRACKED.iter().filter(|n| !summed.iter().any(|s| s == *n)) {
        let Ok(want) = std::fs::read(tracked.join(name)) else {
            if dir.join(name).exists() {
                differ.push(format!("{name} is there, and not in the other"));
            }
            continue;
        };
        match std::fs::read(dir.join(name)) {
            Ok(b) if b == want => same.push(name.to_string()),
            Ok(_) => differ.push(format!("{name} differs")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => differ.push(format!("{name} is missing")),
            Err(e) => differ.push(format!("{name}: {e}")),
        }
    }
    if differ.is_empty() {
        return Ok(same);
    }
    Err(format!("{}: not the inputs kept in {} ({})", dir.display(), tracked.display(), differ.join(", ")))
}

/// Check the OSM files of a data folder against the checksums its `window.json` lists
/// (`Manifest::osm_content`): a file fetched from the Overpass API holds the map as it was
/// at the date in its query only if the query was not changed and the service kept its
/// history. An error names the file and both sums.
pub fn check_osm_content(dir: &Path, m: &Manifest) -> Result<(), String> {
    for (file, want) in &m.osm_content {
        let p = dir.join(file);
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e} (tools/fetch-data.sh fetches it)", p.display()))?;
        let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        let got = osm_content(&v);
        if got != *want {
            return Err(format!(
                "{}: its content ({} elements, checksum {got:016x}) is not what the scene is made from ({want:016x} in window.json): fetch it again with tools/fetch-data.sh, or, to bake from other data, take osm_content out of the folder's window.json and give --own-inputs",
                p.display(),
                v["elements"].as_array().map_or(0, |a| a.len())
            ));
        }
    }
    Ok(())
}

/// The OSM data of a scene: `osm.json` (roads, railway, coastline) and, if present,
/// `osm_extra.json` (buildings, bridges, tunnels, waterways, land use, walls, tagged
/// nodes). Both are Overpass JSON with `out tags geom`. Ways in both files are kept once.
pub fn read_osm_all(dir: &Path, frame: &LocalFrame) -> Result<(Vec<Way>, Vec<Node>), String> {
    let mut ways = Vec::new();
    let mut nodes = Vec::new();
    for (file, required) in [("osm.json", true), ("osm_extra.json", false)] {
        let p = dir.join(file);
        if !required && !p.exists() {
            continue;
        }
        let (w, n) = read_osm_file(&p, frame)?;
        ways.extend(w);
        nodes.extend(n);
    }
    ways.sort_by_key(|w| w.id);
    ways.dedup_by_key(|w| w.id);
    nodes.sort_by_key(|n| n.id);
    nodes.dedup_by_key(|n| n.id);
    Ok((ways, nodes))
}

pub fn read_osm(dir: &Path, frame: &LocalFrame) -> Result<Vec<Way>, String> {
    Ok(read_osm_all(dir, frame)?.0)
}

/// The elements of one of the map's files, by the map's own reader (`m7_osm`).
fn read_elements(p: &Path, water: bool) -> Result<Vec<m7_osm::Element>, String> {
    let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
    m7_osm::elements_of(&v, water).map_err(|e| format!("{}: {e}", p.display()))
}

fn local(pts: &[m7_osm::Point], frame: &LocalFrame) -> Vec<[f64; 2]> {
    pts.iter().map(|p| p.latlon()).map(|[lat, lon]| frame.latlon_to_local(lat, lon)).collect()
}

fn read_osm_file(p: &Path, frame: &LocalFrame) -> Result<(Vec<Way>, Vec<Node>), String> {
    let mut ways = Vec::new();
    let mut nodes = Vec::new();
    for e in read_elements(p, false)? {
        let pts = local(&e.lines[0].pts, frame);
        match e.shape {
            m7_osm::Shape::Node => nodes.push(Node { id: e.id, tags: e.tags, p: pts[0] }),
            m7_osm::Shape::Way => ways.push(Way { id: e.id, tags: e.tags, pts }),
            m7_osm::Shape::Relation => {}
        }
    }
    Ok((ways, nodes))
}

/// A water area of OSM (`natural=water`): a closed way, or a multipolygon relation with
/// its member ways joined into rings.
#[derive(Clone, Debug)]
pub struct WaterArea {
    pub id: u64,
    pub name: String,
    /// The `water` tag (lake, reservoir, river, ...; empty if none).
    pub kind: String,
    /// Closed rings without the repeated last point: the outlines, and the islands in them.
    pub outer: Vec<Vec<[f64; 2]>>,
    pub inner: Vec<Vec<[f64; 2]>>,
}

/// Join open pieces into closed rings by their end points (equal to the centimetre, as OSM
/// nodes shared by two ways are); pieces that do not close are dropped.
fn join_rings(mut pieces: Vec<Vec<[f64; 2]>>) -> Vec<Vec<[f64; 2]>> {
    let key = |p: [f64; 2]| ((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64);
    let mut rings = Vec::new();
    while let Some(mut cur) = pieces.pop() {
        loop {
            if cur.len() >= 4 && key(cur[0]) == key(cur[cur.len() - 1]) {
                cur.pop();
                rings.push(cur);
                break;
            }
            let end = key(cur[cur.len() - 1]);
            let Some(j) = pieces.iter().position(|q| key(q[0]) == end || key(q[q.len() - 1]) == end) else { break };
            let mut q = pieces.remove(j);
            if key(q[0]) != end {
                q.reverse();
            }
            cur.extend(q.into_iter().skip(1));
        }
    }
    rings
}

/// The water areas of a scene, from `osm_water.json` if the data folder has one (Overpass
/// JSON with `out geom`: ways and relations tagged `natural=water`, over the whole
/// panorama): rings in the local frame. Sorted by OSM id (relations after ways).
pub fn read_water(dir: &Path, frame: &LocalFrame) -> Result<Vec<WaterArea>, String> {
    let p = dir.join("osm_water.json");
    if !p.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for e in read_elements(&p, true)? {
        let tag = |k: &str| e.tag(k).unwrap_or_default().to_string();
        if tag("natural") != "water" {
            continue;
        }
        let lines = |inner: bool| e.lines.iter().filter(|l| (l.role == "inner") == inner).map(|l| local(&l.pts, frame)).collect::<Vec<_>>();
        let (outer, inner, rel) = match e.shape {
            m7_osm::Shape::Way => (join_rings(lines(false).into_iter().filter(|l| l.len() >= 4).collect()), Vec::new(), false),
            m7_osm::Shape::Relation => (join_rings(lines(false)), join_rings(lines(true)), true),
            m7_osm::Shape::Node => continue,
        };
        if !outer.is_empty() {
            out.push((rel, WaterArea { id: e.id, name: tag("name"), kind: tag("water"), outer, inner }));
        }
    }
    out.sort_by_key(|(rel, w)| (*rel, w.id));
    Ok(out.into_iter().map(|(_, w)| w).collect())
}

/// `d` grown to start at whole multiples of `a` [m] in x and z (its nodes lie at whole
/// multiples of its cell, as a world frame's do: `read_lidar`), the nodes added holding no
/// data. In a world frame every area's grids then lay their nodes and their tiles on the
/// same places of the level-5 cell's frame (`world::GRID_ANCHOR`).
pub fn anchored(d: &Dem, a: f64) -> Result<Dem, String> {
    let whole = |v: f64| (v / d.cell).round() * d.cell == v;
    if !whole(d.x0) || !whole(d.z0) || (a / d.cell).fract() != 0.0 {
        return Err(format!("terrain: a grid at ({}, {}) every {} m is not on the frame's nodes", d.x0, d.z0, d.cell));
    }
    let (x0, z0) = ((d.x0 / a).floor() * a, (d.z0 / a).floor() * a);
    let (di, dk) = (((d.x0 - x0) / d.cell).round() as usize, ((d.z0 - z0) / d.cell).round() as usize);
    let (nx, nz) = (d.nx + di, d.nz + dk);
    let mut h = vec![f64::NAN; nx * nz];
    for k in 0..d.nz {
        h[(k + dk) * nx + di..(k + dk) * nx + di + d.nx].copy_from_slice(&d.h[k * d.nx..(k + 1) * d.nx]);
    }
    Ok(Dem { x0, z0, cell: d.cell, nx, nz, h })
}

/// COMPARISON INPUT ONLY (not used to bake): the regional 2 m terrain model `dem_2m.tif`
/// (ETRS89 / UTM, PixelIsArea), if present, on its own grid.
pub fn read_sitr(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<Dem, String> {
    let p = dir.join("dem_2m.tif");
    let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let r = tiff::read_f32(&bytes).map_err(|e| format!("{}: {e}", p.display()))?;
    let px = r.pixel.map_or(2.0, |p| p[0]);
    let origin = r.origin.unwrap_or([m.bbox[0], m.bbox[3]]);
    let nodata = r.nodata.unwrap_or(-9999.0);
    // Pixel (i, j) centre: E = ox + (i + 0.5) px, N = oy - (j + 0.5) px. Row 0 is north, so
    // local z (south) increases with j.
    let c = frame.to_local([origin[0] + 0.5 * px, origin[1] - 0.5 * px]);
    let h = r
        .data
        .iter()
        .map(|&v| {
            let v = v as f64;
            if !v.is_finite() || v > 1e30 || v < -100.0 || v == nodata {
                f64::NAN
            } else {
                v
            }
        })
        .collect();
    Ok(Dem { x0: c[0], z0: c[1], cell: px, nx: r.width, nz: r.height, h })
}

/// The orthophoto measurements a bake uses (from the tiles, or from the measurement cache
/// without them): see `ocache`.
pub use super::ocache::Ortho;

/// The orthophoto tiles as one sampler in the local frame (RGB 0..255).
pub struct OrthoTiles {
    tiles: Vec<([f64; 4], u32, u32, Vec<u8>)>,
    px: f64,
    /// Tiles overlapping each ORTHO_CELL square.
    index: std::collections::HashMap<(i64, i64), Vec<usize>>,
    /// In a world frame (`geo::Tangent`), turned against the tiles' UTM grid: the frame and
    /// each tile's UTM bbox [e0, n0, e1, n1]; a point is taken to UTM and sampled there.
    /// (The tiles' entries above then hold their outline's bounding box in the frame, for
    /// the index.)
    world: Option<(LocalFrame, Vec<[f64; 4]>)>,
}

const ORTHO_CELL: f64 = 200.0;

impl OrthoTiles {
    pub fn load(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<OrthoTiles, String> {
        let mut tiles = Vec::new();
        for (f, bb) in &m.tiles {
            let p = dir.join(f);
            let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).map_err(|e| format!("{}: {e}", p.display()))?.to_rgb8();
            let (w, h) = img.dimensions();
            // Local bbox [x0, x1, z0, z1]: top-left is (xmin, ymax). (In a world frame: the
            // bounding box of the tile's turned outline.)
            let local = if frame.tangent.is_some() {
                let c = [[bb[0], bb[1]], [bb[2], bb[1]], [bb[0], bb[3]], [bb[2], bb[3]]].map(|u| frame.to_local(u));
                [c.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min), c.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max), c.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min), c.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max)]
            } else {
                let a = frame.to_local([bb[0], bb[3]]);
                let b = frame.to_local([bb[2], bb[1]]);
                [a[0], b[0], a[1], b[1]]
            };
            tiles.push((local, w, h, img.into_raw()));
        }
        let world = frame.tangent.is_some().then(|| (*frame, m.tiles.iter().map(|(_, bb)| *bb).collect()));
        let mut index: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
        for (ti, (bb, ..)) in tiles.iter().enumerate() {
            for i in (bb[0] / ORTHO_CELL).floor() as i64..=(bb[1] / ORTHO_CELL).floor() as i64 {
                for k in (bb[2] / ORTHO_CELL).floor() as i64..=(bb[3] / ORTHO_CELL).floor() as i64 {
                    index.entry((i, k)).or_default().push(ti);
                }
            }
        }
        Ok(OrthoTiles { tiles, px: m.ortho_px, index, world })
    }

    /// Bilinear RGB at local (x, z), None outside the tiles.
    pub fn rgb(&self, x: f64, z: f64) -> Option<[f64; 3]> {
        let cands = self.index.get(&((x / ORTHO_CELL).floor() as i64, (z / ORTHO_CELL).floor() as i64))?;
        let utm = self.world.as_ref().map(|(f, _)| f.to_utm([x, z]));
        for &ti in cands {
            let (bb, w, h, data) = &self.tiles[ti];
            // (the pixel's place in the tile: in the frame, or in UTM in a world frame)
            let (fx, fz) = match (utm, &self.world) {
                (Some(u), Some((_, ub))) => {
                    let b = ub[ti];
                    if u[0] < b[0] || u[0] >= b[2] || u[1] <= b[1] || u[1] > b[3] {
                        continue;
                    }
                    ((u[0] - b[0]) / self.px - 0.5, (b[3] - u[1]) / self.px - 0.5)
                }
                _ => {
                    if x < bb[0] || x >= bb[1] || z < bb[2] || z >= bb[3] {
                        continue;
                    }
                    ((x - bb[0]) / self.px - 0.5, (z - bb[2]) / self.px - 0.5)
                }
            };
            let fx = fx.clamp(0.0, *w as f64 - 1.001);
            let fz = fz.clamp(0.0, *h as f64 - 1.001);
            let (i, k) = (fx as usize, fz as usize);
            let (u, v) = (fx - i as f64, fz - k as f64);
            let px = |i: usize, k: usize, c: usize| data[(k * *w as usize + i) * 3 + c] as f64;
            let mut out = [0.0; 3];
            for (c, o) in out.iter_mut().enumerate() {
                let top = px(i, k, c) * (1.0 - u) + px(i + 1, k, c) * u;
                let bot = px(i, k + 1, c) * (1.0 - u) + px(i + 1, k + 1, c) * u;
                *o = top * (1.0 - v) + bot * v;
            }
            return Some(out);
        }
        None
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }
}

#[cfg(test)]
mod osm_content_tests {
    use super::*;

    /// The checksum is of the content: not of the order of the elements, of the tags in
    /// them, or of the header; a moved point, a changed tag or a lost member changes it.
    #[test]
    fn content_checksum_ignores_order_and_header() {
        let a: serde_json::Value = serde_json::from_str(
            r#"{"generator":"x","osm3s":{"timestamp_osm_base":"2026-12-16T22:18:09Z"},"elements":[
            {"type":"way","id":7,"tags":{"highway":"primary","name":"Via Cappuccini","surface":"asphalt"},"geometry":[{"lat":45.0,"lon":10.0},{"lat":45.001,"lon":10.0}]},
            {"type":"node","id":3,"lat":45.5,"lon":10.5,"tags":{"place":"town"}},
            {"type":"relation","id":9,"tags":{"natural":"water"},"members":[{"type":"way","ref":11,"role":"outer","geometry":[{"lat":45.0,"lon":10.0},{"lat":45.1,"lon":10.0}]}]}]}"#,
        )
        .unwrap();
        let b: serde_json::Value = serde_json::from_str(
            r#"{"generator":"y","osm3s":{"timestamp_osm_base":"2026-12-18T07:23:42Z"},"elements":[
            {"type":"relation","id":9,"members":[{"type":"way","ref":11,"role":"outer","geometry":[{"lat":45.0,"lon":10.0},{"lat":45.1,"lon":10.0}]}],"tags":{"natural":"water"}},
            {"type":"node","id":3,"tags":{"place":"town"},"lon":10.5,"lat":45.5},
            {"type":"way","id":7,"tags":{"surface":"asphalt","name":"Via Cappuccini","highway":"primary"},"geometry":[{"lat":45.0,"lon":10.0},{"lat":45.001,"lon":10.0}]}]}"#,
        )
        .unwrap();
        let sum = osm_content(&a);
        assert_eq!(osm_content(&b), sum);
        for (from, to) in [("45.001", "45.002"), ("asphalt", "sett"), ("\"role\":\"outer\"", "\"role\":\"inner\""), ("\"id\":7", "\"id\":8"), ("10.5", "10.6")] {
            let text = serde_json::to_string(&a).unwrap();
            assert!(text.contains(from), "{from}");
            let c: serde_json::Value = serde_json::from_str(&text.replacen(from, to, 1)).unwrap();
            assert_ne!(osm_content(&c), sum, "{from} -> {to}");
        }
    }
}

#[cfg(test)]
mod tracked_tests {
    use super::*;

    #[test]
    fn a_folder_with_another_window_is_refused() {
        let at = std::env::temp_dir().join(format!("m7-tracked-{}", std::process::id()));
        let (kept, other) = (at.join("kept"), at.join("other"));
        let mut window: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/busa/window.json")).unwrap()).unwrap();
        // (a checksum of one map file alone)
        window["osm_content"] = serde_json::json!({ "osm.json": "0" });
        let window = window.to_string();
        for d in [&kept, &other] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("window.json"), &window).unwrap();
            std::fs::write(d.join("ortho.json"), "{}").unwrap();
        }
        // (files the bake does not read, and the map the window has a checksum of, are not compared)
        std::fs::write(kept.join(".DS_Store"), "x").unwrap();
        std::fs::write(kept.join("osm.json"), "one fetch").unwrap();
        std::fs::write(other.join("osm.json"), "another fetch").unwrap();
        assert_eq!(same_files(&kept, &other).unwrap(), ["window.json", "ortho.json"]);
        // (a map file only the given folder has would be read by the bake)
        std::fs::write(other.join("osm_water.json"), "{}").unwrap();
        assert!(same_files(&kept, &other).unwrap_err().contains("osm_water.json is there"));
        std::fs::remove_file(other.join("osm_water.json")).unwrap();
        std::fs::write(other.join("window.json"), window.replacen('1', "2", 1)).unwrap();
        std::fs::remove_file(other.join("ortho.json")).unwrap();
        let e = same_files(&kept, &other).unwrap_err();
        assert!(e.contains("window.json differs") && e.contains("ortho.json is missing"), "{e}");
        std::fs::remove_dir_all(&at).unwrap();
    }

    /// The refusal names the folder beside the wrong one that has the same inputs, the map's
    /// content with them; not one with the same window and another map.
    #[test]
    fn the_refusal_names_the_folder_that_was_meant() {
        let at = std::env::temp_dir().join(format!("m7-meant-{}", std::process::id()));
        let map = |id: u64| format!(r#"{{"elements":[{{"type":"node","id":{id},"lat":45.5,"lon":10.5}}]}}"#);
        let mut window: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/busa/window.json")).unwrap()).unwrap();
        window["osm_content"] = serde_json::json!({ "osm.json": format!("{:016x}", osm_content(&serde_json::from_str(&map(1)).unwrap())) });
        let folder = |name: &str, window: &str, id: u64| {
            let d = at.join(name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("window.json"), window).unwrap();
            std::fs::write(d.join("osm.json"), map(id)).unwrap();
            d
        };
        let text = window.to_string();
        let kept = folder("tracked/scene", &text, 1);
        let (wrong, edited, right) = (folder("maps/wrong", &format!("{text} "), 1), folder("maps/edited", &text, 2), folder("maps/right", &text, 1));
        assert!(check_against(&kept, &right).unwrap().contains("the same as in"));
        for d in [&wrong, &edited] {
            let e = check_against(&kept, d).unwrap_err();
            let expected = e.lines().find(|l| l.contains("expected:")).unwrap_or_else(|| panic!("{e}"));
            assert!(expected.ends_with("right") && !expected.contains("edited"), "{e}");
        }
        assert!(check_against(&kept, &at.join("nowhere")).unwrap_err().contains("no such folder"));
        std::fs::remove_dir_all(&at).unwrap();
    }
}

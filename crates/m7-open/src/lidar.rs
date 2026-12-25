//! The elevation models of a window, read onto the 2 m nodes of a frame: what a window is
//! ([`Window`], from the data folder's `window.json`), a grid of heights ([`Dem`]), and the
//! terrain and surface models on one grid ([`read_lidar`]).

use crate::geo::{utm_to_latlon, LocalFrame};
use crate::mosaic::Mosaic;
use std::path::Path;

/// What `window.json` says of a data folder's elevation files.
#[derive(Clone, Debug)]
pub struct Window {
    pub zone: u32,
    /// [xmin, ymin, xmax, ymax] UTM.
    pub bbox: [f64; 4],
    /// Terrain grid cell [m].
    pub cell: f64,
    /// Folders (relative to the data folder) of the bare-earth terrain model tiles and of
    /// the first-return surface model tiles.
    pub dtm_dir: String,
    pub dsm_dir: String,
    /// Folder of the Copernicus DEM tiles (relative to the data folder).
    pub pano_dir: String,
    /// How the terrain and surface model tiles are stored.
    pub terrain_format: TerrainFormat,
}

impl Window {
    pub fn of(v: &serde_json::Value) -> Result<Window, String> {
        let crs = v["crs"].as_str().unwrap_or("");
        let zone = crs.strip_prefix("EPSG:258").and_then(|z| z.parse::<u32>().ok()).ok_or(format!("window.json: unsupported crs '{crs}' (need EPSG:258zz, ETRS89 / UTM)"))?;
        let b = numbers(&v["bbox"], 4, "bbox")?;
        let t = &v["terrain"];
        let text = |v: &serde_json::Value, or: &str| v.as_str().unwrap_or(or).to_string();
        Ok(Window {
            zone,
            bbox: [b[0], b[1], b[2], b[3]],
            cell: t["cell"].as_f64().or(v["dem_px"].as_f64()).unwrap_or(2.0),
            dtm_dir: text(&t["dtm"], "mase/dtm"),
            dsm_dir: text(&t["dsm"], "mase/dsm_first"),
            pano_dir: text(&v["panorama"], "../panorama/copernicus"),
            terrain_format: match t["format"].as_str() {
                None | Some("geotiff-geographic") => TerrainFormat::GeoTiffGeographic,
                Some("asc-utm") => TerrainFormat::AscUtm,
                Some("geotiff-utm") => TerrainFormat::GeoTiffUtm,
                Some(f) => return Err(format!("window.json: unknown terrain format '{f}' (geotiff-geographic, asc-utm, geotiff-utm)")),
            },
        })
    }

    /// The window of a data folder.
    pub fn read(dir: &Path) -> Result<Window, String> {
        let p = dir.join("window.json");
        let b = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        Window::of(&serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", p.display()))?)
    }
}

/// The kinds of lidar tiles the baker reads (`terrain.format` in `window.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainFormat {
    /// Geographic GeoTIFF tiles (`*.tif`, `*.tiff`; see [`Mosaic`]): the national lidar.
    /// The default, `"geotiff-geographic"`.
    GeoTiffGeographic,
    /// ESRI ASCII grid tiles in the window's own UTM zone (`*.asc`; see
    /// [`crate::ascgrid`]): the Province of Trento's lidar. `"asc-utm"`.
    AscUtm,
    /// Projected GeoTIFF files in any UTM zone, the zone read from each file (see
    /// [`crate::utmdem`]): a gridded elevation model coarser than the scene's grid (INGV's
    /// 10 m one for Etna), interpolated bicubically onto its nodes; a terrain model only.
    /// `"geotiff-utm"`.
    GeoTiffUtm,
}

impl TerrainFormat {
    /// Whether the terrain is measured lidar (2 m or finer) rather than a coarser
    /// elevation model interpolated onto the scene's grid: said in the bake's notes.
    pub fn is_lidar(self) -> bool {
        !matches!(self, TerrainFormat::GeoTiffUtm)
    }
}

/// The `n` numbers of a JSON list of `window.json`.
pub fn numbers(v: &serde_json::Value, n: usize, what: &str) -> Result<Vec<f64>, String> {
    let a = v.as_array().ok_or(format!("window.json: {what} is not an array"))?;
    let out: Vec<f64> = a.iter().filter_map(|x| x.as_f64()).collect();
    if out.len() != n {
        return Err(format!("window.json: {what} needs {n} numbers"));
    }
    Ok(out)
}

/// The DEM as a local-frame grid of pixel-centre samples (NaN = no data).
#[derive(Clone)]
pub struct Dem {
    pub x0: f64,
    pub z0: f64,
    pub cell: f64,
    pub nx: usize,
    pub nz: usize,
    pub h: Vec<f64>,
}

impl Dem {
    pub fn at(&self, i: usize, k: usize) -> f64 {
        self.h[k * self.nx + i]
    }

    /// The sample before `x` along an axis of `n` samples from `x0`, and how far past it `x`
    /// lies [cells]. Where the samples lie on whole multiples of the cell the share is taken
    /// from the frame's own zero: measured from `x0`, its last digits change with the window.
    fn part(x: f64, x0: f64, cell: f64, n: usize) -> (usize, f64) {
        let first = x0 / cell;
        let (at, first) = if first.fract() == 0.0 { (x / cell, first) } else { ((x - x0) / cell, 0.0) };
        let i = (at.floor() - first).clamp(0.0, (n - 2) as f64);
        (i as usize, (at - (first + i)).clamp(0.0, 1.0 - 1e-9))
    }

    /// Bilinear sample ignoring missing data (NaN if all four are missing).
    pub fn sample(&self, x: f64, z: f64) -> f64 {
        let ((i, u), (k, v)) = (Self::part(x, self.x0, self.cell, self.nx), Self::part(z, self.z0, self.cell, self.nz));
        let mut acc = 0.0;
        let mut w = 0.0;
        for (di, dk, ww) in [(0, 0, (1.0 - u) * (1.0 - v)), (1, 0, u * (1.0 - v)), (0, 1, (1.0 - u) * v), (1, 1, u * v)] {
            let h = self.at(i + di, k + dk);
            if h.is_finite() && ww > 0.0 {
                acc += h * ww;
                w += ww;
            }
        }
        if w > 1e-9 {
            acc / w
        } else {
            f64::NAN
        }
    }
}

/// The window's grid: pixel centres every `m.cell` metres inside the bbox, row 0 at the
/// north edge (local z grows southwards).
fn window_grid(frame: &LocalFrame, m: &Window) -> (f64, f64, usize, usize) {
    let c = m.cell;
    let nx = ((m.bbox[2] - m.bbox[0]) / c).floor() as usize;
    let nz = ((m.bbox[3] - m.bbox[1]) / c).floor() as usize;
    let p = frame.to_local([m.bbox[0] + 0.5 * c, m.bbox[3] - 0.5 * c]);
    (p[0], p[1], nx, nz)
}

/// Latitude / longitude bounds of the window (with a 100 m margin).
fn window_bounds(m: &Window) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for e in [m.bbox[0] - 100.0, m.bbox[2] + 100.0] {
        for n in [m.bbox[1] - 100.0, m.bbox[3] + 100.0] {
            let ll = utm_to_latlon(e, n, m.zone);
            b = [b[0].min(ll[1]), b[1].min(ll[0]), b[2].max(ll[1]), b[3].max(ll[0])];
        }
    }
    b
}

/// Resample a geographic mosaic onto a local grid (bicubic; NaN = no data).
pub fn resample(mosaic: &Mosaic, frame: &LocalFrame, x0: f64, z0: f64, cell: f64, nx: usize, nz: usize) -> Dem {
    let mut h = vec![f64::NAN; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            let ll = frame.local_to_latlon([x0 + i as f64 * cell, z0 + k as f64 * cell]);
            h[k * nx + i] = mosaic.sample(ll[0], ll[1]);
        }
    }
    Dem { x0, z0, cell, nx, nz, h }
}

/// The lidar models of the window on one local grid.
#[derive(Clone)]
pub struct Lidar {
    /// Bare-earth terrain model.
    pub dtm: Dem,
    /// First-return surface model (ground, vegetation, buildings, bridge decks), if its
    /// tiles are there.
    pub dsm: Option<Dem>,
    pub tiles: Vec<String>,
    /// How the tiles were brought onto the grid.
    pub note: String,
}

fn utm_grid_to_dem(g: &crate::mosaic::UtmGrid, frame: &LocalFrame) -> Dem {
    let p = frame.to_local([g.e0, g.n0]);
    Dem { x0: p[0], z0: p[1], cell: g.cell, nx: g.nx, nz: g.nz, h: g.h.clone() }
}

/// The national lidar models of the window. The distributed tiles are geographic pixels
/// made by nearest-neighbour resampling of a UTM grid (`m.cell` m); when that is detected
/// (see `Mosaic::lattice`) the grid's own nodes are recovered and the scene's grid is
/// that grid (its nodes within the window bbox); otherwise the tiles are resampled
/// bicubically onto the window's grid.
pub fn read_lidar(dir: &Path, frame: &LocalFrame, m: &Window) -> Result<Lidar, String> {
    if m.terrain_format == TerrainFormat::AscUtm {
        return read_lidar_asc(dir, frame, m);
    }
    if m.terrain_format == TerrainFormat::GeoTiffUtm {
        return read_dem_utm(dir, frame, m);
    }
    if frame.tangent.is_some() {
        return read_lidar_geotiff_frame(dir, frame, m);
    }
    let bounds = Some(window_bounds(m));
    let dtm_m = Mosaic::load(&dir.join(&m.dtm_dir), bounds)?;
    let mut tiles = dtm_m.files.clone();
    let dsm_path = dir.join(&m.dsm_dir);
    let dsm_m = if dsm_path.is_dir() { Some(Mosaic::load(&dsm_path, bounds)?) } else { None };
    if let Some(s) = &dsm_m {
        tiles.extend(s.files.iter().cloned());
    }
    let ub = [m.bbox[0], m.bbox[1], m.bbox[2], m.bbox[3]];
    match dtm_m.lattice(m.zone, m.cell) {
        Some((phase, rate)) => {
            let g = dtm_m.reconstruct(m.zone, phase, m.cell, ub);
            let dtm = utm_grid_to_dem(&g, frame);
            let mut note = format!(
                "terrain model: nearest-neighbour copy of a {} m UTM grid detected (nodes at E = {:.2}, N = {:.2} mod {} m; {:.0} % of same-node pixel pairs equal); {} nodes recovered, {} skipped rows filled along the columns",
                m.cell,
                phase[0],
                phase[1],
                m.cell,
                100.0 * rate,
                g.h.iter().filter(|v| v.is_finite()).count() - g.filled,
                g.filled
            );
            let dsm = dsm_m.as_ref().map(|s| match s.lattice(m.zone, m.cell) {
                Some((p2, _)) if (p2[0] - phase[0]).abs() < 0.05 && (p2[1] - phase[1]).abs() < 0.05 => {
                    let sg = s.reconstruct(m.zone, phase, m.cell, ub);
                    note += &format!("; surface model: same grid, {} skipped rows filled", sg.filled);
                    utm_grid_to_dem(&sg, frame)
                }
                other => {
                    note += &format!("; surface model: {:?}, resampled bicubically", other.map(|o| o.0));
                    resample(s, frame, dtm.x0, dtm.z0, dtm.cell, dtm.nx, dtm.nz)
                }
            });
            Ok(Lidar { dtm, dsm, tiles, note })
        }
        None => {
            let (x0, z0, nx, nz) = window_grid(frame, m);
            let dtm = resample(&dtm_m, frame, x0, z0, m.cell, nx, nz);
            let dsm = dsm_m.as_ref().map(|s| resample(s, frame, x0, z0, m.cell, nx, nz));
            Ok(Lidar { dtm, dsm, tiles, note: "tiles resampled bicubically onto the window grid".into() })
        }
    }
}

/// The lidar models of a window whose tiles are ASCII grids in its own UTM zone (see
/// [`crate::ascgrid`]): block-averaged onto the window's grid, whose nodes are the block
/// centres. The surface model takes the terrain model's grid.
fn read_lidar_asc(dir: &Path, frame: &LocalFrame, m: &Window) -> Result<Lidar, String> {
    if frame.tangent.is_some() {
        return read_lidar_asc_frame(dir, frame, m);
    }
    let (g, mut tiles) = crate::ascgrid::load(&dir.join(&m.dtm_dir), m.bbox, m.cell)?;
    let valid = g.h.iter().filter(|v| v.is_finite()).count();
    let mut note = format!(
        "terrain model: {} ASCII grid tiles block-averaged onto the {} m grid (nodes at E = {:.2}, N = {:.2} mod {} m); {} of {} nodes carry data",
        tiles.len(),
        m.cell,
        g.e0.rem_euclid(m.cell),
        g.n0.rem_euclid(m.cell),
        m.cell,
        valid,
        g.h.len()
    );
    let dsm_path = dir.join(&m.dsm_dir);
    let dsm = if dsm_path.is_dir() {
        let (sg, files) = crate::ascgrid::load(&dsm_path, m.bbox, m.cell)?;
        note += &format!("; surface model: {} tiles, same grid", files.len());
        tiles.extend(files);
        Some(utm_grid_to_dem(&sg, frame))
    } else {
        None
    };
    Ok(Lidar { dtm: utm_grid_to_dem(&g, frame), dsm, tiles, note })
}

/// `read_lidar_asc` in a world frame: the tiles block-averaged onto 2 m nodes at whole
/// multiples of the cell in the frame (`ascgrid::load_frame`), the nodes the game's ground
/// lattice is anchored on (`SceneTerrain::natural`), so the felt ground takes them as they
/// are, with no resampling.
fn read_lidar_asc_frame(dir: &Path, frame: &LocalFrame, m: &Window) -> Result<Lidar, String> {
    let to_local = |u: [f64; 2]| frame.to_local(u);
    let dem = |g: crate::ascgrid::LocalGrid| Dem { x0: g.x0, z0: g.z0, cell: g.cell, nx: g.nx, nz: g.nz, h: g.h };
    let (g, mut tiles) = crate::ascgrid::load_frame(&dir.join(&m.dtm_dir), m.bbox, m.cell, &to_local)?;
    let valid = g.h.iter().filter(|v| v.is_finite()).count();
    let mut note = format!(
        "terrain model: {} ASCII grid tiles block-averaged onto the world frame's {} m nodes (whole multiples of {} m); {} of {} nodes carry data",
        tiles.len(),
        m.cell,
        m.cell,
        valid,
        g.h.len()
    );
    let dsm_path = dir.join(&m.dsm_dir);
    let dsm = if dsm_path.is_dir() {
        let (sg, files) = crate::ascgrid::load_frame(&dsm_path, m.bbox, m.cell, &to_local)?;
        note += &format!("; surface model: {} tiles, same nodes", files.len());
        tiles.extend(files);
        Some(dem(sg))
    } else {
        None
    };
    Ok(Lidar { dtm: dem(g), dsm, tiles, note })
}

/// A window whose terrain is a coarser elevation model in projected GeoTIFF files of any
/// UTM zone ([`crate::utmdem`]): interpolated bicubically onto the window's grid, or in a
/// world frame onto 2 m nodes at whole multiples of the cell in the frame (the nodes the
/// game's ground lattice is anchored on, as `read_lidar_asc_frame`'s). No surface model.
fn read_dem_utm(dir: &Path, frame: &LocalFrame, m: &Window) -> Result<Lidar, String> {
    let b = window_bounds(m);
    let posts = crate::utmdem::load(&dir.join(&m.dtm_dir), [b[1], b[0], b[3], b[2]])?;
    let (x0, z0, nx, nz, nodes) = if frame.tangent.is_some() {
        let to_local = |u: [f64; 2]| frame.to_local(u);
        let [i0, k0, i1, k1] = crate::ascgrid::frame_nodes(m.bbox, m.cell, &to_local);
        if i1 <= i0 || k1 <= k0 {
            return Err("terrain: the window is smaller than a cell".into());
        }
        (i0 as f64 * m.cell, k0 as f64 * m.cell, (i1 - i0 + 1) as usize, (k1 - k0 + 1) as usize, format!("the world frame's {} m nodes (whole multiples of {} m)", m.cell, m.cell))
    } else {
        let (x0, z0, nx, nz) = window_grid(frame, m);
        (x0, z0, nx, nz, format!("the window's {} m grid", m.cell))
    };
    let h = crate::utmdem::resample(&posts, frame, x0, z0, m.cell, nx, nz);
    let valid = h.iter().filter(|v| v.is_finite()).count();
    let files: Vec<String> = posts.iter().map(|p| p.file.clone()).collect();
    let note = format!(
        "terrain model: a {} m elevation model, not lidar: {} GeoTIFF file{} in UTM zone {} ({}), its posts interpolated bicubically onto {}; {} of {} nodes carry data",
        posts[0].cell,
        posts.len(),
        if posts.len() == 1 { "" } else { "s" },
        posts.iter().map(|p| p.zone.to_string()).collect::<Vec<_>>().join(", "),
        files.join(", "),
        nodes,
        valid,
        h.len()
    );
    Ok(Lidar { dtm: Dem { x0, z0, cell: m.cell, nx, nz, h }, dsm: None, tiles: files, note })
}

/// `read_lidar` in a world frame: the UTM grid under the geographic pixels recovered as
/// the UTM bake recovers it (`Mosaic::lattice`, `Mosaic::reconstruct`: the same nodes),
/// then block-averaged onto 2 m nodes at whole multiples of the cell in the frame
/// (`ascgrid::grid_frame`), as `read_lidar_asc_frame` does with the ASCII grid tiles:
/// the nodes the game's ground lattice is anchored on. Nodes no source node falls in are
/// holes, filled as any lidar hole. The surface model takes the same nodes when its
/// pixels copy the same grid, else it is sampled bicubically at them.
fn read_lidar_geotiff_frame(dir: &Path, frame: &LocalFrame, m: &Window) -> Result<Lidar, String> {
    let bounds = Some(window_bounds(m));
    let dtm_m = Mosaic::load(&dir.join(&m.dtm_dir), bounds)?;
    let mut tiles = dtm_m.files.clone();
    let dsm_path = dir.join(&m.dsm_dir);
    let dsm_m = if dsm_path.is_dir() { Some(Mosaic::load(&dsm_path, bounds)?) } else { None };
    if let Some(s) = &dsm_m {
        tiles.extend(s.files.iter().cloned());
    }
    let ub = [m.bbox[0], m.bbox[1], m.bbox[2], m.bbox[3]];
    let Some((phase, rate)) = dtm_m.lattice(m.zone, m.cell) else {
        return Err(format!("{}: no {} m UTM grid found under the geographic pixels: a world frame reads them only as a copy of one", m.dtm_dir, m.cell));
    };
    let to_local = |u: [f64; 2]| frame.to_local(u);
    let dem = |g: crate::ascgrid::LocalGrid| Dem { x0: g.x0, z0: g.z0, cell: g.cell, nx: g.nx, nz: g.nz, h: g.h };
    let g = dtm_m.reconstruct(m.zone, phase, m.cell, ub);
    let lg = crate::ascgrid::grid_frame(&g, ub, m.cell, &to_local)?;
    let valid = lg.h.iter().filter(|v| v.is_finite()).count();
    let mut note = format!(
        "terrain model: nearest-neighbour copy of a {} m UTM grid detected (nodes at E = {:.2}, N = {:.2} mod {} m; {:.0} % of same-node pixel pairs equal); {} nodes recovered, {} skipped rows filled along the columns; block-averaged onto the world frame's {} m nodes (whole multiples of {} m): {} of {} nodes carry data",
        m.cell,
        phase[0],
        phase[1],
        m.cell,
        100.0 * rate,
        g.h.iter().filter(|v| v.is_finite()).count() - g.filled,
        g.filled,
        m.cell,
        m.cell,
        valid,
        lg.h.len()
    );
    drop(g);
    let dtm = dem(lg);
    let dsm = match &dsm_m {
        None => None,
        Some(s) => Some(match s.lattice(m.zone, m.cell) {
            Some((p2, _)) if (p2[0] - phase[0]).abs() < 0.05 && (p2[1] - phase[1]).abs() < 0.05 => {
                let sg = s.reconstruct(m.zone, phase, m.cell, ub);
                note += &format!("; surface model: same grid, {} skipped rows filled, same nodes", sg.filled);
                dem(crate::ascgrid::grid_frame(&sg, ub, m.cell, &to_local)?)
            }
            other => {
                note += &format!("; surface model: {:?}, sampled bicubically at the nodes", other.map(|o| o.0));
                resample(s, frame, dtm.x0, dtm.z0, dtm.cell, dtm.nx, dtm.nz)
            }
        }),
    };
    Ok(Lidar { dtm, dsm, tiles, note })
}

#[cfg(test)]
#[test]
fn a_height_is_the_same_whatever_window_was_read() {
    let ground = |x0: f64, n: usize| Dem { x0, z0: x0, cell: 2.0, nx: n, nz: n, h: (0..n * n).map(|j| ((x0 + 2.0 * (j % n) as f64) * 0.013).sin() * 40.0 + ((x0 + 2.0 * (j / n) as f64) * 0.007).cos() * 90.0).collect() };
    let (whole, part) = (ground(-2560.0, 2561), ground(-512.0, 513));
    for j in 0..5000 {
        let p = [0.1931 * j as f64 - 480.0, 480.0 - 0.1877 * j as f64];
        assert_eq!(whole.sample(p[0], p[1]).to_bits(), part.sample(p[0], p[1]).to_bits(), "at {p:?}");
    }
}

#[cfg(test)]
mod frame_lidar_tests {
    use super::*;
    use crate::geo::latlon_to_utm;

    /// Geographic lidar pixels (0.00002 deg, as the national lidar's) made by nearest-
    /// neighbour copy of a 2 m UTM grid of a sloping plane, read in a world frame: the
    /// grid's nodes are recovered and block-averaged onto 2 m nodes at whole multiples of
    /// 2 m in the frame, each node the plain mean of the source nodes in its square.
    #[test]
    fn geographic_tiles_are_block_averaged_onto_the_frame() {
        let dir = std::env::temp_dir().join(format!("m7-geotiff-frame-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("dtm")).unwrap();
        let zone = 33;
        // The source grid: nodes at E = 0.6, N = 1.3 mod 2 m; a plane over them.
        let (pe, pn, cell) = (0.6, 1.3, 2.0);
        let plane = |e: f64, n: f64| 50.0 + 0.05 * (e - 424000.0) - 0.03 * (n - 4208000.0);
        let snap = |v: f64, ph: f64| ph + cell * ((v - ph) / cell).round();
        // A tile of 400 x 400 pixels from (38.03 N, 14.13 E), north-west corner.
        let (w, h, px, corner) = (400usize, 400usize, 0.00002, [14.13, 38.03]);
        let mut data = vec![0.0f32; w * h];
        for r in 0..h {
            for c in 0..w {
                let (lat, lon) = (corner[1] - (r as f64 + 0.5) * px, corner[0] + (c as f64 + 0.5) * px);
                let u = latlon_to_utm(lat, lon, zone);
                data[r * w + c] = plane(snap(u[0], pe), snap(u[1], pn)) as f32;
            }
        }
        std::fs::write(dir.join("dtm/a_DTM.tif"), crate::tiff::tests::geotiff(w, h, &data, [px, px], corner)).unwrap();
        // The window: a UTM box well inside the tile.
        let mid = latlon_to_utm(38.026, 14.134, zone);
        let bbox = [(mid[0] - 250.0).round(), (mid[1] - 300.0).round(), (mid[0] + 250.0).round(), (mid[1] + 300.0).round()];
        let m = Window { zone, bbox, cell, dtm_dir: "dtm".into(), dsm_dir: "dsm".into(), pano_dir: String::new(), terrain_format: TerrainFormat::GeoTiffGeographic };
        let frame = LocalFrame::tangent(38.026, 14.134, zone);
        let l = read_lidar(&dir, &frame, &m).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(l.dsm.is_none());
        assert!(l.note.contains("world frame"), "{}", l.note);
        let d = &l.dtm;
        assert_eq!((d.x0 % 2.0, d.z0 % 2.0, d.cell), (0.0, 0.0, 2.0));
        // Inside the window (4 m in from its edges): every node with data is the mean of
        // the source nodes whose positions in the frame fall in its square, found here
        // directly (each node's own position, not interpolated along its row; to the f32 of
        // the pixels); a plane's mean is its value at their centroid, within 1.42 m of the
        // node.
        let (mut inside, mut holes, mut checked) = (0, 0, 0);
        for k in 0..d.nz {
            for i in 0..d.nx {
                let p = [d.x0 + 2.0 * i as f64, d.z0 + 2.0 * k as f64];
                let ll = frame.local_to_latlon(p);
                let u = latlon_to_utm(ll[0], ll[1], zone);
                if u[0] < bbox[0] + 4.0 || u[0] > bbox[2] - 4.0 || u[1] < bbox[1] + 4.0 || u[1] > bbox[3] - 4.0 {
                    continue;
                }
                inside += 1;
                let v = d.at(i, k);
                if !v.is_finite() {
                    holes += 1;
                    continue;
                }
                assert!((v - plane(u[0], u[1])).abs() < 0.0584 * 1.42, "at {p:?}: {v} vs {}", plane(u[0], u[1]));
                if (i + k) % 17 == 0 {
                    let (e0, n0) = (snap(u[0], pe), snap(u[1], pn));
                    let (mut sum, mut n) = (0.0, 0);
                    for a in -2..=2 {
                        for b in -2..=2 {
                            let (e, nn) = (e0 + a as f64 * cell, n0 + b as f64 * cell);
                            let q = frame.to_local([e, nn]);
                            if (q[0] / 2.0 + 0.5).floor() as i64 == (p[0] / 2.0).round() as i64 && (q[1] / 2.0 + 0.5).floor() as i64 == (p[1] / 2.0).round() as i64 {
                                sum += plane(e, nn);
                                n += 1;
                            }
                        }
                    }
                    assert!(n > 0 && (sum / n as f64 - v).abs() < 1e-5, "at {p:?}: {v} vs {} of {n}", sum / n as f64);
                    checked += 1;
                }
            }
        }
        // (the frame is turned about half a degree against the grid here: a square now and
        // then holds no node)
        assert!(inside > 70_000 && checked > 3000, "{inside} {checked}");
        assert!(holes * 50 < inside, "{holes} holes of {inside}");
        eprintln!("{inside} nodes inside, {holes} holes, {checked} checked against the rule");
    }
}

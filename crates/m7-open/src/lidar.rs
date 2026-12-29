//! The lidar of a region of the input folder, read onto the 2 m nodes of a frame: what a
//! region is ([`Region`], from its files alone), a grid of heights ([`Dem`]), and the
//! terrain and surface models on one grid ([`Region::read`]).

use crate::geo::{latlon_to_utm, utm_to_latlon, Tangent};
use crate::heights::{zone_of, Tile};
use crate::mosaic::Mosaic;
use crate::nodes::{each, Grid, Sums, BAND, MOST};
use crate::survey::Survey;
use m7_inputs::{Entry, Inputs, Source};
use m7_open_format::NODE;

/// How much wider than the nodes are apart a pixel may be: a map's metres are up to so much
/// longer or shorter than the ground's (an equal-area map of a continent: 1 % at its edges).
const WIDER: f64 = 1.02;
/// The longest side of a region [m]: more is a file in a wrong place.
const LONG: f64 = 500_000.0;

/// Files of one kind of a region, in the list's order.
#[derive(Clone)]
pub struct Files<'a> {
    pub inputs: &'a Inputs,
    pub entries: Vec<&'a Entry>,
}

impl Files<'_> {
    pub fn bytes(&self, e: &Entry) -> Result<Vec<u8>, String> {
        self.inputs.bytes(&e.path)
    }
}

/// A region's lidar: the files whose role is `ground` (the bare-earth terrain model) and those
/// whose role is `surface` (the first-return surface model), of one source.
pub struct Region<'a> {
    pub name: &'a str,
    /// Its source's place among the inputs'.
    pub source: usize,
    ground: Files<'a>,
    surface: Files<'a>,
    /// The spacing of the metric grid its pixels are copies of [m], where they are.
    copies: Option<f64>,
    /// The file that lies farthest from the others.
    last: &'a str,
    /// What a surveyed map says of its ground, in place of the files above: such a region has no lidar.
    pub survey: Option<Survey>,
    /// The UTM zone its middle lies in.
    pub zone: u32,
    /// The box round its terrain files [xmin, ymin, xmax, ymax], UTM, on whole even metres.
    pub bbox: [f64; 4],
}

/// The box [x0, y0, x1, y1] round points.
pub fn hull(all: impl IntoIterator<Item = [f64; 2]>) -> [f64; 4] {
    all.into_iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[0]), a[3].max(b[1])])
}

/// The middle of the box round points.
fn middle(all: &[[f64; 2]]) -> [f64; 2] {
    let b = hull(all.iter().copied());
    [0.5 * (b[0] + b[2]), 0.5 * (b[1] + b[3])]
}

/// The UTM zone the middle of these latitudes and longitudes lies in, and the box round them there on
/// whole nodes.
fn placed(round: &[[f64; 2]]) -> (u32, [f64; 4]) {
    let b = hull(round.iter().copied());
    let zone = zone_of(0.5 * (b[1] + b[3]));
    let [a, b, c, d] = hull(round.iter().map(|p| latlon_to_utm(p[0], p[1], zone))).map(|v| v / NODE);
    // (a side that lies on a whole one but for the last digits is there)
    (zone, [(a + 1e-6).floor(), (b + 1e-6).floor(), (c - 1e-6).ceil(), (d - 1e-6).ceil()].map(|v| v * NODE))
}

/// The spacing a source's description gives the grid its pixels are copies of [m]; the map that
/// grid lies on is UTM's, of the zone of the region.
fn copies(s: &Source) -> Result<Option<f64>, String> {
    let (cell, on) = match (s.says("copied_cells_m"), s.says("copied_cells_on")) {
        (None, None) => return Ok(None),
        (cell, on) => (cell.unwrap_or("nothing"), on.unwrap_or("nothing")),
    };
    let size = cell.parse::<f64>().ok().filter(|c| *c > 0.0 && *c <= NODE).filter(|_| on == "UTM");
    size.map(Some).ok_or(format!("'{}': pixels that are copies of cells of {cell} m on {on}: this baker finds cells of {NODE} m or less on UTM", s.name))
}

/// The path of the file that lies farthest from the others of its region, by where each lies (latitudes and
/// longitudes). One file with a wrong place would make the region's box as large as the earth: that is refused.
fn farthest<'a>(name: &str, outlines: &[(&'a str, Vec<[f64; 2]>)]) -> Result<&'a str, String> {
    let mut middles: Vec<[f64; 2]> = outlines.iter().map(|o| middle(&o.1)).collect();
    let usual = [0, 1].map(|d| {
        middles.sort_by(|a, b| a[d].total_cmp(&b[d]));
        middles[middles.len() / 2][d]
    });
    let off = |o: &[[f64; 2]]| {
        let m = middle(o);
        (m[0] - usual[0]).hypot((m[1] - usual[1]) * usual[0].to_radians().cos())
    };
    let last = outlines.iter().max_by(|a, b| off(&a.1).total_cmp(&off(&b.1))).map_or("", |o| o.0);
    let all = hull(outlines.iter().flat_map(|o| o.1.iter().copied()));
    let sides = [(all[2] - all[0]) * 111_320.0, (all[3] - all[1]) * 111_320.0 * all[0].abs().min(all[2].abs()).to_radians().cos()];
    if sides[0].max(sides[1]) > LONG || sides[0] * sides[1] > MOST as f64 * NODE * NODE {
        return Err(format!("{name}: a grid of {:.0} km by {:.0} km, more than is in memory at once; {last} lies farthest from the others", sides[0] / 1000.0, sides[1] / 1000.0));
    }
    Ok(last)
}

impl<'a> Region<'a> {
    /// The region of this name; None where it has no lidar.
    pub fn of(inputs: &'a Inputs, name: &'a str) -> Result<Option<Region<'a>>, String> {
        let files = |role: &str| Files { inputs, entries: inputs.entries().iter().filter(|e| e.region() == name && e.role == role).collect() };
        let (ground, surface) = (files("ground"), files("surface"));
        let Some(first) = ground.entries.first() else {
            let surveyed = files("surveyed");
            if surface.entries.is_empty() && !surveyed.entries.is_empty() {
                return Region::surveyed(name, surveyed).map(Some);
            }
            if !surface.entries.is_empty() {
                return Err(format!("{name}: a surface model and no terrain model"));
            }
            // (outlines are read with their region: without ground these would be left out without a word)
            return files("outlines").entries.first().map_or(Ok(None), |e| Err(format!("{}: outlines of houses in a region without ground", e.path)));
        };
        let source = &inputs.sources()[first.source];
        if let Some(e) = ground.entries.iter().chain(&surface.entries).find(|e| e.source != first.source) {
            return Err(format!("{}: a region is one lidar's, '{}' beside '{}'", e.path, inputs.sources()[e.source].name, source.name));
        }
        if let Some(e) = files("surveyed").entries.first() {
            return Err(format!("{}: a surveyed map in a lidar's region: it is a region of its own", e.path));
        }
        let copies = copies(source)?;
        let mut outlines = Vec::new();
        for (files, e) in [&ground, &surface].into_iter().flat_map(|f| f.entries.iter().map(move |e| (f, *e))) {
            let t = Tile::of(files, e)?;
            let p = t.pixel();
            // (copies may be a little farther apart than the cells: some of those are then skipped)
            if p.iter().any(|p| *p > copies.map_or(NODE * WIDER, |c| 1.5 * c)) {
                return Err(format!("{}: pixels of {:.2} m by {:.2} m: the ground's nodes are {NODE} m apart, and only pixels as close or closer are averaged onto them", t.path, p[0], p[1]));
            }
            outlines.push((e, t.outline()));
        }
        let last = farthest(name, &outlines.iter().map(|(e, o)| (e.path.as_str(), o.clone())).collect::<Vec<_>>())?;
        let round: Vec<[f64; 2]> = outlines.iter().filter(|o| o.0.role == "ground").flat_map(|o| o.1.iter().copied()).collect();
        // The zone its middle lies in: a wrong one stops the bake, no grid being found in it
        // (`Mosaic::lattice`).
        let (zone, bbox) = placed(&round);
        Ok(Some(Region { name, last, source: first.source, ground, surface, copies, survey: None, zone, bbox }))
    }

    /// The region of a surveyed map, of one source.
    fn surveyed(name: &'a str, files: Files<'a>) -> Result<Region<'a>, String> {
        let first = files.entries[0];
        if let Some(e) = files.entries.iter().find(|e| e.source != first.source) {
            return Err(format!("{}: a region is one map's, '{}' beside '{}'", e.path, files.inputs.sources()[e.source].name, files.inputs.sources()[first.source].name));
        }
        let (survey, boxes) = Survey::of(&files)?;
        let outlines: Vec<_> = boxes.into_iter().map(|(path, b)| (path, vec![[b[0], b[1]], [b[2], b[3]]])).collect();
        let last = farthest(name, &outlines)?;
        let (zone, bbox) = placed(&survey.places());
        let none = || Files { inputs: files.inputs, entries: Vec::new() };
        Ok(Region { name, last, source: first.source, ground: none(), surface: none(), copies: None, survey: Some(survey), zone, bbox })
    }

    /// The box round the region in a frame.
    pub fn bounds(&self, frame: &Tangent) -> [f64; 4] {
        let b = self.bbox;
        let sides = (0..=100).map(|n| n as f64 / 100.0).flat_map(|f| {
            let (e, n) = (b[0] + (b[2] - b[0]) * f, b[1] + (b[3] - b[1]) * f);
            [[e, b[1]], [e, b[3]], [b[0], n], [b[2], n]]
        });
        hull(sides.map(|u| {
            let ll = utm_to_latlon(u[0], u[1], self.zone);
            frame.latlon_to_local(ll[0], ll[1])
        }))
    }

    /// The region's two models on the nodes of a frame, at whole multiples of [`NODE`] there: the
    /// nodes the game's ground lattice is anchored on. A node without a source cell is a hole.
    ///
    /// The files' own pixels are averaged ([`crate::nodes`]). Where they are copies of a metric
    /// grid's cells, that grid is found again ([`Mosaic::lattice`], [`Mosaic::reconstruct`]) and
    /// averaged by the same rule.
    pub fn read(&self, frame: &Tangent) -> Result<Lidar, String> {
        let name = &self.ground.inputs.sources()[self.source].name;
        let of_utm = |u: [f64; 2]| {
            let ll = utm_to_latlon(u[0], u[1], self.zone);
            frame.latlon_to_local(ll[0], ll[1])
        };
        let bounds = self.bounds(frame);
        let model = |files: &Files| -> Result<(Dem, Option<[f64; 2]>), String> {
            let mut sums = Sums::new(bounds, NODE).map_err(|x| format!("{}: {x}; {} lies farthest from the others", self.name, self.last))?;
            if let Some(cell) = self.copies {
                let m = Mosaic::load(files)?;
                let phase = m.lattice(self.zone, cell).ok_or(format!("{name}: no {cell} m UTM grid found under its pixels"))?.0;
                let g = m.reconstruct(self.zone, phase, cell, self.bbox);
                let local = |c: f64, r: f64| of_utm([g.e0 + c * g.cell, g.n0 - r * g.cell]);
                let g = Grid { cols: g.nx, rows: g.nz, h: &g.h, local: &local };
                each(g.rows.div_ceil(BAND), |n| g.band(n, NODE)).iter().for_each(|p| sums.add(p));
                return Ok((sums.means(), Some(phase)));
            }
            let parts = each(files.entries.len(), |n| {
                let e = files.entries[n];
                let t = Tile::of(files, e)?;
                let h = t.heights(files, e)?;
                let local = |c: f64, r: f64| {
                    let ll = t.latlon(c, r);
                    frame.latlon_to_local(ll[0], ll[1])
                };
                let g = Grid { cols: t.cols, rows: t.rows, h: &h, local: &local };
                Ok::<_, String>((0..g.rows.div_ceil(BAND)).map(|n| g.band(n, NODE)).collect::<Vec<_>>())
            });
            for p in parts {
                p?.iter().for_each(|p| sums.add(p));
            }
            Ok((sums.means(), None))
        };
        let (dtm, a) = model(&self.ground)?;
        if self.surface.entries.is_empty() {
            return Ok(Lidar { dtm, dsm: None });
        }
        let (dsm, b) = model(&self.surface)?;
        if let (Some(a), Some(b)) = (a, b) {
            if (0..2).any(|k| (a[k] - b[k]).abs() >= 0.05) {
                return Err(format!("{name}: the surface model's grid lies at {b:?}, the terrain model's at {a:?}"));
            }
        }
        Ok(Lidar { dtm, dsm: Some(dsm) })
    }
}

/// Heights on the nodes of a local frame, [`NODE`] metres apart (NaN = no data).
pub struct Dem {
    pub x0: f64,
    pub z0: f64,
    pub nx: usize,
    pub nz: usize,
    pub h: Vec<f64>,
}

impl Dem {
    pub fn at(&self, i: usize, k: usize) -> f64 {
        self.h[k * self.nx + i]
    }
}

/// The lidar models of a region on one local grid.
pub struct Lidar {
    /// Bare-earth terrain model.
    pub dtm: Dem,
    /// First-return surface model (ground, vegetation, buildings, bridge decks), if its
    /// files are there.
    pub dsm: Option<Dem>,
}

#[cfg(test)]
mod frame_lidar_tests {
    use super::*;
    use crate::geo::LocalFrame;

    /// Geographic lidar pixels (0.00002 deg) made by nearest-
    /// neighbour copy of a 2 m UTM grid of a sloping plane, read in a world frame: the
    /// grid's nodes are recovered and block-averaged onto 2 m nodes at whole multiples of
    /// 2 m in the frame, each node the plain mean of the source nodes in its square.
    #[test]
    fn geographic_tiles_are_block_averaged_onto_the_frame() {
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
        let s = crate::outside::sources(&[("r/ground/a.tif".into(), crate::outside::geotiff(w, h, &data, [px, px], corner, 4326), crate::outside::COPIED)]);
        let r = &s.regions().unwrap()[0];
        let bbox = r.bbox;
        assert_eq!((r.zone, bbox.map(|v| v % 2.0)), (zone, [0.0; 4]));
        let frame = LocalFrame::tangent(38.026, 14.134, zone);
        let l = r.read(&frame.tangent.unwrap()).unwrap();
        assert!(l.dsm.is_none());
        let d = &l.dtm;
        assert_eq!((d.x0 % 2.0, d.z0 % 2.0), (0.0, 0.0));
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

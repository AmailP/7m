//! The lidar of a region of the input folder, read onto the 2 m nodes of a frame: what a
//! region is ([`Region`], from its files alone), a grid of heights ([`Dem`]), and the
//! terrain and surface models on one grid ([`Region::read`]).

use crate::ascgrid;
use crate::geo::{latlon_to_utm, LocalFrame};
use crate::mosaic::{self, Mosaic};
use crate::{tiff, NATIONAL, TRENTO};
use m7_inputs::{Entry, Inputs, Source};
use m7_open_format::NODE;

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

/// A region's lidar: `<region>/ground/` (the bare-earth terrain model) and
/// `<region>/surface/` (the first-return surface model), of one source.
pub struct Region<'a> {
    pub source: Source,
    ground: Files<'a>,
    surface: Files<'a>,
    /// The UTM zone of the source's grid.
    pub zone: u32,
    /// The box round its terrain files [xmin, ymin, xmax, ymax], UTM, on whole even metres.
    pub bbox: [f64; 4],
}

/// The box round boxes.
fn hull(all: impl IntoIterator<Item = [f64; 4]>) -> [f64; 4] {
    all.into_iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
}

impl<'a> Region<'a> {
    pub fn of(inputs: &'a Inputs, name: &str) -> Result<Region<'a>, String> {
        let files = |kind: &str| Files { inputs, entries: inputs.entries().iter().filter(|e| e.path.rsplit_once('/').is_some_and(|p| p.0 == format!("{name}/{kind}"))).collect() };
        let (ground, surface) = (files("ground"), files("surface"));
        let source = ground.entries.first().ok_or(format!("{name}: no terrain model in {name}/ground"))?.source;
        for e in inputs.entries().iter().filter(|e| e.region() == name) {
            if !ground.entries.contains(&e) && !surface.entries.contains(&e) {
                return Err(format!("{}: a region's files are in {name}/ground and {name}/surface", e.path));
            }
            if e.source != source || (e.source != NATIONAL && e.source != TRENTO) {
                return Err(format!("{}: a region is one lidar's, '{}' beside '{}'", e.path, e.source.name, source.name));
            }
        }
        let named = |e: &Entry, x: String| format!("{}: {x}", e.path);
        let (zone, bbox) = if source == TRENTO {
            // The Province's own zone, ETRS89 / UTM 32N (EPSG:25832).
            let of = |e: &&Entry| ascgrid::header(&ground.bytes(e)?).map(|h| h.bbox()).map_err(|x| named(e, x));
            (32, hull(ground.entries.iter().map(of).collect::<Result<Vec<_>, _>>()?))
        } else {
            let of = |e: &&Entry| tiff::read_f32(&ground.bytes(e)?).and_then(|r| mosaic::extent(&r)).map_err(|x| named(e, x));
            let d = ground.entries.iter().map(of).collect::<Result<Vec<_>, _>>()?;
            // The zone its middle lies in: a wrong one stops the bake, no grid being found
            // in it (`Mosaic::lattice`).
            let b = hull(d.iter().copied());
            let zone = ((0.5 * (b[0] + b[2]) + 180.0) / 6.0).floor() as u32 + 1;
            let corners = d.iter().flat_map(|b| [[b[1], b[0]], [b[1], b[2]], [b[3], b[0]], [b[3], b[2]]]);
            (zone, hull(corners.map(|c| latlon_to_utm(c[0], c[1], zone)).map(|u| [u[0], u[1], u[0], u[1]])))
        };
        let [a, b, c, d] = bbox.map(|v| v / NODE);
        Ok(Region { source, ground, surface, zone, bbox: [a.floor(), b.floor(), c.ceil(), d.ceil()].map(|v| v * NODE) })
    }

    /// The region's two models on the nodes of a frame, at whole multiples of [`NODE`] there: the
    /// nodes the game's ground lattice is anchored on. A node without a source cell is a hole.
    ///
    /// The Province's cells are averaged as they are ([`ascgrid::load_frame`]). The national
    /// lidar's geographic pixels are nearest-neighbour copies of a 2 m UTM grid: that grid is
    /// recovered ([`Mosaic::lattice`], [`Mosaic::reconstruct`]) and averaged by the same rule
    /// ([`ascgrid::grid_frame`]).
    pub fn read(&self, frame: &LocalFrame) -> Result<Lidar, String> {
        let to_local = |u: [f64; 2]| frame.to_local(u);
        let model = |files: &Files| -> Result<(Dem, Option<[f64; 2]>), String> {
            if self.source == TRENTO {
                return Ok((ascgrid::load_frame(files, self.bbox, NODE, &to_local)?, None));
            }
            let m = Mosaic::load(files)?;
            let phase = m.lattice(self.zone, NODE).ok_or(format!("{}: no {NODE} m UTM grid found under the geographic pixels", self.source.name))?.0;
            Ok((ascgrid::grid_frame(&m.reconstruct(self.zone, phase, NODE, self.bbox), self.bbox, NODE, &to_local)?, Some(phase)))
        };
        let (dtm, a) = model(&self.ground)?;
        if self.surface.entries.is_empty() {
            return Ok(Lidar { dtm, dsm: None });
        }
        let (dsm, b) = model(&self.surface)?;
        if let (Some(a), Some(b)) = (a, b) {
            if (0..2).any(|k| (a[k] - b[k]).abs() >= 0.05) {
                return Err(format!("{}: the surface model's grid lies at {b:?}, the terrain model's at {a:?}", self.source.name));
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

    /// Geographic lidar pixels (0.00002 deg, as the national lidar's) made by nearest-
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
        let s = crate::outside::sources(&[("r/ground/a.tif".into(), tiff::tests::geotiff(w, h, &data, [px, px], corner), NATIONAL)]);
        let r = &s.regions().unwrap()[0];
        let bbox = r.bbox;
        assert_eq!((r.zone, bbox.map(|v| v % 2.0)), (zone, [0.0; 4]));
        let frame = LocalFrame::tangent(38.026, 14.134, zone);
        let l = r.read(&frame).unwrap();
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

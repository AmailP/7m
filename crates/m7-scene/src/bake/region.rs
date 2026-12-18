//! Region bakes (`m7-bake --region`): a scene covering one box of a scene's frame, baked in
//! seconds instead of the whole scene's minute, for iterating on the map (see docs/real-roads.md,
//! "Editing the map").
//!
//! The same pipeline runs on cropped inputs: the terrain model, the orthophotos and the
//! OSM ways and nodes are cut to the box plus [`TERRAIN_MARGIN`]; the route is the full
//! scene's route (made from every way, as in the full bake) kept where it runs within the
//! box plus [`ROUTE_MARGIN`], with its usual end barriers and turning areas there; links
//! and streets leaving that box end in a barrier at its edge. Everything is in the full
//! scene's frame and on its terrain grid nodes, so inside the box the terrain, roads,
//! walls, buildings and props come out as in the full bake; the margins absorb what
//! differs at the cuts (the barriers, profiles fitted to shorter lines). Not the same:
//! the stations along the roads (they count from the region's cut, so the road surface's
//! roughness patches and the places' stations differ), the far field (made from the
//! cropped grid) and whatever the game seeds by an element's index in its list (building
//! facade colours, tree shapes; the lists are shorter).

use super::input::{Manifest, Node, Way};
use super::line::{self, P2};
use super::network::LinkLine;
use crate::format::{prop, Scene};
use crate::geo::LocalFrame;

/// Inputs (terrain, orthophotos, OSM data) are kept this far beyond the box [m].
pub const TERRAIN_MARGIN: f64 = 400.0;
/// Roads are kept this far beyond the box (their barriers and turning areas stand in this
/// margin, and the profiles' end effects stay in it) [m].
pub const ROUTE_MARGIN: f64 = 200.0;

/// A region to bake: the scene name and title it is written under, and the box
/// [x0, z0, x1, z1] in the scene's local frame [m].
#[derive(Clone, Debug)]
pub struct Region {
    pub name: String,
    pub title: String,
    pub bbox: [f64; 4],
}

impl Region {
    /// The box grown by `m` on every side.
    pub fn grown(&self, m: f64) -> [f64; 4] {
        [self.bbox[0] - m, self.bbox[1] - m, self.bbox[2] + m, self.bbox[3] + m]
    }
}

/// Parse `--region` for a scene: a preset name of the spec, or `X0,Z0,X1,Z1` [m].
/// A preset is written under its own scene name, a box under `Spec::region_scene`.
pub fn parse(arg: &str, spec: &super::spec::Spec) -> Result<Region, String> {
    let (name, bbox) = if let Some(r) = spec.regions.iter().find(|r| r.name == arg) {
        (r.scene, r.bbox)
    } else {
        let v: Vec<f64> = arg.split(',').map(|s| s.trim().parse::<f64>()).collect::<Result<_, _>>().map_err(|_| {
            format!("--region {arg}: not a preset ({}) nor X0,Z0,X1,Z1 in scene metres", spec.regions.iter().map(|r| r.name).collect::<Vec<_>>().join(", "))
        })?;
        if v.len() != 4 {
            return Err(format!("--region {arg}: need four numbers X0,Z0,X1,Z1"));
        }
        let Some(name) = spec.region_scene else {
            return Err(format!("scene {} has no region scene name for a box (spec::Spec::region_scene)", spec.name));
        };
        (name, [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])])
    };
    if bbox[2] - bbox[0] < 50.0 || bbox[3] - bbox[1] < 50.0 {
        return Err(format!("--region {arg}: the box must be at least 50 m each way"));
    }
    Ok(Region {
        name: name.to_string(),
        title: format!("{} \u{2014} REGION BAKE x {:.0}..{:.0}, z {:.0}..{:.0} (not the full scene)", spec.title, bbox[0], bbox[2], bbox[1], bbox[3]),
        bbox,
    })
}

fn inside(b: [f64; 4], p: P2) -> bool {
    p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3]
}

/// The manifest's window cut to the box `b` (local) grown by `margin`, on whole terrain
/// cells from the window's own edges (so the grid's nodes stay where the full bake has
/// them); the orthophoto tiles reduced to those overlapping it.
///
/// Returns the cut window's first node as a node (column, row from the north) of the full
/// window's grid.
pub fn crop_manifest(m: &mut Manifest, frame: &LocalFrame, b: [f64; 4]) -> Result<(usize, usize), String> {
    let c = m.cell;
    let lo = frame.to_utm([b[0], b[3]]);
    let hi = frame.to_utm([b[2], b[1]]);
    let snap_lo = |old: f64, want: f64| if want <= old { old } else { old + c * ((want - old) / c).floor() };
    let snap_hi = |old: f64, want: f64| if want >= old { old } else { old - c * ((old - want) / c).floor() };
    let bb = [snap_lo(m.bbox[0], lo[0]), snap_lo(m.bbox[1], lo[1]), snap_hi(m.bbox[2], hi[0]), snap_hi(m.bbox[3], hi[1])];
    if bb[2] - bb[0] < 10.0 * c || bb[3] - bb[1] < 10.0 * c {
        return Err(format!("region x {:.0}..{:.0}, z {:.0}..{:.0} lies outside the data window", b[0], b[2], b[1], b[3]));
    }
    let at = (((bb[0] - m.bbox[0]) / c).round() as usize, ((m.bbox[3] - bb[3]) / c).round() as usize);
    m.bbox = bb;
    m.tiles.retain(|(_, t)| t[0] < bb[2] && t[2] > bb[0] && t[1] < bb[3] && t[3] > bb[1]);
    Ok(at)
}

/// The polyline's longest run inside `b`, its ends moved onto the box's edge where it
/// leaves it; the distance along `pts` where the run starts and where it ends, and whether
/// it was cut at each end. None if no segment is inside.
fn inside_run(pts: &[P2], b: [f64; 4]) -> Option<(Vec<P2>, f64, f64, [bool; 2])> {
    let n = pts.len();
    let ins: Vec<bool> = pts.iter().map(|p| inside(b, *p)).collect();
    let mut best: Option<(usize, usize)> = None;
    let mut i = 0;
    while i < n {
        if ins[i] {
            let j = (i..n).find(|&j| !ins[j]).unwrap_or(n) - 1;
            if best.is_none_or(|(a, z)| j - i > z - a) {
                best = Some((i, j));
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    let (a, z) = best?;
    let cum: Vec<f64> = std::iter::once(0.0).chain(pts.windows(2).scan(0.0, |s, w| {
        *s += line::dist(w[0], w[1]);
        Some(*s)
    })).collect();
    // (the point where segment p -> q, p inside, crosses the box's edge)
    let exit = |p: P2, q: P2| -> (P2, f64) {
        let mut f: f64 = 1.0;
        for ax in 0..2 {
            let d = q[ax] - p[ax];
            if d > 0.0 && q[ax] > b[ax + 2] {
                f = f.min((b[ax + 2] - p[ax]) / d);
            } else if d < 0.0 && q[ax] < b[ax] {
                f = f.min((b[ax] - p[ax]) / d);
            }
        }
        let f = f.clamp(0.0, 1.0);
        ([p[0] + f * (q[0] - p[0]), p[1] + f * (q[1] - p[1])], f)
    };
    let mut out = Vec::new();
    let mut d0 = cum[a];
    if a > 0 {
        let (e, f) = exit(pts[a], pts[a - 1]);
        d0 = cum[a] - f * (cum[a] - cum[a - 1]);
        out.push(e);
    }
    out.extend_from_slice(&pts[a..=z]);
    let mut d1 = cum[z];
    if z + 1 < n {
        let (e, f) = exit(pts[z], pts[z + 1]);
        d1 = cum[z] + f * (cum[z + 1] - cum[z]);
        out.push(e);
    }
    out.dedup_by(|p, q| line::dist(*p, *q) < 1e-6);
    (out.len() >= 2).then_some((out, d0, d1, [a > 0, z + 1 < n]))
}

/// The OSM data cut to the box `b`: nodes inside it, ways reaching into it (whole: what
/// is built of them beyond the terrain is dropped at the end, `drop_outside`); the route's
/// ways (`keep`), the coastline and the railway whole wherever they are (the tracks chain
/// into the same lines, sampled at the same points, as in the full bake).
pub fn crop_osm(ways: &mut Vec<Way>, nodes: &mut Vec<Node>, b: [f64; 4], keep: &[u64]) {
    nodes.retain(|n| inside(b, n.p));
    ways.retain(|w| {
        if keep.contains(&w.id) || w.tag("natural") == Some("coastline") || w.tag("railway").is_some() {
            return true;
        }
        let bb = w.pts.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |a, p| [a[0].min(p[0]), a[1].min(p[1]), a[2].max(p[0]), a[3].max(p[1])]);
        !(bb[0] > b[2] || bb[2] < b[0] || bb[1] > b[3] || bb[3] < b[1])
    });
}

/// The sample range [lo, hi] of a route line `smooth` kept in a region: its longest run
/// within `b` inside [lo, hi].
pub fn route_range(smooth: &[P2], lo: usize, hi: usize, b: [f64; 4]) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    let mut i = lo;
    while i <= hi {
        if inside(b, smooth[i]) {
            let j = (i..=hi).find(|&j| !inside(b, smooth[j])).unwrap_or(hi + 1) - 1;
            if best.is_none_or(|(a, z)| j - i > z - a) {
                best = Some((i, j));
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    best.filter(|(a, z)| z - a >= 50)
}

/// The points of `pts[lo..=hi]` near the box `b`: the run from the first point inside it
/// (moved back to the phase `step` from `lo`: a subsampling every `step` points picks the
/// same points as over the whole range) to the last.
pub fn near_run(pts: &[P2], lo: usize, hi: usize, step: usize, b: [f64; 4]) -> Vec<P2> {
    let Some(f) = (lo..=hi).find(|&i| inside(b, pts[i])) else { return Vec::new() };
    let l = (lo..=hi).rev().find(|&i| inside(b, pts[i])).unwrap_or(f);
    pts[lo + (f - lo) / step * step..=l].to_vec()
}

/// Links and streets cut to the box `b`: a line leaving it (before its own cut, if it has
/// one) ends at its edge, with a barrier `runout` before that end; one starting outside it
/// is kept along its longest run inside it. Lines with nothing inside are dropped. Returns
/// how many were cut.
pub fn clip_lines(lines: &mut Vec<LinkLine>, b: [f64; 4], runout: f64) -> usize {
    let mut cut = 0;
    lines.retain_mut(|l| {
        let cum: Vec<f64> = std::iter::once(0.0)
            .chain(l.pts.windows(2).scan(0.0, |s, w| {
                *s += line::dist(w[0], w[1]);
                Some(*s)
            }))
            .collect();
        // (what is built of it: up to its cut and the runout beyond)
        let used = l.cut.map_or(f64::INFINITY, |c| c + runout);
        let out = (0..l.pts.len()).find(|&i| !inside(b, l.pts[i]) && (i == 0 || cum[i - 1] < used));
        let Some(j) = out else { return true };
        let (pts, d0, d1) = if j > 0 {
            // (from its start to where it leaves the box)
            let (p, q) = (l.pts[j - 1], l.pts[j]);
            let Some((run, ..)) = inside_run(&[p, q], b) else { return false };
            let e = run[run.len() - 1];
            let mut pts = l.pts[..j].to_vec();
            pts.push(e);
            pts.dedup_by(|p, q| line::dist(*p, *q) < 1e-6);
            (pts, 0.0, cum[j - 1] + line::dist(p, e))
        } else {
            let Some((pts, d0, d1, _)) = inside_run(&l.pts, b) else { return false };
            (pts, d0, d1)
        };
        if pts.len() < 2 {
            return false;
        }
        let len = d1 - d0;
        let shift = |v: &mut Vec<(f64, f64, String)>| {
            v.retain(|r| r.1 > d0 && r.0 < d1);
            for r in v.iter_mut() {
                *r = ((r.0 - d0).max(0.0), (r.1 - d0).min(len), r.2.clone());
            }
        };
        shift(&mut l.tunnels);
        shift(&mut l.bridges);
        l.parts.retain(|r| r.1 > d0 && r.0 < d1);
        for r in l.parts.iter_mut() {
            *r = ((r.0 - d0).max(0.0), (r.1 - d0).min(len), r.2);
        }
        let at = (len - runout).max(0.0);
        l.cut = Some(l.cut.map(|c| c - d0).filter(|c| *c > 0.0).map_or(at, |c| c.min(at)));
        l.pts = pts;
        cut += 1;
        true
    });
    cut
}

/// What lies wholly outside the box `b` taken out of a region's scene (landmarks and
/// other hand-placed features beyond it, built over the clamped edge of the cropped
/// terrain). Returns a report line.
pub fn drop_outside(scene: &mut Scene, b: [f64; 4]) -> String {
    let (nb, nt, nw, np, npl) = (scene.buildings.len(), scene.trees.len(), scene.walls.len(), scene.props.len(), scene.places.len());
    scene.buildings.retain(|x| x.pts.iter().any(|p| inside(b, *p)));
    scene.trees.retain(|x| inside(b, [x.p[0] as f64, x.p[2] as f64]));
    scene.walls.retain(|x| x.pts.iter().any(|p| inside(b, *p)));
    scene.props.retain(|x| inside(b, [x.p[0], x.p[2]]));
    // (the signs naming a place hold its index: renumbered, or no name where it went)
    let mut index = Vec::with_capacity(npl);
    let mut k = 0usize;
    for pl in &scene.places {
        index.push(inside(b, pl.p).then(|| {
            k += 1;
            k - 1
        }));
    }
    for pr in scene.props.iter_mut().filter(|x| matches!(x.kind, prop::TOWN_IN | prop::TOWN_OUT | prop::NAME_SIGN) && x.value >= 0.0) {
        pr.value = index.get(pr.value as usize).copied().flatten().map_or(-1.0, |i| i as f32);
    }
    scene.places.retain(|x| inside(b, x.p));
    let nm = scene.minor.len();
    scene.minor.retain(|x| x.pts.iter().any(|p| inside(b, [p[0], p[2]])));
    format!(
        "region: outside the terrain window dropped: {} buildings, {} trees, {} walls, {} props, {} places, {} minor roads",
        nb - scene.buildings.len(),
        nt - scene.trees.len(),
        nw - scene.walls.len(),
        np - scene.props.len(),
        npl - scene.places.len(),
        nm - scene.minor.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bake::spec;

    #[test]
    fn parses_presets_and_boxes() {
        let r = parse("village", &spec::TUSA_CEFALU).unwrap();
        assert_eq!(r.name, "tusa-village");
        assert_eq!(r.bbox, [9450.0, 950.0, 11000.0, 1750.0]);
        assert!(r.title.contains("REGION BAKE"));
        // Each preset under its own scene name; a box under the spec's.
        assert_eq!(parse("cefalu", &spec::TUSA_CEFALU).unwrap().name, "cefalu-town");
        assert_eq!(parse("10400,1200,10900,1500", &spec::TUSA_CEFALU).unwrap().name, "tusa-village");
        // Corners in either order.
        assert_eq!(parse("10900,1500,10400,1200", &spec::TUSA_CEFALU).unwrap().bbox, [10400.0, 1200.0, 10900.0, 1500.0]);
        assert!(parse("castle", &spec::TUSA_CEFALU).unwrap_err().contains("village"));
        assert!(parse("1,2,3", &spec::TUSA_CEFALU).is_err());
        assert!(parse("0,0,10,1000", &spec::TUSA_CEFALU).is_err());
        // A scene without region bakes.
        let none = spec::Spec { region_scene: None, regions: &[], ..spec::TUSA_CEFALU };
        assert!(parse("village", &none).is_err());
        // Presets but no scene name for a box.
        let presets_only = spec::Spec { region_scene: None, ..spec::TUSA_CEFALU };
        assert!(parse("cefalu", &presets_only).is_ok());
        assert!(parse("10400,1200,10900,1500", &presets_only).is_err());
    }

    #[test]
    fn near_run_keeps_the_subsampling_phase() {
        let pts: Vec<P2> = (0..100).map(|i| [i as f64, 0.0]).collect();
        let b = [33.0, -1.0, 70.0, 1.0];
        let run = near_run(&pts, 2, 99, 4, b);
        // From the last point of the phase (2, 6, 10, ...) at or before the first inside (33).
        assert_eq!(run.first().unwrap()[0], 30.0);
        assert_eq!(run.last().unwrap()[0], 70.0);
        assert!(near_run(&pts, 0, 99, 4, [200.0, 0.0, 300.0, 1.0]).is_empty());
    }

    #[test]
    fn inside_run_ends_on_the_box_edge() {
        let pts: Vec<P2> = vec![[-10.0, 0.0], [10.0, 0.0], [30.0, 0.0]];
        let (run, d0, d1, cut) = inside_run(&pts, [0.0, -1.0, 20.0, 1.0]).unwrap();
        assert!((run[0][0] - 0.0).abs() < 1e-9 && (run.last().unwrap()[0] - 20.0).abs() < 1e-9, "{run:?}");
        assert!((d0 - 10.0).abs() < 1e-9 && (d1 - 30.0).abs() < 1e-9, "{d0} {d1}");
        assert_eq!(cut, [true, true]);
    }
}

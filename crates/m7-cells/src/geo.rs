//! Map projection: geographic (ETRS89 / WGS84 latitude, longitude) to UTM (Krüger series,
//! GRS80 ellipsoid, accurate to well under a millimetre within a zone), and the scene's
//! local frame.
//!
//! Local frame (shared by every scene and by the game): **X = east, Y = up, Z = south**, in
//! metres, origin at a chosen UTM point. Right-handed (east × up = south), the same axes as
//! the parking lot (X forward/east, Z right/south). X/Z are plain UTM grid offsets, so
//! "east" is grid east (about 0.5° from true east here: meridian convergence) and lengths
//! carry the UTM scale factor (about 0.9996, i.e. 0.04 % short); both are ignored.

/// GRS80 semi-major axis [m] and flattening (ETRS89; WGS84 differs by 0.1 mm here).
const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_222_101;
const K0: f64 = 0.9996;
const FALSE_EASTING: f64 = 500_000.0;

fn series() -> (f64, f64, [f64; 4], [f64; 4]) {
    let n = F / (2.0 - F);
    let (n2, n3, n4) = (n * n, n * n * n, n * n * n * n);
    let a_rect = A / (1.0 + n) * (1.0 + n2 / 4.0 + n4 / 64.0);
    let alpha = [
        n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0 + 41.0 * n4 / 180.0,
        13.0 * n2 / 48.0 - 3.0 * n3 / 5.0 + 557.0 * n4 / 1440.0,
        61.0 * n3 / 240.0 - 103.0 * n4 / 140.0,
        49561.0 * n4 / 161280.0,
    ];
    let beta = [
        n / 2.0 - 2.0 * n2 / 3.0 + 37.0 * n3 / 96.0 - n4 / 360.0,
        n2 / 48.0 + n3 / 15.0 - 437.0 * n4 / 1440.0,
        17.0 * n3 / 480.0 - 37.0 * n4 / 840.0,
        4397.0 * n4 / 161280.0,
    ];
    (n, a_rect, alpha, beta)
}

fn central_meridian(zone: u32) -> f64 {
    (zone as f64 * 6.0 - 183.0).to_radians()
}

/// Latitude / longitude [deg] to UTM easting / northing [m] (northern hemisphere).
pub fn latlon_to_utm(lat: f64, lon: f64, zone: u32) -> [f64; 2] {
    let (_, a_rect, alpha, _) = series();
    let e = (F * (2.0 - F)).sqrt();
    let phi = lat.to_radians();
    let lam = lon.to_radians() - central_meridian(zone);
    let t = ((phi.sin()).atanh() - e * (e * phi.sin()).atanh()).sinh();
    let xi = t.atan2(lam.cos());
    let eta = (lam.sin() / (1.0 + t * t).sqrt()).atanh();
    let mut x = eta;
    let mut y = xi;
    for (j, a) in alpha.iter().enumerate() {
        let k = 2.0 * (j + 1) as f64;
        x += a * (k * xi).cos() * (k * eta).sinh();
        y += a * (k * xi).sin() * (k * eta).cosh();
    }
    [FALSE_EASTING + K0 * a_rect * x, K0 * a_rect * y]
}

/// Inverse of [`latlon_to_utm`]: UTM [m] to latitude / longitude [deg].
pub fn utm_to_latlon(e_m: f64, n_m: f64, zone: u32) -> [f64; 2] {
    let (_, a_rect, _, beta) = series();
    let e = (F * (2.0 - F)).sqrt();
    let xi = n_m / (K0 * a_rect);
    let eta = (e_m - FALSE_EASTING) / (K0 * a_rect);
    let mut xp = xi;
    let mut ep = eta;
    for (j, b) in beta.iter().enumerate() {
        let k = 2.0 * (j + 1) as f64;
        xp -= b * (k * xi).sin() * (k * eta).cosh();
        ep -= b * (k * xi).cos() * (k * eta).sinh();
    }
    // tan of the conformal latitude, then Newton for tan(geodetic latitude) (Karney 2011).
    let taup = xp.sin() / (ep.sinh() * ep.sinh() + xp.cos() * xp.cos()).sqrt();
    let e2 = e * e;
    let mut tau = taup;
    for _ in 0..8 {
        let sigma = (e * (e * tau / (1.0 + tau * tau).sqrt()).atanh()).sinh();
        let taupa = tau * (1.0 + sigma * sigma).sqrt() - sigma * (1.0 + tau * tau).sqrt();
        let dtau = (taup - taupa) / (1.0 + taupa * taupa).sqrt() * (1.0 + (1.0 - e2) * tau * tau)
            / ((1.0 - e2) * (1.0 + tau * tau).sqrt());
        tau += dtau;
        if dtau.abs() < 1e-15 {
            break;
        }
    }
    let lam = ep.sinh().atan2(xp.cos());
    [tau.atan().to_degrees(), (lam + central_meridian(zone)).to_degrees()]
}

/// The scene's local frame: X = east, Z = south. Without `tangent`, plain UTM grid metres
/// about `origin` (every scene up to the world scene). With it, the world frame
/// ([`Tangent`]): local (x, z) are its true metres, and UTM positions (the lidar's, the
/// manifest's window) go through latitude and longitude in `zone`; `origin` is then the
/// tangent point's UTM position, for reference only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalFrame {
    pub origin: [f64; 2],
    pub zone: u32,
    pub tangent: Option<Tangent>,
}

impl LocalFrame {
    /// UTM grid metres about `origin`.
    pub fn utm(origin: [f64; 2], zone: u32) -> LocalFrame {
        LocalFrame { origin, zone, tangent: None }
    }
    /// The world frame touching the earth at (lat0, lon0), its UTM inputs in `zone`.
    pub fn tangent(lat0: f64, lon0: f64, zone: u32) -> LocalFrame {
        LocalFrame { origin: latlon_to_utm(lat0, lon0, zone), zone, tangent: Some(Tangent::new(lat0, lon0)) }
    }
    /// The world frame `t`, its UTM inputs in `zone`; `origin` is the UTM position of its
    /// (0, 0).
    pub fn of_tangent(t: Tangent, zone: u32) -> LocalFrame {
        let ll = t.local_to_latlon(0.0, 0.0);
        LocalFrame { origin: latlon_to_utm(ll[0], ll[1], zone), zone, tangent: Some(t) }
    }
    /// UTM easting / northing to local (x, z).
    pub fn to_local(&self, utm: [f64; 2]) -> [f64; 2] {
        match &self.tangent {
            None => [utm[0] - self.origin[0], -(utm[1] - self.origin[1])],
            Some(t) => {
                let ll = utm_to_latlon(utm[0], utm[1], self.zone);
                t.latlon_to_local(ll[0], ll[1])
            }
        }
    }
    /// Local (x, z) to UTM easting / northing.
    pub fn to_utm(&self, p: [f64; 2]) -> [f64; 2] {
        match &self.tangent {
            None => [p[0] + self.origin[0], self.origin[1] - p[1]],
            Some(t) => {
                let ll = t.local_to_latlon(p[0], p[1]);
                latlon_to_utm(ll[0], ll[1], self.zone)
            }
        }
    }
    pub fn latlon_to_local(&self, lat: f64, lon: f64) -> [f64; 2] {
        match &self.tangent {
            None => self.to_local(latlon_to_utm(lat, lon, self.zone)),
            Some(t) => t.latlon_to_local(lat, lon),
        }
    }
    /// Local (x, z) to latitude / longitude [deg].
    pub fn local_to_latlon(&self, p: [f64; 2]) -> [f64; 2] {
        match &self.tangent {
            None => {
                let u = self.to_utm(p);
                utm_to_latlon(u[0], u[1], self.zone)
            }
            Some(t) => t.local_to_latlon(p[0], p[1]),
        }
    }
}

/// The world scene's frame (docs/superpowers/specs/2026-12-19-world-scene-design.md, 5):
/// a plane touching the earth at (lat0, lon0), X east, Z south, in metres true at that
/// point in both directions.
///
/// A place's latitude and longitude give a direction `p` on the unit sphere (as S2 takes
/// them, [`crate::s2cell::xyz_of_latlon`]); with `p0` the point's, `e` east and `n` north
/// there, `x = Ne (p . e) / (p . p0)` and `z = -Nn (p . n) / (p . p0)`, where `Ne` and
/// `Nn` are GRS80's radii of curvature at lat0 (prime vertical and meridian). Near the
/// point that is the ellipsoid's own metric to first order; away from it the meridian's
/// changing radius makes the north-south scale drift (16 parts per million at 10 km at
/// the Busa, computed) and the plane's stretch adds `r^2 / R^2` (2.5 at 10 km). Unlike the
/// UTM frame, its lengths are not shortened by the projection's scale factor and its
/// north is true north at the point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tangent {
    pub lat0: f64,
    pub lon0: f64,
    /// Radius of curvature in the prime vertical at lat0 (east-west) [m].
    pub ne: f64,
    /// Radius of curvature of the meridian at lat0 (north-south) [m].
    pub nn: f64,
    /// Unit vectors of the point, east and north there.
    pub p0: [f64; 3],
    pub e: [f64; 3],
    pub n: [f64; 3],
}

/// The S2 level of the cells whose centres the world's frames touch (about 300 km): every
/// brick under one such cell is baked in that cell's frame
/// (docs/superpowers/specs/2026-12-20-scene-bricks-v11.md).
pub const FRAME_LEVEL: u8 = 5;

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Tangent {
    pub fn new(lat0: f64, lon0: f64) -> Tangent {
        let e2 = F * (2.0 - F);
        let (sp, cp) = lat0.to_radians().sin_cos();
        let (sl, cl) = lon0.to_radians().sin_cos();
        let w = 1.0 - e2 * sp * sp;
        Tangent {
            lat0,
            lon0,
            ne: A / w.sqrt(),
            nn: A * (1.0 - e2) / (w * w.sqrt()),
            p0: crate::s2cell::xyz_of_latlon(lat0, lon0),
            e: [-sl, cl, 0.0],
            n: [-sp * cl, -sp * sl, cp],
        }
    }

    /// The frame touching the earth at the centre of `cell` (an S2 cell of any level), from
    /// the cell alone with `+ - * /` and square roots: every machine gets the same bits
    /// (IEEE 754 rounds those exactly; no `sin`, `cos` or `atan` enters). The centre's
    /// direction `p` (unit) is read as the latitude's sine `p.z` and the longitude's sine
    /// and cosine `p.y / r`, `p.x / r` with `r = sqrt(p.x^2 + p.y^2)`, exactly as
    /// [`Tangent::new`] takes them from a latitude and longitude on the sphere; `lat0` and
    /// `lon0` are for display only (their `atan2` does not enter the numbers).
    pub fn of_cell(cell: crate::s2cell::Cell) -> Tangent {
        use crate::s2cell::{st_to_uv, uv_xyz};
        let b = cell.st_bounds();
        let d = uv_xyz(cell.face, st_to_uv(0.5 * (b[0] + b[1])), st_to_uv(0.5 * (b[2] + b[3])));
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let p = d.map(|v| v / len);
        let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
        let (sp, cp, sl, cl) = (p[2], r, p[1] / r, p[0] / r);
        let e2 = F * (2.0 - F);
        let w = 1.0 - e2 * sp * sp;
        let ll = crate::s2cell::latlon_of_xyz(p);
        Tangent {
            lat0: ll[0],
            lon0: ll[1],
            ne: A / w.sqrt(),
            nn: A * (1.0 - e2) / (w * w.sqrt()),
            p0: p,
            e: [-sl, cl, 0.0],
            n: [-sp * cl, -sp * sl, cp],
        }
    }

    /// The scene bricks' frame for a place at (lat, lon) [deg]: the frame of
    /// the level-5 cell holding it ([`Tangent::of_cell`]), its origin at the cell's centre.
    /// It depends on the cell alone, so every area baked under the cell is in the same
    /// frame.
    pub fn cells(lat: f64, lon: f64) -> Tangent {
        Tangent::of_cell(crate::s2cell::Cell::of_xyz(crate::s2cell::xyz_of_latlon(lat, lon), FRAME_LEVEL))
    }

    /// Latitude / longitude [deg] to (x, z).
    pub fn latlon_to_local(&self, lat: f64, lon: f64) -> [f64; 2] {
        self.xyz_to_local(crate::s2cell::xyz_of_latlon(lat, lon))
    }

    /// A direction (any length, in the frame's hemisphere) to (x, z).
    pub fn xyz_to_local(&self, p: [f64; 3]) -> [f64; 2] {
        let d = dot(p, self.p0);
        [self.ne * dot(p, self.e) / d, -self.nn * dot(p, self.n) / d]
    }

    /// The direction (not unit length) of (x, z): `p0 + x / Ne e - z / Nn n`, linear in
    /// (x, z), so it is plain arithmetic (`s2frame`).
    pub fn local_to_xyz(&self, x: f64, z: f64) -> [f64; 3] {
        let (a, b) = (x / self.ne, -z / self.nn);
        std::array::from_fn(|k| self.p0[k] + a * self.e[k] + b * self.n[k])
    }

    /// (x, z) to latitude / longitude [deg].
    pub fn local_to_latlon(&self, x: f64, z: f64) -> [f64; 2] {
        crate::s2cell::latlon_of_xyz(self.local_to_xyz(x, z))
    }
}

/// Where a scene's metres lie on the earth, as the scene records it
/// (`m7_scene::world::georef`): what turns a place of the scene into latitude and longitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Georef {
    /// UTM grid metres about the scene's origin (a scene without a world frame): x = E - E0,
    /// z = N0 - N, in the scene's zone.
    Utm(LocalFrame),
    /// A world frame's true metres (every baked scene, a world area, its tiles, scene bricks): the frame's
    /// numbers as the scene stores them (`FRAM`).
    World(crate::s2frame::S2Frame),
}

impl Georef {
    /// (x, z) to latitude / longitude [deg].
    pub fn latlon(&self, p: [f64; 2]) -> [f64; 2] {
        match self {
            Georef::Utm(f) => f.local_to_latlon(p),
            Georef::World(f) => crate::s2cell::latlon_of_xyz(f.xyz(p[0], p[1])),
        }
    }

    /// Latitude / longitude [deg] to (x, z).
    pub fn latlon_to_local(&self, lat: f64, lon: f64) -> [f64; 2] {
        match self {
            Georef::Utm(f) => f.latlon_to_local(lat, lon),
            Georef::World(f) => {
                // (`xyz(x, z) = p0 + x ex + z ez`: solved for the direction's plane point)
                let q = crate::s2cell::xyz_of_latlon(lat, lon);
                let d = dot(q, f.p0) / dot(f.p0, f.p0);
                [dot(q, f.ex) / (dot(f.ex, f.ex) * d), dot(q, f.ez) / (dot(f.ez, f.ez) * d)]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vincenty's inverse on GRS80: the geodesic's length [m] and its azimuth at the first
    /// point [rad, clockwise from north].
    fn vincenty(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> (f64, f64) {
        let b = A * (1.0 - F);
        let l = (lon2 - lon1).to_radians();
        let u1 = ((1.0 - F) * lat1.to_radians().tan()).atan();
        let u2 = ((1.0 - F) * lat2.to_radians().tan()).atan();
        let (su1, cu1) = u1.sin_cos();
        let (su2, cu2) = u2.sin_cos();
        let mut lam = l;
        let (mut ss, mut cs, mut sig, mut c2a, mut c2m) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for _ in 0..200 {
            let (sl, cl) = lam.sin_cos();
            ss = ((cu2 * sl).powi(2) + (cu1 * su2 - su1 * cu2 * cl).powi(2)).sqrt();
            cs = su1 * su2 + cu1 * cu2 * cl;
            sig = ss.atan2(cs);
            let sa = cu1 * cu2 * sl / ss;
            c2a = 1.0 - sa * sa;
            c2m = if c2a != 0.0 { cs - 2.0 * su1 * su2 / c2a } else { 0.0 };
            let c = F / 16.0 * c2a * (4.0 + F * (4.0 - 3.0 * c2a));
            let next = l + (1.0 - c) * F * sa * (sig + c * ss * (c2m + c * cs * (-1.0 + 2.0 * c2m * c2m)));
            let done = (next - lam).abs() < 1e-14;
            lam = next;
            if done {
                break;
            }
        }
        let u2s = c2a * (A * A - b * b) / (b * b);
        let ca = 1.0 + u2s / 16384.0 * (4096.0 + u2s * (-768.0 + u2s * (320.0 - 175.0 * u2s)));
        let cb = u2s / 1024.0 * (256.0 + u2s * (-128.0 + u2s * (74.0 - 47.0 * u2s)));
        let ds = cb * ss * (c2m + cb / 4.0 * (cs * (-1.0 + 2.0 * c2m * c2m) - cb / 6.0 * c2m * (-3.0 + 4.0 * ss * ss) * (-3.0 + 4.0 * c2m * c2m)));
        let (sl, cl) = lam.sin_cos();
        (b * ca * (sig - ds), (cu2 * sl).atan2(cu1 * su2 - su1 * cu2 * cl))
    }

    #[test]
    fn tangent_frame_is_true_metres() {
        // At the Busa's point, out to 10 km in 16 directions: lengths and directions in the
        // frame against the geodesic on GRS80. The design's band: 20 parts per million.
        let t = Tangent::new(45.885, 10.842);
        let o = t.latlon_to_local(45.885, 10.842);
        assert!(o[0].abs() < 1e-9 && o[1].abs() < 1e-9, "{o:?}");
        let mut worst: (f64, f64) = (0.0, 0.0);
        for r in [100.0, 1000.0, 5000.0, 10000.0] {
            for k in 0..16 {
                let az = k as f64 * std::f64::consts::TAU / 16.0;
                // (a point about r away in that direction, then measured exactly)
                let [lat, lon] = t.local_to_latlon(r * az.sin(), -r * az.cos());
                let (s, a) = vincenty(45.885, 10.842, lat, lon);
                let [x, z] = t.latlon_to_local(lat, lon);
                let d = x.hypot(z);
                let da = (x.atan2(-z) - a + 3.0 * std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
                worst.0 = worst.0.max(((d - s) / s).abs());
                worst.1 = worst.1.max(da.abs());
            }
        }
        eprintln!("tangent frame to 10 km: length {:.2} ppm, direction {:.2} microradians", worst.0 * 1e6, worst.1 * 1e6);
        assert!(worst.0 < 20e-6 && worst.1 < 20e-6, "{worst:?}");
        // Round trip.
        let [lat, lon] = t.local_to_latlon(3210.5, -4321.25);
        let p = t.latlon_to_local(lat, lon);
        assert!((p[0] - 3210.5).abs() < 1e-6 && (p[1] + 4321.25).abs() < 1e-6, "{p:?}");
    }

    #[test]
    fn manifest_origin_round_trip() {
        // The data manifest gives this lat/lon and its UTM 33N coordinates (from PROJ).
        let u = latlon_to_utm(38.01140267284455, 14.21732850623671, 33);
        assert!((u[0] - 431293.6538457444).abs() < 1e-3, "{}", u[0]);
        assert!((u[1] - 4207369.167255735).abs() < 1e-3, "{}", u[1]);
        let ll = utm_to_latlon(u[0], u[1], 33);
        assert!((ll[0] - 38.01140267284455).abs() < 1e-9 && (ll[1] - 14.21732850623671).abs() < 1e-9, "{ll:?}");
    }

    #[test]
    fn known_points_and_local_axes() {
        // On the central meridian at the equator: easting 500 km, northing 0.
        let u = latlon_to_utm(0.0, 15.0, 33);
        assert!((u[0] - 500_000.0).abs() < 1e-6 && u[1].abs() < 1e-6);
        // 1 degree of latitude on the central meridian near 38 N is about 111.0 km * k0.
        let a = latlon_to_utm(37.5, 15.0, 33);
        let b = latlon_to_utm(38.5, 15.0, 33);
        let d = b[1] - a[1];
        assert!((d - 111_025.0 * 0.9996).abs() < 50.0, "{d}");
        // Round trips across the window.
        for (lat, lon) in [(38.0, 14.18), (38.02, 14.26), (37.99, 14.2)] {
            let u = latlon_to_utm(lat, lon, 33);
            let r = utm_to_latlon(u[0], u[1], 33);
            assert!((r[0] - lat).abs() < 1e-10 && (r[1] - lon).abs() < 1e-10);
        }
        // Local frame: north is -Z, east is +X.
        let f = LocalFrame::utm([431293.6538457444, 4207369.167255735], 33);
        let o = f.latlon_to_local(38.01140267284455, 14.21732850623671);
        assert!(o[0].abs() < 1e-3 && o[1].abs() < 1e-3);
        let north = f.latlon_to_local(38.0124, 14.21732850623671);
        assert!(north[1] < -100.0 && north[0].abs() < 2.0, "{north:?}");
        let east = f.latlon_to_local(38.01140267284455, 14.2185);
        assert!(east[0] > 100.0 && east[1].abs() < 2.0, "{east:?}");
        assert_eq!(f.to_utm(f.to_local([431000.0, 4207000.0])), [431000.0, 4207000.0]);
    }

    #[test]
    fn a_cell_s_frame_is_the_frame_at_its_centre() {
        use crate::s2cell::{latlon_of_xyz, Cell};
        // the level-5 cell of the coast road and Etna, and the Busa's
        for c in [Cell::of_latlon(37.98, 14.23, FRAME_LEVEL), Cell::of_latlon(45.885, 10.842, FRAME_LEVEL)] {
            let t = Tangent::of_cell(c);
            let ll = latlon_of_xyz(t.p0);
            let u = Tangent::new(ll[0], ll[1]);
            for (a, b) in [(t.ne, u.ne), (t.nn, u.nn)] {
                assert!((a - b).abs() < 1e-6, "{c}: radius {a} against {b}");
            }
            for k in 0..3 {
                for (a, b) in [(t.p0[k], u.p0[k]), (t.e[k], u.e[k]), (t.n[k], u.n[k])] {
                    assert!((a - b).abs() < 1e-14, "{c}: {a} against {b}");
                }
            }
        }
    }

    #[test]
    fn places_under_one_level_5_cell_share_its_frame() {
        // the coast road, Etna and a point at the other side of the coast road's cell
        let c = crate::s2cell::Cell::of_latlon(37.98, 14.23, FRAME_LEVEL);
        let t = Tangent::cells(37.98, 14.23);
        for (lat, lon) in [(37.75, 15.0), (38.1, 13.4)] {
            if crate::s2cell::Cell::of_latlon(lat, lon, FRAME_LEVEL) == c {
                assert_eq!(Tangent::cells(lat, lon), t, "({lat}, {lon})");
            }
        }
        assert_eq!(t, Tangent::of_cell(c));
        // (x, z) round trip, and the cells' frame gives the same (x, z)
        let f = crate::s2frame::S2Frame::of(&t);
        for (lat, lon) in [(37.98, 14.23), (38.04, 14.02), (37.9, 14.4)] {
            let a = t.latlon_to_local(lat, lon);
            let back = t.local_to_latlon(a[0], a[1]);
            assert!((back[0] - lat).abs() < 1e-11 && (back[1] - lon).abs() < 1e-11, "{back:?}");
            let q = f.local_of(crate::s2cell::xyz_of_latlon(lat, lon));
            assert!((q[0] - a[0]).abs() < 1e-6 && (q[1] - a[1]).abs() < 1e-6, "{q:?} against {a:?}");
        }
        let at = t.latlon_to_local(37.98, 14.23);
        eprintln!("the coast road at ({:.0}, {:.0}) m from its level-5 cell's centre", at[0], at[1]);
    }
}

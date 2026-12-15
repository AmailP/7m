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

/// The scene's local frame: X = east, Z = south, origin at `origin` (UTM, metres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalFrame {
    pub origin: [f64; 2],
    pub zone: u32,
}

impl LocalFrame {
    /// UTM easting / northing to local (x, z).
    pub fn to_local(&self, utm: [f64; 2]) -> [f64; 2] {
        [utm[0] - self.origin[0], -(utm[1] - self.origin[1])]
    }
    /// Local (x, z) to UTM easting / northing.
    pub fn to_utm(&self, p: [f64; 2]) -> [f64; 2] {
        [p[0] + self.origin[0], self.origin[1] - p[1]]
    }
    pub fn latlon_to_local(&self, lat: f64, lon: f64) -> [f64; 2] {
        self.to_local(latlon_to_utm(lat, lon, self.zone))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let f = LocalFrame { origin: [431293.6538457444, 4207369.167255735], zone: 33 };
        let o = f.latlon_to_local(38.01140267284455, 14.21732850623671);
        assert!(o[0].abs() < 1e-3 && o[1].abs() < 1e-3);
        let north = f.latlon_to_local(38.0124, 14.21732850623671);
        assert!(north[1] < -100.0 && north[0].abs() < 2.0, "{north:?}");
        let east = f.latlon_to_local(38.01140267284455, 14.2185);
        assert!(east[0] > 100.0 && east[1].abs() < 2.0, "{east:?}");
        assert_eq!(f.to_utm(f.to_local([431000.0, 4207000.0])), [431000.0, 4207000.0]);
    }
}

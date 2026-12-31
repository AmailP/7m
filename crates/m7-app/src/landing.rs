//! Where a car is put down in the world: which area holds a place, the road and the lane it lands on
//! there, which way it faces, and the ground that must be in memory first. One set of rules for
//! a start of the run, G's places and the globe's jump (`sim`, `world_store`, `globe_jump`).

use m7_scene::places::Place;
use m7_scene::roads::{Roads, Which};
use m7_scene::s2cell;

/// The car goes onto the nearest road no farther than this from the place [m]: the tiles
/// within it are read before the road is chosen. Inside the store's own reach round the
/// car (`world_store::TILE_WANT`, 2 km), so it reads them all.
pub const ROAD_REACH: f64 = 1500.0;
/// A jump whose ground is not there after this long is given up [s] (of a download the
/// tiles round the place are some megabytes to fetch).
pub const GIVE_UP: f64 = 90.0;

/// A place for the car, and how far it is from the place asked for.
pub type Landing = ([f64; 2], f64, f64, f64);

/// Where a car is put for a point of `--at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// In the lane of the nearest road.
    Lane,
    /// Of the nearest road that leads through (`Which::Through`), as for a place on the map.
    Through,
    /// At the point itself.
    Free,
}

/// `--at`'s value as coordinates: `X,Z[,YAW_DEG][,free|,through]` -> (x, z, yaw in degrees if
/// given, where).
/// `None`: not coordinates (a name or a station).
pub fn at_coords(v: &str) -> Option<Result<(f64, f64, Option<f64>, Where), String>> {
    if !v.contains(',') {
        return None;
    }
    let words = [(",free", Where::Free), (",through", Where::Through)];
    let (body, put) = words.into_iter().find_map(|(w, p)| Some((v.strip_suffix(w)?, p))).unwrap_or((v, Where::Lane));
    Some(crate::numbers::several(body, &[2, 3]).map(|n| (n[0], n[1], n.get(2).copied(), put)))
}

/// `--at`'s words for a position and heading, exactly there.
pub fn at_words(p: [f64; 2], yaw: f64) -> String {
    format!("{:.3},{:.3},{:.3},free", p[0], p[1], yaw.to_degrees())
}

/// Where a listed place is (x, z), in the metres of the area that holds it.
pub fn place_at(w: &crate::world_store::World, p: &Place) -> [f64; 2] {
    let frame = w.area_of(p.brick).map_or(w.frame, |a| a.frame);
    frame.local_of(s2cell::xyz_of_latlon(p.at[0], p.at[1]))
}

/// `--at`'s words for a listed place, in the metres of the area that holds it: exactly there
/// with its heading, else on the nearest road that leads through (`start_road`).
pub fn place_words(w: &crate::world_store::World, p: &Place) -> String {
    let frame = w.area_of(p.brick).map_or(w.frame, |a| a.frame);
    let to_local = |la: f64, lo: f64| frame.local_of(s2cell::xyz_of_latlon(la, lo));
    let q = place_at(w, p);
    match p.heading_deg {
        Some(deg) => at_words(q, crate::challenge_file::bearing_yaw(&to_local, p.at[0], p.at[1], deg)),
        None => format!("{:.3},{:.3},through", q[0], q[1]),
    }
}

/// Where G went last (`Sim::went`): the words of the place and those of the car's start
/// before it.
pub type Went = (String, Option<String>);

/// The area a place is in: of the world's areas with a brick there
/// (`world_store::AreaFrame::holds`) the one whose frame's point is nearest, with the place
/// in that frame's metres.
pub fn area_for(
    areas: &[crate::world_store::AreaFrame],
    latlon: [f64; 2],
) -> Option<(String, [f64; 2])> {
    let xyz = s2cell::xyz_of_latlon(latlon[0], latlon[1]);
    areas
        .iter()
        .filter_map(|a| a.holds(xyz).map(|p| (a.name.clone(), p)))
        .min_by(|a, b| a.1[0].hypot(a.1[1]).total_cmp(&b.1[0].hypot(b.1[1])))
}

/// `area_for`, or that the place is in none.
pub fn area_of_place(areas: &[crate::world_store::AreaFrame], latlon: [f64; 2]) -> Result<(String, [f64; 2]), String> {
    area_for(areas, latlon).ok_or_else(|| "that place is in no area of the world: no ground of the world there".into())
}

/// The yaw in the world's frame of a car at `p` that faces the compass bearing `deg`.
pub fn box_yaw(w: &crate::world_store::World, p: [f64; 2], deg: f64) -> f64 {
    let [lat, lon] = s2cell::latlon_of_xyz(w.frame.xyz(p[0], p[1]));
    let to_local = |la: f64, lo: f64| w.frame.local_of(s2cell::xyz_of_latlon(la, lo));
    crate::challenge_file::bearing_yaw(&to_local, lat, lon, deg)
}

/// Where the car lands for a place, once the ground round it is in memory: the lane of the
/// nearest road within [`ROAD_REACH`], facing the way nearest to `yaw` or, without one, the longer
/// part of the road; else None (the place itself).
pub fn landing(w: &crate::world_store::World, p: [f64; 2], yaw: Option<f64>) -> Option<Landing> {
    land_on(w, p, Which::Any, yaw)
}

/// Where the car starts for a place of the map: on the nearest road that leads through, where there is
/// room to drive off (a place's own point lies in an old town's lanes, in a courtyard); on the nearest
/// of any kind where none is in reach.
pub fn start_road(w: &crate::world_store::World, p: [f64; 2], yaw: Option<f64>) -> Option<Landing> {
    land_on(w, p, Which::Through, yaw).or_else(|| landing(w, p, yaw))
}

/// Whether a car put on a road faces along it: on a one-way road as its traffic goes, else the way
/// nearest to the one asked for, else where more of the road lies. `lane`: the yaw along the road.
fn faces_along(oneway: bool, longer: bool, lane: f64, asked: Option<f64>) -> bool {
    oneway || asked.map_or(longer, |a| (a - lane).cos() >= 0.0)
}

fn land_on(w: &crate::world_store::World, p: [f64; 2], which: Which, yaw: Option<f64>) -> Option<Landing> {
    let on = w.street_at(p[0], p[1], ROAD_REACH, which)?;
    let along = faces_along(on.road().oneway, on.whole().s1 - on.s >= on.s - on.whole().s0, w.lane(&on, true).1, yaw);
    let (q, yaw, level) = w.lane(&on, along);
    Some((q, yaw, level, (q[0] - p[0]).hypot(q[1] - p[1])))
}

/// Whether every tile round `p` that the road is looked for in is in memory: the tiles
/// within [`ROAD_REACH`] that can be had (`there`: the globe's list of those on this disk,
/// or of all listed when they are fetched; a tile not on it is not waited for), and the
/// ground under the car itself.
pub fn ground_is_there(
    w: &crate::world_store::World,
    there: &std::collections::BTreeSet<s2cell::Cell>,
    p: [f64; 2],
) -> bool {
    w.ready_near(p)
        && w.terrain
            .cells_near(p[0], p[1], ROAD_REACH)
            .into_iter()
            .all(|c| w.terrain.has(c) || !there.contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place goes to the area with bricks there, of two the one whose frame's point is
    /// nearest; a place no area has bricks at to none.
    #[test]
    fn a_place_goes_to_its_own_area() {
        use crate::world_store::tests::area_round;
        let areas = [area_round("coast", [38.02, 14.137]), area_round("hills", [37.95, 14.3]), area_round("etna", [37.7, 15.0]), area_round("busa", [45.885, 10.842])];
        let (a, p) = area_for(&areas, [38.03, 14.2]).unwrap();
        assert_eq!(a, "coast");
        assert!(p[0] > 5000.0 && p[0] < 6000.0 && p[1].abs() < 2000.0, "{p:?}");
        assert_eq!(area_for(&areas, [37.96, 14.29]).unwrap().0, "hills");
        assert_eq!(area_for(&areas, [37.72, 14.98]).unwrap().0, "etna");
        assert_eq!(area_for(&areas, [45.9, 10.85]).unwrap().0, "busa");
        // Rome is no area's; nor is the other side of the earth.
        assert!(area_for(&areas, [41.9, 12.5]).is_none());
        assert!(area_for(&areas, [-38.0, -166.0]).is_none());
    }

    #[test]
    fn at_words_are_read_back() {
        let s = at_words([123.4567, -89.0], 1.5);
        let (x, z, yaw, put) = at_coords(&s).unwrap().unwrap();
        assert_eq!(put, Where::Free);
        assert!((x - 123.457).abs() < 1e-9 && (z + 89.0).abs() < 1e-9);
        assert!((yaw.unwrap().to_radians() - 1.5).abs() < 1e-4);
    }

    #[test]
    fn a_car_put_on_a_road_faces_the_way_asked_for() {
        let west = std::f64::consts::PI;
        // (a road that leads east, the longer part of it ahead)
        assert!(faces_along(false, true, 0.0, None) && !faces_along(false, false, 0.0, None));
        assert!(!faces_along(false, true, 0.0, Some(west - 0.4)));
        assert!(faces_along(false, false, 0.0, Some(0.4 - 2.0 * west)));
        assert!(faces_along(true, false, 0.0, Some(west)), "against the traffic");
    }
}

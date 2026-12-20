//! The globe's jump: the car put at a place of the world scene chosen on the globe
//! (docs/superpowers/specs/2026-12-19-world-globe-design.md, 7).
//!
//! A jump has two halves, because the ground at the place is not in memory when it is
//! asked for:
//!
//! 1. [`start`]: the world scene becomes the scene (if it is not), the place's latitude
//!    and longitude become metres in the world's frame, and the car is put there. The
//!    globe stays open, so the game holds still.
//! 2. [`land`], every frame until it is done: the world's store is asked for the tiles
//!    round the place, and once every tile within [`ROAD_REACH`] is in memory the car goes
//!    onto the nearest road in them, in its right-hand lane, facing the road's own way
//!    ([`lane_point`]); that becomes this run's start in the scene (the restart key comes
//!    back to it). With no road in reach the car stays at the place itself, on the
//!    ground. The globe then comes down to the car in one camera move and closes
//!    (`globe_shot`).
//!
//! The lane is found in the tiles in memory: each tile's surface knows the road pieces in
//! its cell and 128 m round it (`m7_scene::world::MARGIN`).

use crate::scene::SceneId;
use bevy::prelude::*;
use m7_scene::s2cell;
use m7_scene::SceneTerrain;

/// A place farther than this from the world frame's point is not jumped to [m]: the
/// frame's metres and the drawn 32-bit positions are good to about 16 km from it (the
/// world scene's design, 5.2 and 14).
pub const FRAME_REACH: f64 = 16_000.0;
/// The car goes onto the nearest road no farther than this from the place [m]: the tiles
/// within it are read before the road is chosen. Inside the store's own reach round the
/// car (`world_store::TILE_WANT`, 2 km), so it reads them all.
pub const ROAD_REACH: f64 = 1500.0;
/// A jump whose ground is not there after this long is given up [s] (of a download the
/// tiles round the place are some megabytes to fetch).
pub const GIVE_UP: f64 = 90.0;

/// A jump under way: where to (the world frame's metres), and since when [s, real time].
#[derive(Resource, Default)]
pub struct Jump {
    pending: Option<([f64; 2], f64)>,
    /// Where the car of the last jump was put (latitude, longitude [deg]), until the
    /// jump's shot has come down to it (`globe::shot`).
    pub landed: Option<[f64; 2]>,
}

impl Jump {
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
}

/// Distance kept from a road's end when the car is put on it [m]: a barrier closes it
/// there (`Sim::road_reset_point` keeps the same).
pub const END_CLEAR: f64 = 8.0;

/// What a tile says of the whole road one of its roads is a piece of
/// (`m7_scene::format::RoadPiece`).
#[derive(Clone, Copy, Debug)]
pub struct Whole {
    /// The area's route (its road 0).
    pub route: bool,
    /// Which of the piece's ends are cuts, not the road's ends (`format::cut`).
    pub cut: u8,
    /// The whole road's first and last station [m].
    pub s0: f64,
    pub s1: f64,
}

/// A place for the car: the point, the heading, the height of the road's own level, and
/// how far the point is from the place asked for.
pub type Landing = ([f64; 2], f64, f64, f64);

/// The nearest road to `p` on a surface, as a place for the car: the point in the
/// right-hand lane of the way it faces (a narrow street: its middle), 8 m clear of the
/// road's ends, facing the longer part of the road. The lane's rule is
/// `Sim::road_reset_point`'s. A road here may be a piece of one (a tile's): `whole` says
/// what the tile knows of the whole road (None: the road is whole), and its sample is
/// found by its station, not by counting.
pub fn lane_point(
    t: &SceneTerrain,
    whole: impl Fn(usize) -> Option<Whole>,
    p: [f64; 2],
) -> Option<Landing> {
    use m7_scene::format::{cut, flags::CLOSED};
    let (ri, s, _, _) = t.nearest_section(p[0], p[1])?;
    let ss = t.samples(ri);
    let (first, last) = (ss.first()?, ss.last()?);
    let w = whole(ri).unwrap_or(Whole {
        route: ri == 0,
        cut: 0,
        s0: first.s,
        s1: last.s,
    });
    // Clear of the road's own ends (the first and last open samples); a cut is no end.
    let open = |q: &&m7_scene::RoadSample| q.flags & CLOSED == 0;
    let lo = match w.cut & cut::FIRST {
        0 => ss.iter().find(open).map_or(first.s, |q| q.s) + END_CLEAR,
        _ => f64::NEG_INFINITY,
    };
    let hi = match w.cut & cut::LAST {
        0 => ss.iter().rev().find(open).map_or(last.s, |q| q.s) - END_CLEAR,
        _ => f64::INFINITY,
    };
    let s = if lo <= hi { s.clamp(lo, hi) } else { s };
    let i = ss.partition_point(|q| q.s < s);
    let smp = match (i.checked_sub(1).and_then(|k| ss.get(k)), ss.get(i)) {
        (Some(a), Some(b)) => {
            if s - a.s <= b.s - s {
                a
            } else {
                b
            }
        }
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    // Facing the longer part of the whole road.
    let along = w.s1 - s >= s - w.s0;
    // (offset to the right of the road's direction)
    let total = smp.hw[0] + smp.hw[1];
    let d = if w.route || smp.kerb == [0.0; 2] && smp.hw[0] == smp.hw[1] {
        if along {
            crate::scene::lane_offset(smp)
        } else {
            -m7_scene::bake::lane_offset_left(smp)
        }
    } else {
        // A street: the middle of its asphalt if it has room for one car only, else to
        // the right of the middle for the way the car faces.
        let side = if total < 5.2 {
            0.0
        } else {
            (0.25 * total).min(1.3)
        };
        0.5 * (smp.hw[1] - smp.hw[0]) + if along { side } else { -side }
    };
    let (q, ry, level) = t.road_point(ri, s, d);
    let yaw = if along { ry } else { ry + std::f64::consts::PI };
    Some((q, yaw, level, (q[0] - p[0]).hypot(q[1] - p[1])))
}

/// `--at`'s words for a position and heading, exactly there.
fn at_words(p: [f64; 2], yaw: f64) -> String {
    format!("{:.3},{:.3},{:.3},free", p[0], p[1], yaw.to_degrees())
}

/// The first half: the world scene, the car at the place (latitude, longitude [deg]).
/// Returns the place in the world frame's metres, or why not (nothing has changed then,
/// except that the world scene may have become the scene).
pub fn start(sim: &mut crate::sim::Sim, latlon: [f64; 2]) -> Result<[f64; 2], String> {
    if sim.scene != SceneId::World {
        crate::input::choose_scene(sim, SceneId::World)?;
    }
    let w = sim.world.clone().ok_or("the world scene is not open")?;
    let p = w
        .frame
        .local_of(s2cell::xyz_of_latlon(latlon[0], latlon[1]));
    let far = p[0].hypot(p[1]);
    if !far.is_finite() || far > FRAME_REACH {
        return Err(format!(
            "that place is {:.0} km from this area's middle: beyond what one area reaches ({:.0} km)",
            far / 1000.0,
            FRAME_REACH / 1000.0
        ));
    }
    sim.set_start(&at_words(p, 0.0))?;
    Ok(p)
}

/// Ask for a jump: [`start`], and the second half left for [`land`].
pub fn ask(
    sim: &mut crate::sim::Sim,
    jump: &mut Jump,
    latlon: [f64; 2],
    now: f64,
) -> Result<(), String> {
    let p = start(sim, latlon)?;
    jump.pending = Some((p, now));
    jump.landed = None;
    info!(
        "globe: jump to N {:.5} E {:.5}, the world frame's ({:.0}, {:.0})",
        latlon[0], latlon[1], p[0], p[1]
    );
    Ok(())
}

/// Where the car lands for a place, once the ground round it is in memory: the nearest
/// lane point of the tiles in memory within [`ROAD_REACH`], else None (the place itself).
pub fn landing(w: &crate::world_store::World, p: [f64; 2]) -> Option<Landing> {
    let mut best: Option<Landing> = None;
    for c in w.terrain.loaded() {
        let Some(t) = w.tile(c) else { continue };
        let whole = |ri: usize| {
            t.scene.world.roads.get(ri).map(|r| Whole {
                route: r.id == 0,
                cut: r.cut,
                s0: r.s0,
                s1: r.s1,
            })
        };
        if let Some(l) = lane_point(&t.terrain, whole, p) {
            if l.3 <= ROAD_REACH && best.is_none_or(|b| l.3 < b.3) {
                best = Some(l);
            }
        }
    }
    best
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

/// The second half (see the module's words).
pub fn land(
    mut jump: ResMut<Jump>,
    mut globe: ResMut<crate::globe::Globe>,
    tiles: Res<crate::globe::GlobeTiles>,
    mut sim: ResMut<crate::SimRes>,
    time: Res<Time<Real>>,
) {
    let Some((p, since)) = jump.pending else {
        return;
    };
    let sim = &mut sim.0;
    let Some(w) = sim.world.clone() else {
        // (the scene was changed meanwhile)
        jump.pending = None;
        return;
    };
    let now = time.elapsed_secs_f64();
    // The store reads round the car as the simulation asks; the game holds still under
    // the globe and nobody asks, so ask here.
    w.pump(p, &mut sim.layout);
    // (of a download every tile listed is to be had, fetched as the store asks for it)
    let there = if tiles.fetches {
        &tiles.cloud
    } else {
        &tiles.disk
    };
    if !ground_is_there(&w, there, p) {
        if now - since > GIVE_UP {
            jump.pending = None;
            let m =
                "the ground at that place could not be read: the car is back at the area's start";
            warn!("globe: {m}");
            globe.said = Some(m.into());
            globe.shot = None;
            sim.start_at = None;
            sim.reset_to_start();
        }
        return;
    }
    jump.pending = None;
    let at = match landing(&w, p) {
        Some((q, yaw, level, far)) => {
            // The start for this run (the restart key), then the car on the road's own
            // level (a deck, a tunnel's floor).
            let _ = sim.set_start(&at_words(q, yaw));
            sim.teleport_level(q, yaw, level);
            info!(
                "globe: landed on the road {far:.0} m from the place, at ({:.1}, {:.1}), {:.1} s after the jump ({} tiles in memory)",
                q[0],
                q[1],
                now - since,
                w.terrain.loaded().len()
            );
            q
        }
        None => {
            let _ = sim.set_start(&at_words(p, 0.0));
            info!(
                "globe: no road within {ROAD_REACH:.0} m of the place: the car is on the ground there, {:.1} s after the jump",
                now - since
            );
            p
        }
    };
    // The globe stays open: its shot comes down to the car (`globe::shot`), then closes
    // it. Closed meanwhile (Esc), there is no shot and nothing more to do.
    jump.landed = Some(s2cell::latlon_of_xyz(w.frame.xyz(at[0], at[1])));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The baked world of the tests (`M7_WORLD`), if there.
    fn world() -> Option<std::sync::Arc<crate::world_store::World>> {
        crate::world_store::world().ok()
    }

    #[test]
    fn at_words_are_read_back() {
        let s = at_words([123.4567, -89.0], 1.5);
        let (x, z, yaw, free) = crate::cli::at_coords(&s).unwrap().unwrap();
        assert!(free);
        assert!((x - 123.457).abs() < 1e-9 && (z + 89.0).abs() < 1e-9);
        assert!((yaw.to_radians() - 1.5).abs() < 1e-4);
    }

    /// With a baked world (`M7_WORLD`): a jump to a place near the Busa's start puts the
    /// car on a road, in a lane, on the road's level, and that is the run's start.
    #[test]
    fn a_jump_lands_on_the_nearest_road() {
        let Some(w) = world() else {
            eprintln!("no baked world (M7_WORLD): the jump's test is skipped");
            return;
        };
        let mut sim = crate::sim::Sim::new();
        // A place 300 m north-east of the area's start, as latitude and longitude.
        let s = w.directory.start;
        let want = [s[0] + 200.0, s[1] - 220.0];
        let latlon = s2cell::latlon_of_xyz(w.frame.xyz(want[0], want[1]));
        let p = start(&mut sim, latlon).unwrap();
        assert!(
            (p[0] - want[0]).hypot(p[1] - want[1]) < 0.01,
            "{p:?} for {want:?}"
        );
        assert_eq!(sim.scene, SceneId::World);
        // The store reads the ground round the place (every tile in the road's reach:
        // the globe's list of what is on disk is the folder's own).
        let disk = crate::globe_world::list(&crate::globe_world::Run).on_disk;
        assert!(!ground_is_there(&w, &disk, p) || w.terrain.loaded().len() > 4);
        let t0 = std::time::Instant::now();
        while !ground_is_there(&w, &disk, p) {
            w.pump(p, &mut sim.layout);
            assert!(
                t0.elapsed().as_secs_f64() < GIVE_UP,
                "the ground was not read"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let near: Vec<_> = w.terrain.cells_near(p[0], p[1], ROAD_REACH);
        assert!(near.len() >= 9 && near.iter().all(|c| w.terrain.has(*c) || !disk.contains(c)));
        let (q, yaw, level, far) = landing(&w, p).expect("a road within reach of Riva's streets");
        assert!(far <= ROAD_REACH);
        // The point is on asphalt, at the road's height, and the lane is to the right of
        // the road's middle for the way the car faces.
        let tile = w.terrain.tile_at(q[0], q[1]).unwrap();
        let (srf, _) = tile.terrain.surface_near(q[0], q[1], level + 0.3);
        assert!(
            matches!(srf, m7_scene::Surface::Asphalt | m7_scene::Surface::Paint),
            "{srf:?}"
        );
        let (ri, st, d, ryaw) = tile.terrain.nearest_section(q[0], q[1]).unwrap();
        let along = (yaw - ryaw).cos();
        assert!(along.abs() > 0.99, "{yaw} against the road's {ryaw}");
        let ss = tile.terrain.samples(ri);
        let smp = ss
            .iter()
            .min_by(|a, b| (a.s - st).abs().total_cmp(&(b.s - st).abs()))
            .unwrap();
        // (to the right of the asphalt's middle, for the way the car faces)
        let right = (d - 0.5 * (smp.hw[1] - smp.hw[0])) * along.signum();
        assert!(right >= -0.05, "the car is {right} m right of the middle");
        // No landing sits within 8 m of a road's own end: places every 700 m over the
        // tiles in memory.
        let closed = m7_scene::format::flags::CLOSED;
        let mut tried = 0;
        for a in -3..=3 {
            for b in -3..=3 {
                let at = [p[0] + 700.0 * a as f64, p[1] + 700.0 * b as f64];
                let Some((q, _, _, _)) = landing(&w, at) else {
                    continue;
                };
                let Some(t) = w.terrain.tile_at(q[0], q[1]) else {
                    continue;
                };
                let (ri, s, _, _) = t.terrain.nearest_section(q[0], q[1]).unwrap();
                let (ss, piece) = (t.terrain.samples(ri), t.scene.world.roads[ri]);
                let open: Vec<f64> = ss
                    .iter()
                    .filter(|x| x.flags & closed == 0)
                    .map(|x| x.s)
                    .collect();
                if open.len() < 2 * END_CLEAR as usize + 4 {
                    continue;
                }
                if piece.cut & m7_scene::format::cut::FIRST == 0 {
                    assert!(
                        s >= open[0] + END_CLEAR - 1.0,
                        "{at:?}: station {s}, the road starts at {}",
                        open[0]
                    );
                }
                if piece.cut & m7_scene::format::cut::LAST == 0 {
                    assert!(
                        s <= open[open.len() - 1] - END_CLEAR + 1.0,
                        "{at:?}: station {s}, the road ends at {}",
                        open[open.len() - 1]
                    );
                }
                tried += 1;
            }
        }
        assert!(tried >= 10, "{tried} landings tried");
        // Any place of the frame beyond its reach is refused.
        let far_away = s2cell::latlon_of_xyz(w.frame.xyz(40_000.0, 0.0));
        assert!(start(&mut sim, far_away).is_err());
    }
}

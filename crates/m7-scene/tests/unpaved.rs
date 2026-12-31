//! Which ground a tyre meets on each unpaved surface, and on a gravel road of the made-up town.

mod made;

use m7_physics::{Ground, Moisture};
use m7_scene::format::{surf, Cover};
use m7_scene::terrain::{PACKED_GRAVEL_MU, VERGE_MU};
use m7_scene::{SceneTerrain, Surface};

#[test]
fn each_unpaved_surface_has_its_ground() {
    let dry = |s: Surface| s.ground(Moisture::Dry);
    assert_eq!(dry(Surface::Packed), Ground::unpaved(PACKED_GRAVEL_MU));
    assert_eq!(dry(Surface::Verge), Ground::unpaved(VERGE_MU));
    assert_eq!(dry(Surface::Ground(Cover::Grass)), Ground::unpaved(Cover::Grass.mu()));
    assert_eq!(dry(Surface::Ground(Cover::Gravel)), Ground::stones(Cover::Gravel.mu()));
    // The others only scale the tyre.
    for s in [Surface::Asphalt, Surface::Paint, Surface::Stone, Surface::Pavement, Surface::Island, Surface::Ground(Cover::Rock), Surface::Ground(Cover::Ballast)] {
        assert_eq!(dry(s), Ground::rigid(s.mu()), "{s:?}");
    }
    // From the best to the worst: packed gravel, a verge, loose gravel, dry grass.
    let mu = [Surface::Packed, Surface::Verge, Surface::Ground(Cover::Gravel), Surface::Ground(Cover::Grass)].map(Surface::mu);
    assert!(mu.windows(2).all(|w| w[0] > w[1]), "{mu:?}");
}

#[test]
fn a_gravel_road_is_packed_gravel() {
    let mut s = made::town().0.clone();
    s.roads.iter_mut().flat_map(|r| &mut r.samples).for_each(|q| q.surf = surf::GRAVEL);
    let t = SceneTerrain::new(&s);
    let on: Vec<Surface> = s.roads.iter().flat_map(|r| &r.samples).map(|q| t.surface(q.p[0], q.p[1]).0).collect();
    let packed = on.iter().filter(|&&s| s == Surface::Packed).count();
    println!("{packed} of {} points of the roads are packed gravel", on.len());
    assert!(packed * 2 > on.len());
    // (The rest is paint, islands and squares.)
    assert!(!on.contains(&Surface::Asphalt) && !on.contains(&Surface::Ground(Cover::Gravel)));
}

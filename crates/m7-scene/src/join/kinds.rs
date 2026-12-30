//! Areas of ours that say what kind of ground lies there: each is laid over the map's land as one more piece of it.

use super::plan::P2;
use m7_osm_format::{key, Brick, Land, Tags};

/// What of ours lies on the ground in an outline (`crate::placed::Look::ground`).
#[derive(Clone, Debug, PartialEq)]
pub struct KindArea {
    /// `land::*`.
    pub kind: u8,
    /// `surface::*`, of a paved one.
    pub surface: Option<i32>,
    /// Corners in turn, in the brick's frame [m].
    pub outline: Vec<P2>,
}

/// Lays the areas over a map's land, in their order, after all the map has there. The map is one put together already: in
/// several bricks' maps an area would be there several times.
pub fn lay(map: &mut Brick, kinds: &[KindArea]) {
    let piece = |a: &KindArea| {
        let mut tags = Tags::default();
        tags.say(key::SURFACE, a.surface);
        Land { kind: a.kind, tags, rings: vec![a.outline.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect()] }
    };
    map.land.extend(kinds.iter().map(piece));
}

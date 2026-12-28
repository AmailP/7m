//! Real-road scenes for 7m.
//!
//! - [`format`]: the baked scene and its binary file format.
//! - [`terrain`]: the physics height field over a baked scene (`m7_physics::Terrain`).
//! - [`backfill`]: the earth behind walls that hold ground, drawn and felt alike.
//! - [`ground`]: ground surfaces made once as triangles, drawn and felt alike (the
//!   railway's bed).
//! - [`geo`]: UTM projection and the local frame (X east, Y up, Z south).
//! - [`s2cell`], [`s2frame`]: S2 cells, the world scene's tiling, and a world frame's metres
//!   to cells with plain arithmetic.
//! - [`setts`]: stone setts laid in fans: which stone lies at a place and how high its top
//!   is, read by the terrain, the picture and the sound.
//! - [`shapes`]: shapes the picture, the collisions and the terrain work out alike from a
//!   scene's records (a bridge's deck, a roof's planes, a shelter's posts).
//! - [`world`]: a world area cut into S2 tiles, and the objects they are stored in.
//! - [`bricks`]: the world scene's bricks of format v11: their objects in two sets of files
//!   (the map's and the measured heights'), the ground as heights plus carving.
//! - [`brick_zip`]: a scene pack as one file, a zip of its bricks.
//! - [`places`]: the world scene's places by level-5 cell (G, `--at NAME`): the lists'
//!   format, and the merge with the hand-edited file.
//! - [`meshfile`]: the world scene's picture objects (finished triangles of an S2 cell).
//! - [`topview`]: pictures of the world's cells from straight above, the globe's map.
//! - [`globe`]: the world scene's globe: the earth's land and water as triangles, the S2
//!   grid over a view of it.

// (the made-up town of the tests in `tests/`, for the terrain's own)
#[cfg(test)]
extern crate self as m7_scene;
#[cfg(test)]
#[path = "../tests/made/mod.rs"]
mod made;

pub mod backfill;
pub mod brick_zip;
pub mod bricks;
pub mod decks;
pub mod format;
pub mod globe;
pub mod ground;
pub mod join;
pub mod lattice;
pub mod meshfile;
pub mod metadata;
pub mod places;
pub mod roads;
pub mod rough;
pub mod setts;
pub mod shapes;
pub mod terrain;
pub mod topview;
pub mod world;

pub use m7_cells::{geo, object, s2cell, s2frame};
pub use format::{Cover, Road, RoadKind, RoadSample, Scene};
pub use terrain::{SceneTerrain, Surface};

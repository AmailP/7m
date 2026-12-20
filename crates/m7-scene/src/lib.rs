//! Real-road scenes for 7m.
//!
//! - [`bake`]: reads raw map data (OpenStreetMap, a lidar terrain model, reference
//!   orthophotos) and writes one compact `.m7scene` file (`m7-bake` binary).
//! - [`format`]: the baked scene and its binary file format.
//! - [`terrain`]: the physics height field over a baked scene (`m7_physics::Terrain`).
//! - [`backfill`]: the earth behind walls that hold ground, drawn and felt alike.
//! - [`ground`]: ground surfaces made once as triangles, drawn and felt alike (the
//!   railway's bed).
//! - [`geo`]: UTM projection and the local frame (X east, Y up, Z south).
//! - [`mosaic`]: geographic raster tiles (the lidar terrain / surface models) as one sampler.
//! - [`ascgrid`]: projected ASCII grid tiles (a provincial lidar) block-averaged onto a grid.
//! - [`s2cell`], [`s2frame`]: S2 cells, the world scene's tiling, and a world frame's metres
//!   to cells with plain arithmetic.
//! - [`world`]: a world area cut into S2 tiles, and the objects they are stored in.
//! - [`meshfile`]: the world scene's picture objects (finished triangles of an S2 cell).
//! - [`topview`]: pictures of the world's cells from straight above, the globe's map.
//! - [`globe`]: the world scene's globe: the earth's land and water as triangles, the S2
//!   grid over a view of it.

pub mod backfill;
pub mod ascgrid;
pub mod bake;
pub mod format;
pub mod geo;
pub mod globe;
pub mod ground;
pub mod lattice;
pub mod meshfile;
pub mod mosaic;
pub mod rough;
pub mod s2cell;
pub mod s2frame;
pub mod terrain;
pub mod tiff;
pub mod topview;
pub mod world;

pub use format::{Cover, Road, RoadKind, RoadSample, Scene};
pub use terrain::{SceneTerrain, Surface};

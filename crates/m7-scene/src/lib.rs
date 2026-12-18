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

pub mod backfill;
pub mod ascgrid;
pub mod bake;
pub mod format;
pub mod geo;
pub mod ground;
pub mod lattice;
pub mod mosaic;
pub mod rough;
pub mod terrain;
pub mod tiff;

pub use format::{Cover, Road, RoadKind, RoadSample, Scene};
pub use terrain::{SceneTerrain, Surface};

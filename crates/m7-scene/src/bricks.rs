//! The folder of a set of scene bricks: the format's version, and the levels its cells are of. What
//! is in it is written by the two bakers, each in a folder of its own (`m7_osm_format`,
//! `m7_open_format`), and read through [`crate::join`].

pub use m7_cells::object::{LEVEL, LIST_LEVEL};

/// The folder of this version of the format, holding `osm/`, `open/` and `metadata/`.
pub const FOLDER: &str = "v12";

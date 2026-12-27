//! What every folder of scene bricks shares, whoever writes it: S2 cells ([`s2cell`]), the
//! regional frames ([`geo`], [`s2frame`]), and the packing: the object files and their lists
//! ([`object`]), what is cut at a cell's edge ([`cut`]), and outlines on the earth
//! ([`outline`]). Nothing here knows a source:
//! what a folder's objects hold is that folder's format (`m7_osm_format`, `m7_open_format`).

pub mod cut;
pub mod geo;
pub mod object;
pub mod outline;
pub mod s2cell;
pub mod s2frame;

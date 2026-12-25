//! What every folder of scene bricks shares, whoever writes it: S2 cells ([`s2cell`]), the
//! regional frames ([`geo`], [`s2frame`]), the object files and their lists ([`object`]), and
//! the forms in which bricks keep roads, water and areas ([`features`]) and the measured
//! ground ([`ground`]).
//! No reader of any source is here, so a folder's writer that depends on this crate gains
//! no way to another source (docs/superpowers/specs/2026-12-25-sources-apart-design.md).

pub mod features;
pub mod geo;
pub mod ground;
pub mod object;
pub mod s2cell;
pub mod s2frame;

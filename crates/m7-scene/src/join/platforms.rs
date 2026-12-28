//! The level platforms the bricks hold, in a brick and beside it.

use super::near::Near;
use crate::decks::Deck;
use m7_cells::s2cell::Cell;
use m7_open_format::platform::{Platform, Surface};

/// Those that come near brick `c`, of its own and of the bricks beside it in its frame, in the cells'
/// order: two bricks that both hold a part of one hold the same.
pub fn decks(c: Cell, all: &[(Cell, Vec<Platform>)]) -> Vec<Deck> {
    let near = Near::of(c);
    let mut all: Vec<_> = all.iter().collect();
    all.sort_by_key(|p| p.0);
    let one = |p: &Platform| Deck {
        outline: super::plan::metres(&p.outline),
        covered: Vec::new(),
        top: p.top as f64 * 0.01,
        thick: p.thick as f64 * 0.01,
        asphalt: p.surface == Surface::Asphalt,
    };
    all.into_iter().flat_map(|p| p.1.iter().map(one)).filter(|d| near.meets(&[&d.outline[..], &d.outline[..1]].concat())).collect()
}

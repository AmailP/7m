//! Features the map data lacks, digitised by hand for one scene (the data itself is in the
//! scene's feature file, `features/<scene>.ron`, read by `feature_file`). Measuring references:
//! the regional orthophoto (2019, 0.4 m pixels, `data/<scene>/ortho`; never shipped) for
//! outlines, the national lidar ground and surface models (2 m) for levels and to confirm
//! that an outline is flat open ground (surface model minus ground model under 0.5 m
//! where no car stands). Coordinates: ETRS89 / UTM 33N easting, northing [m], 0.1 m.
//! Outlines were read off survey views of the orthophoto at 0.08-0.2 m per pixel with a
//! 10 m tick grid, the baked streets and building footprints drawn over them.

use serde::Deserialize;

/// A paved square or car park: paved at the level of the lidar ground (smoothed), joined
/// without a step to the streets it touches at that level.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Square {
    pub name: String,
    pub utm: Vec<[f64; 2]>,
    /// Outline points (indices, in order) along which a parapet stands: the square's edge
    /// above a beach or the water.
    #[serde(default)]
    pub parapet: Vec<usize>,
    /// Drawn as the streets' asphalt (not the squares' lighter paving).
    #[serde(default)]
    pub asphalt: bool,
    /// Drawn in the village pavements' pale grey (a footway, not a piazza's paving).
    #[serde(default)]
    pub pavement: bool,
    /// Paved in stone setts (`paint::SETTS`): drawn in the setts' grey, and the car's tyres
    /// feel stone on it where no street's asphalt runs.
    #[serde(default)]
    pub setts: bool,
}

/// A jetty or rock breakwater running out from the shore (a solid wall).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Jetty {
    pub name: String,
    pub utm: Vec<[f64; 2]>,
    /// Top level at each point [m] (lidar ground where it reaches above water, else the
    /// last measured level).
    pub top: Vec<f64>,
    /// Width [m] (orthophoto).
    pub width: f64,
}

/// A retaining wall between a square below and higher ground or a road above it, along
/// the lidar's step (its line where the lidar rises fastest): from the square's floor up
/// to the level above and a parapet (`junction::LOT_PARAPET`), `junction::LOT_THICK`
/// thick. Its levels come from the lidar 4 m either side.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LotWall {
    pub name: String,
    pub utm: Vec<[f64; 2]>,
    /// The higher side is a level terrace up to the wall's top (a footway beside the road
    /// above, a railing on the wall): no parapet, the wall's top at the road's edge level
    /// there, and the ground between the wall and the road's formation made level at it.
    #[serde(default)]
    pub terrace: bool,
    /// Thickness [m] (default `junction::LOT_THICK`): thinner where it parts two streets
    /// close beside each other.
    #[serde(default)]
    pub thick: Option<f64>,
    /// Its top over the higher side [m] (default `junction::LOT_PARAPET`).
    #[serde(default)]
    pub parapet: Option<f64>,
    /// Its hold on the paving either side fades in over this distance from its ends [m]
    /// (default `junction::HOLD_END`): shorter for a short wall.
    #[serde(default)]
    pub hold_end: Option<f64>,
}

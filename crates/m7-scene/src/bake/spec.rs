//! Per-scene settings: the only scene-specific input of the baker besides the data folder.
//! Everything else (which ways form the route, the links, junctions, structures, signs)
//! follows from the data by the rules in the other modules.

pub struct Spec {
    pub name: &'static str,
    pub title: &'static str,
    pub attribution: &'static [&'static str],
    /// OSM `ref` of the route's ways.
    pub route_ref: &'static str,
    /// Where the drivable stretch ends (the end barriers).
    pub extent: Extent,
    /// Where the car starts.
    pub start: Start,
    /// Road drawn beyond each barrier [m].
    pub runout: f64,
    /// Links and side roads joining the route are drivable up to this path distance from
    /// it (a barrier there; inside a tunnel moved to 10 m before its far portal) [m].
    pub reach: f64,
    /// Drivable areas: inside each the whole connected street network is built (see
    /// [`Area`]).
    pub areas: &'static [Area],
    /// OSM ways (by id) built as streets though outside every drivable area, up to the
    /// reach: a lane leaving the route to a site (the camping's access road).
    pub streets: &'static [u64],
    /// The scene name a region bake of a box given by its corners is written under
    /// (`m7-bake --region X0,Z0,X1,Z1`, `region::Region`): one the game knows, never the
    /// full scene's; None: no region bakes.
    pub region_scene: Option<&'static str>,
    /// Named regions for `--region NAME`, each written under a scene name of its own.
    pub regions: &'static [RegionPreset],
}

/// A named region of a scene (`m7-bake --region NAME`).
pub struct RegionPreset {
    pub name: &'static str,
    /// The scene name it is written under: one the game knows, never the full scene's.
    pub scene: &'static str,
    /// [x0, z0, x1, z1] in the local frame [m].
    pub bbox: [f64; 4],
}

/// A drivable area: the built-up land (OSM `landuse=residential` polygons) coming within
/// `radius` of the place, grown by `grow`; or, where `outline` is given, that outline grown
/// by `grow` (a town whose built-up polygon is larger than the part to be driven). Every
/// street (residential, living street, unclassified, service except driveways and private
/// ones, pedestrian open to vehicles, and the link classes) inside it that connects to the
/// route is a drivable ribbon, not cut at the reach; a street leaving it ends at its next
/// junction or `reach` past the edge, whichever comes first.
pub struct Area {
    pub name: &'static str,
    pub latlon: [f64; 2],
    pub radius: f64,
    pub grow: f64,
    /// Drawn outline (latitude, longitude) [deg] in place of the residential polygons;
    /// empty: the polygons. `radius` must reach every point of it (the street
    /// underpasses are looked for within `radius + grow` of the place).
    pub outline: &'static [[f64; 2]],
}

/// The drivable stretch of the route.
pub enum Extent {
    /// Between the route points nearest these two places (latitude, longitude) [deg].
    Ends([[f64; 2]; 2]),
}

/// The start position.
pub enum Start {
    /// At the route point nearest this place (latitude, longitude) [deg], right-hand lane,
    /// facing west (decreasing station) if `west`.
    Near { latlon: [f64; 2], west: bool },
}

/// Every scene the baker knows.
pub const ALL: [&Spec; 1] = [&TUSA_CEFALU];

pub fn by_name(name: &str) -> Option<&'static Spec> {
    ALL.iter().copied().find(|s| s.name == name)
}

const ATTRIBUTION: &[&str] = &[
    "Terrain: Ministero dell'Ambiente e della Sicurezza Energetica \u{2014} Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0; resampled, road carved in",
    "\u{a9} OpenStreetMap contributors (ODbL)",
    "Colours checked against Copernicus Sentinel-2 imagery: contains modified Copernicus Sentinel data 2025",
    "This scene file is a database derived from OpenStreetMap, offered under the Open Database License (ODbL) 1.0; see SCENE-LICENCE.md",
];

/// Cefal\u{f9}'s drivable streets: its historic centre on the headland, the seafront along
/// the Lungomare and the modern centre down to Via Roma, the coast road round the Rocca to
/// the Presidiana harbour, and the streets joining them to the SS113 (Via Gibilmanna, Via
/// Giovanni Meli). OSM's one residential polygon covers the whole town (38.028-38.042 N,
/// 14.011-14.030 E), so the area is this outline, drawn on the OSM streets in the scene's
/// frame (x, z [m]: -11020,-1720 at the west end of the Lungomare round to -11020,-1460 on
/// Via Roma) and converted to latitude / longitude; it leaves out the Rocca (no streets),
/// the town south of Via Roma and the SS113 itself.
const CEFALU_OUTLINE: &[[f64; 2]] = &[
    [38.034511, 14.011259],
    [38.036174, 14.016022],
    [38.037810, 14.017709],
    [38.040873, 14.017555],
    [38.041889, 14.020504],
    [38.041732, 14.023355],
    [38.041416, 14.028715],
    [38.041177, 14.032479],
    [38.037669, 14.033323],
    [38.036301, 14.031404],
    [38.035153, 14.034268],
    [38.034545, 14.037010],
    [38.033734, 14.037021],
    [38.033802, 14.034285],
    [38.034048, 14.031433],
    [38.034027, 14.028813],
    [38.040338, 14.029071],
    [38.040575, 14.025080],
    [38.033726, 14.025171],
    [38.032820, 14.024499],
    [38.033431, 14.022212],
    [38.033856, 14.019130],
    [38.033380, 14.016059],
    [38.033000, 14.013786],
    [38.032168, 14.011290],
];

/// The SS113 from just east of Castel di Tusa to the western edge of Cefal\u{f9} (~26 km).
/// The east end is on the coast east of the village (past the Viadotto Tusa, before the
/// small bridges at lon 14.284); the west end where the road number resumes west of the
/// town (see the bake report for the exact stations).
pub const TUSA_CEFALU: Spec = Spec {
    name: "tusa-cefalu",
    title: "SS113, Castel di Tusa \u{2013} Cefal\u{f9}",
    attribution: ATTRIBUTION,
    route_ref: "SS113",
    extent: Extent::Ends([[38.0292, 13.9920], [38.0091, 14.2792]]),
    start: Start::Near { latlon: [38.0083, 14.2524], west: true },
    runout: 20.0,
    reach: 260.0,
    areas: &[
        Area { name: "Castel di Tusa", latlon: [38.00825, 14.25241], radius: 700.0, grow: 25.0, outline: &[] },
        // (the place is the middle of the outline, x -9873, z -1962; every outline point lies
        // within 1253 m of it)
        Area { name: "Cefal\u{f9}", latlon: [38.0368, 14.0243], radius: 1300.0, grow: 15.0, outline: CEFALU_OUTLINE },
    ],
    // The asphalt lane from the SS113 down to the pitches of Camping Lo Scoglio.
    streets: &[1160644880],
    region_scene: Some("tusa-village"),
    regions: &[
        // Castel di Tusa: every street of its drivable area (x 9520..10868, z 1153..1688 in the
        // full bake), the headland and its islets, the fishing beach, the seafront and the
        // station.
        RegionPreset {
            name: "village",
            scene: "tusa-village",
            bbox: [9450.0, 950.0, 11000.0, 1750.0],
        },
        // Cefal\u{f9}: its drivable outline (`CEFALU_OUTLINE`) and the SS113 below it.
        RegionPreset {
            name: "cefalu",
            scene: "cefalu-town",
            bbox: [-11100.0, -2600.0, -8700.0, -1350.0],
        },
    ],
};

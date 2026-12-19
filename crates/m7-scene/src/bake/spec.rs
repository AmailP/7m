//! Per-scene settings: the only scene-specific input of the baker besides the data folder.
//! Everything else (which ways form the route, the links, junctions, structures, signs)
//! follows from the data by the rules in the other modules.

pub struct Spec {
    pub name: &'static str,
    pub title: &'static str,
    /// The drawing rules its scenes are written with (`Scene::drawing`): the town work's
    /// look for the coast road, which carries Cefalù's old town; the drawing of before for
    /// a scene the town work did not change (the Busa keeps the look of its released pack,
    /// by the same hold-back as `m7-app`'s `scene::town_look`).
    pub drawing: u32,
    pub attribution: &'static [&'static str],
    /// OSM `ref` of the route's ways.
    pub route_ref: &'static str,
    /// OSM ways (by id) that carry the road number but are not on the route: stray tags
    /// that would pull the route off its road.
    pub route_skip: &'static [u64],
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
    /// Other numbered roads built whole (see [`Arm`]).
    pub arms: &'static [Arm],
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
    pub outline: Outline,
}

/// A numbered road other than the route, built whole between two places: the ways carrying
/// `road_ref` (alone or in a `;` list) between the points of that road nearest the two
/// `ends` (latitude, longitude) [deg] are drivable ribbons whatever their distance from the
/// route, and the reach counts from them as it does from the route. It must join the
/// route, an area or another arm. Beyond its ends the road goes on for the reach, to a
/// barrier.
pub struct Arm {
    pub name: &'static str,
    pub road_ref: &'static str,
    pub ends: [[f64; 2]; 2],
}

/// What a drivable area's outline is made of.
pub enum Outline {
    /// The OSM `landuse=residential` polygons coming within the radius of the place.
    Residential,
    /// A circle of the radius round the place: for a town whose built-up land is not
    /// mapped as polygons.
    Circle,
    /// A drawn outline (latitude, longitude) [deg] in place of the residential polygons.
    /// `radius` is not used (the street underpasses are looked for inside the outline).
    Drawn(&'static [[f64; 2]]),
}

impl Outline {
    /// The drawn outline's points; empty for an area that has none.
    pub fn drawn(&self) -> &'static [[f64; 2]] {
        match self {
            Outline::Drawn(p) => p,
            Outline::Residential | Outline::Circle => &[],
        }
    }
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
    /// On the drivable road (the route, a link or a street) passing nearest this place
    /// (latitude, longitude) [deg], in its right-hand lane, facing the way along it that
    /// is nearest to the compass `bearing` [deg, 0 = north, 90 = east]. With `way`, only
    /// a road built from that OSM way.
    On { latlon: [f64; 2], bearing: f64, way: Option<u64> },
}

/// Every scene the baker knows.
pub const ALL: [&Spec; 2] = [&TUSA_CEFALU, &BUSA];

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
    drawing: crate::format::DRAWING_TOWN,
    attribution: ATTRIBUTION,
    route_ref: "SS113",
    route_skip: &[],
    extent: Extent::Ends([[38.0292, 13.9920], [38.0091, 14.2792]]),
    start: Start::Near { latlon: [38.0083, 14.2524], west: true },
    runout: 20.0,
    reach: 260.0,
    areas: &[
        Area { name: "Castel di Tusa", latlon: [38.00825, 14.25241], radius: 700.0, grow: 25.0, outline: Outline::Residential },
        // (the place is the middle of the outline, x -9873, z -1962; `radius` is not used
        // for an outlined area)
        Area { name: "Cefal\u{f9}", latlon: [38.0368, 14.0243], radius: 1300.0, grow: 15.0, outline: Outline::Drawn(CEFALU_OUTLINE) },
    ],
    arms: &[],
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

const ATTRIBUTION_BUSA: &[&str] = &[
    "Terrain: Provincia Autonoma di Trento \u{2014} LiDAR PAT 2014 / 2018 (terrain and first-return surface models), CC BY 4.0; averaged onto the scene grid, roads carved in, lake beds drawn",
    "\u{a9} OpenStreetMap contributors (ODbL)",
    "This scene file is a database derived from OpenStreetMap, offered under the Open Database License (ODbL) 1.0; see SCENE-LICENCE.md",
];

/// The Busa, the plain at the head of Lake Garda between Riva del Garda and Arco: the
/// SS45bis from where it leaves the lake-side tunnels south of Riva, round the town
/// (Galleria Englo), east along Via Sant'Andrea and Via Santa Caterina, round Arco on its
/// bypass and north towards Dro (10 km), the streets of Riva's centre, the lake road from
/// Riva to Torbole and the roads from Torbole up to Nago and from Nago to Arco. The first
/// stage of a larger scene.
pub const BUSA: Spec = Spec {
    name: "busa",
    title: "Busa: SS45bis, Riva del Garda \u{2013} Arco",
    drawing: 0,
    attribution: ATTRIBUTION_BUSA,
    route_ref: "SS45bis",
    // In the middle of Arco, off the bypass the number runs on: 6 m of a tertiary street
    // and 5 m of a small roundabout carry it too. With them the route cut through the
    // old town.
    route_skip: &[638851335, 859729336, 1176597815],
    // South: Via Giacomo Cis, north of the last lake-side tunnel's portal; north: the
    // open road between Arco and the Ceniga roundabout.
    extent: Extent::Ends([[45.8810, 10.8380], [45.9330, 10.8972]]),
    // Viale Giancarlo Maroni in Riva, on its last stretch before the sailing club on the
    // lake shore (about 50 m from it), facing north, away from the lake.
    start: Start::On { latlon: [45.88366, 10.84436], bearing: 0.0, way: Some(80746628) },
    runout: 20.0,
    reach: 260.0,
    // Riva's centre between the SS45bis on its west side and Viale Maroni on its east
    // side. OSM has no residential land-use polygon here, so the area is a circle round
    // the old town; 450 m takes in both (the route is about 270 m west of the centre,
    // Viale Maroni about 250 m east).
    areas: &[Area { name: "Riva del Garda", latlon: [45.8857, 10.8413], radius: 450.0, grow: 0.0, outline: Outline::Circle }],
    // The lake road: the SS240 from Riva's Largo Bensheim roundabout along the shore (Viale
    // Rovereto, the two tunnels under the foot of Monte Brione, Via Gardesana), over the
    // Sarca and through Torbole (Via Matteotti) to the roundabout where the east shore
    // road leaves it. With the two arms after it and the route, a round trip: Riva,
    // Torbole, Nago, Arco, Riva.
    arms: &[
        Arm { name: "Riva \u{2013} Torbole", road_ref: "SS240", ends: [[45.8860, 10.8452], [45.8707, 10.8760]] },
        // On from Torbole's roundabout up the ramp above the lake (Pontera nuova) to the
        // roundabout at Nago where the road to Arco leaves it.
        Arm { name: "Torbole \u{2013} Nago", road_ref: "SS240", ends: [[45.8707, 10.8760], [45.8785, 10.8887]] },
        // From that roundabout north along the foot of the hills to Arco, where it meets
        // the route on the bypass (the roundabout of Viale Rovereto).
        Arm { name: "Nago \u{2013} Arco", road_ref: "SS240dir", ends: [[45.8786, 10.8882], [45.9142, 10.8956]] },
    ],
    // The last stretch of Viale Giancarlo Maroni down to the sailing club: tagged as a
    // pedestrian way in OSM (asphalt), built as a street so the avenue is whole.
    streets: &[80746628],
    region_scene: None,
    regions: &[],
};

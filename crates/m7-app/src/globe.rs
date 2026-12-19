//! The globe of the world scene (docs/superpowers/specs/2026-12-19-world-globe-design.md):
//! the earth as a sphere, seen from space down to one tile, with the S2 grid of the
//! world's objects over it and the tiles that exist lit, in one colour where they are in
//! the cloud and in another where they are on this machine's disk.
//!
//! It covers the whole view while it is open, and the game holds still under it
//! (`UiFlags::frozen`). A camera of its own draws it into an image of its own, on a
//! render layer nothing else is on, so no scene, sky or light of the game takes part:
//! every colour here is the colour on screen.
//!
//! What is drawn, from below: the sea (a sphere, the only part that writes depth, 3 km
//! under the rest so that the land's flat triangles never dip below it), the land, the
//! water on it and its islands (`m7_scene::globe::Globe`, made once by the pack tool: no
//! triangle is computed here), the lit tiles, the coast and the shores, the grid. All but
//! the sea are blended layers drawn in that order whatever their depth; the sea's depth
//! hides the far side of each.
//!
//! For now it opens with `--globe` only, and the list of tiles in the cloud is a
//! stand-in: the cells the world areas' windows cover (`cloud_stand_in`), until the
//! world's directory objects exist. The jump to a place waits for the world scene.

use crate::camera::HudCamera;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::RenderTarget;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use m7_scene::globe as g;
use m7_scene::s2cell::{self, Cell};
use std::collections::BTreeSet;

/// The earth's land and water (`cargo run -p m7-scene --example globe_pack`).
const EARTH: &[u8] = include_bytes!("../../m7-scene/globe/earth.m7globe");

/// The sphere's radius [km]: the earth's mean radius (IUGG: 6371.0088 km). One unit of
/// the globe's space is a kilometre.
const R: f64 = 6371.0;
/// The sea's sphere lies this far under the rest [km]: more than the land's flat
/// triangles dip (0.97 km for `globe::MAX_EDGE`) and its own facets only go lower.
const SEA_UNDER: f64 = 3.0;
/// The render layer of everything on the globe (the minimap's marker has 1).
const LAYER: usize = 2;
/// The camera's vertical field of view.
const FOV: f32 = 40.0 * std::f32::consts::PI / 180.0;
/// The camera's height above the ground [km]: from a tile filling the view (a tile is
/// about a kilometre) to the whole earth with room round it.
const HEIGHT: [f64; 2] = [1.5, 25_000.0];
/// The levels of the world's objects that the grid shows: directory, far, mid, tile.
const LEVELS: [u8; 4] = [5, 9, 11, 13];
/// A level's lines appear when its cells are this many points wide on screen and are
/// at full strength at twice that.
const LINE_FROM: f64 = 14.0;
/// Lit cells are shown at the finest level whose cells are at least this wide [points].
const CELL_FROM: f64 = 6.0;

// Colours (sRGB). A choice, shown to the owner.
const SPACE: [f32; 3] = [0.055, 0.065, 0.09];
const SEA: [f32; 3] = [0.69, 0.84, 0.94];
const LAND: [f32; 3] = [0.945, 0.935, 0.90];
const COAST: [f32; 4] = [0.36, 0.50, 0.62, 0.85];
const SHORE: [f32; 4] = [0.36, 0.50, 0.62, 0.55];
const GRID: [f32; 3] = [0.16, 0.20, 0.28];
/// A tile in the cloud, and one on this machine's disk: see-through, so the land, the
/// water and the grid under a lit tile still show.
const CLOUD: [f32; 4] = [1.0, 0.50, 0.05, 0.60];
const DISK: [f32; 4] = [0.0, 0.62, 0.35, 0.65];

/// Where the globe's camera is: over a latitude and longitude [deg], at a height [km].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub lat: f64,
    pub lon: f64,
    pub height: f64,
}

impl View {
    /// The whole earth, Europe in the middle.
    pub const START: View = View {
        lat: 30.0,
        lon: 10.0,
        height: 20_000.0,
    };

    /// `LAT,LON,KM` (`--globe`).
    pub fn parse(s: &str) -> Result<View, String> {
        let v: Vec<f64> = s
            .split(',')
            .map(|x| x.trim().parse::<f64>())
            .collect::<Result<_, _>>()
            .map_err(|_| format!("'{s}' is not LAT,LON,KM"))?;
        match v[..] {
            [lat, lon, height]
                if (-90.0..=90.0).contains(&lat)
                    && (-180.0..=180.0).contains(&lon)
                    && (HEIGHT[0]..=HEIGHT[1]).contains(&height) =>
            {
                Ok(View { lat, lon, height })
            }
            [_, _, _] => Err(format!(
                "'{s}': latitude -90 to 90, longitude -180 to 180, height {} to {} km",
                HEIGHT[0], HEIGHT[1]
            )),
            _ => Err(format!("'{s}' is not LAT,LON,KM")),
        }
    }

    fn clamped(self) -> View {
        View {
            lat: self.lat.clamp(-89.5, 89.5),
            lon: (self.lon + 180.0).rem_euclid(360.0) - 180.0,
            height: self.height.clamp(HEIGHT[0], HEIGHT[1]),
        }
    }

    /// The direction of the place under the camera (S2's axes).
    fn middle(self) -> [f64; 3] {
        s2cell::xyz_of_latlon(self.lat, self.lon)
    }

    /// The camera's frame in the globe's space [km]: its position, and unit vectors to
    /// its right, up and forwards (north is up).
    fn frame(self) -> [[f64; 3]; 4] {
        let m = to_space(self.middle(), 1.0);
        let back = m;
        let up0 = [0.0, 1.0, 0.0];
        let right = unit(cross(up0, back));
        let up = cross(back, right);
        [
            m.map(|x| x * (R + self.height)),
            right,
            up,
            back.map(|x| -x),
        ]
    }

    /// Kilometres of ground a point of the screen covers under the camera, for a view
    /// `h` points high.
    fn km_per_point(self, h: f64) -> f64 {
        2.0 * self.height * (FOV as f64 / 2.0).tan() / h
    }

    /// The ray through a place of the view (`x`, `y` in points from its top left corner,
    /// the view `w` by `h`) meets the sphere here (S2's axes), if it does.
    fn pick(self, x: f64, y: f64, w: f64, h: f64) -> Option<[f64; 3]> {
        let [eye, right, up, fwd] = self.frame();
        let t = (FOV as f64 / 2.0).tan();
        let (nx, ny) = ((2.0 * x / w - 1.0) * t * w / h, (1.0 - 2.0 * y / h) * t);
        let dir = [0, 1, 2].map(|i| fwd[i] + nx * right[i] + ny * up[i]);
        g::ray_hit(from_space(eye.map(|v| v / R)), from_space(dir))
    }

    /// The part of the sphere in view, as a cap round the place under the camera [rad]:
    /// out to the view's corners, or to the horizon where a corner looks past the earth.
    fn cap(self, w: f64, h: f64) -> f64 {
        let horizon = (R / (R + self.height)).acos();
        match self.pick(0.0, 0.0, w, h) {
            Some(p) => g::angle(p, self.middle()).min(horizon),
            None => horizon,
        }
    }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    a.map(|x| x / l)
}

/// A direction of S2 (z to the north pole) in the globe's space (y up), `r` long: the
/// axes in turn, so nothing is mirrored.
fn to_space(p: [f64; 3], r: f64) -> [f64; 3] {
    [p[1] * r, p[2] * r, p[0] * r]
}

fn from_space(p: [f64; 3]) -> [f64; 3] {
    [p[2], p[0], p[1]]
}

fn vertex(p: [f64; 3], r: f64) -> [f32; 3] {
    to_space(p, r).map(|x| x as f32)
}

/// How wide a cell of a level is [km], near enough for choosing what to show (a quarter
/// of the earth's girth over the cells along a face; the Busa's tiles are 1,067 by 918 m).
fn cell_km(level: u8) -> f64 {
    10_000.0 / (1u64 << level) as f64
}

/// The tiles that exist: in the cloud, and on this machine's disk (cells of level 13).
#[derive(Resource, Default, Clone)]
pub struct GlobeTiles {
    pub cloud: BTreeSet<Cell>,
    pub disk: BTreeSet<Cell>,
}

/// The tile level (the world scene's felt tiles).
pub const TILE: u8 = 13;

/// The stand-in for the cloud's list until the world's directory objects exist: the
/// tiles each world area's lidar window touches (`data/<area>/window.json`, a square of
/// UTM metres), found from points 100 m apart over it and 10 m apart along its edge.
pub fn cloud_stand_in() -> BTreeSet<Cell> {
    const WINDOWS: [&str; 1] = [include_str!("../../../data/busa/window.json")];
    let mut out = BTreeSet::new();
    for w in WINDOWS {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(w) else {
            continue;
        };
        let b: Vec<f64> = v["bbox"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_f64()).collect())
            .unwrap_or_default();
        // (the frame is ETRS89 / UTM: EPSG:258 and the zone)
        let zone = v["crs"]
            .as_str()
            .and_then(|c| c.strip_prefix("EPSG:258"))
            .and_then(|z| z.parse::<u32>().ok());
        let (Some(zone), &[e0, n0, e1, n1]) = (zone, &b[..]) else {
            continue;
        };
        let mut see = |e: f64, n: f64| {
            let [lat, lon] = m7_scene::geo::utm_to_latlon(e, n, zone);
            out.insert(Cell::of_latlon(lat, lon, TILE));
        };
        let steps = |a: f64, b: f64, d: f64| {
            let n = ((b - a) / d).ceil().max(1.0) as usize;
            (0..=n).map(move |i| a + (b - a) * i as f64 / n as f64)
        };
        for e in steps(e0, e1, 100.0) {
            for n in steps(n0, n1, 100.0) {
                see(e, n);
            }
        }
        for e in steps(e0, e1, 10.0) {
            see(e, n0);
            see(e, n1);
        }
        for n in steps(n0, n1, 10.0) {
            see(e0, n);
            see(e1, n);
        }
    }
    out
}

/// The tiles in a folder laid out as the world's bucket and the game's cache are
/// (`f1/13/<token>.<checksum>.m7t`, the design's section 10.4): the cells their names give.
#[cfg(not(target_arch = "wasm32"))]
pub fn tiles_in_folder(dir: &std::path::Path) -> BTreeSet<Cell> {
    let mut out = BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(dir.join("f1").join(TILE.to_string())) else {
        return out;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.ends_with(".m7t") {
            continue;
        }
        let token = name.split('.').next().unwrap_or("");
        if let Some(c) = Cell::from_token(token).filter(|c| c.level == TILE) {
            out.insert(c);
        }
    }
    out
}

/// Where tiles on disk are looked for: `M7_WORLD` when it is a folder, else the world's
/// cache in the user data folder.
#[cfg(not(target_arch = "wasm32"))]
fn disk_folder() -> std::path::PathBuf {
    match std::env::var_os("M7_WORLD").map(std::path::PathBuf::from) {
        Some(p) if p.is_dir() => p,
        _ => crate::paths::dirs().data.join("scenes").join("world"),
    }
}

/// The globe: whether it is open and where its camera is.
#[derive(Resource)]
pub struct Globe {
    pub open: bool,
    pub view: View,
    /// What the overlay (grid, lit cells) was last made for.
    drawn: Option<(View, [u32; 2])>,
    /// Whether the cameras and the game's hold follow `open` already.
    applied: Option<bool>,
    /// The game was holding still for another reason when the globe opened.
    was_frozen: bool,
}

pub struct GlobePlugin {
    /// `--globe [LAT,LON,KM]`: open at the start, there.
    pub open: Option<View>,
}

impl Plugin for GlobePlugin {
    fn build(&self, app: &mut App) {
        let mut tiles = GlobeTiles {
            cloud: cloud_stand_in(),
            ..default()
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            tiles.disk = tiles_in_folder(&disk_folder());
        }
        // (a tile on disk exists, whatever the list says)
        tiles.cloud.extend(tiles.disk.iter().copied());
        app.insert_resource(tiles)
            .insert_resource(Globe {
                open: self.open.is_some(),
                view: self.open.unwrap_or(View::START).clamped(),
                drawn: None,
                applied: None,
                was_frozen: false,
            })
            .add_systems(Startup, setup)
            // After the game's input: it reads Esc as "quit" unless the game holds still,
            // so the Esc that closes the globe must not let the game go in the same frame
            // before the input has looked.
            .add_systems(
                Update,
                (
                    apply_open,
                    fit_image,
                    control,
                    place_camera,
                    overlay,
                    readout,
                )
                    .chain()
                    .after(crate::Stage::Input),
            );
    }
}

#[derive(Component)]
struct GlobeCamera;
/// The node that shows the globe's image over the whole view.
#[derive(Component)]
struct GlobeRoot;
#[derive(Component)]
struct Readout;
/// What is made again when the view changes: the grid's lines and the lit cells.
#[derive(Component)]
struct Overlay;

/// The image the globe's camera draws into.
#[derive(Resource)]
struct GlobeImage(Handle<Image>);

/// The materials of what is made again with the view.
#[derive(Resource)]
struct OverlayLook {
    cells: Handle<StandardMaterial>,
    lines: Handle<StandardMaterial>,
}

/// A blended, unlit layer: `order` says which is drawn over which (the layers share one
/// place, so the order alone sorts them; the greater is drawn later). Lines must have 0:
/// the order is also the pipeline's depth bias, which only triangles can have. So the
/// filled layers count up to the lines from below.
fn layer(colour: Color, order: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: colour,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        double_sided: true,
        alpha_mode: AlphaMode::Blend,
        depth_bias: order,
        ..default()
    }
}

fn fill_mesh(f: &g::Fill) -> Mesh {
    let dirs: Vec<[f64; 3]> = f
        .points
        .iter()
        .map(|p| g::xyz([p[0] as f64, p[1] as f64]))
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        dirs.iter().map(|&d| vertex(d, R)).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        dirs.iter().map(|&d| vertex(d, 1.0)).collect::<Vec<_>>(),
    )
    .with_inserted_indices(Indices::U32(f.tris.clone()))
}

/// Lines of directions as one mesh of line pieces, each point with a colour (linear).
fn line_mesh<'a>(lines: impl Iterator<Item = (&'a [[f64; 3]], [f32; 4])>) -> Mesh {
    let (mut pos, mut nor, mut col) = (Vec::new(), Vec::new(), Vec::new());
    for (l, c) in lines {
        for w in l.windows(2) {
            for p in w {
                pos.push(vertex(*p, R));
                nor.push(vertex(*p, 1.0));
                col.push(c);
            }
        }
    }
    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
}

/// A see-through colour as it comes out over the land (blended in linear light, as the
/// picture is): the legend's squares.
fn over_land(c: [f32; 4]) -> Color {
    let (top, under) = (linear(c), linear([LAND[0], LAND[1], LAND[2], 1.0]));
    let mix = |i: usize| top[i] * top[3] + under[i] * (1.0 - top[3]);
    Color::linear_rgb(mix(0), mix(1), mix(2))
}

fn linear(c: [f32; 4]) -> [f32; 4] {
    let l = Color::srgba(c[0], c[1], c[2], c[3]).to_linear();
    [l.red, l.green, l.blue, l.alpha]
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let image = images.add(Image::new_target_texture(
        64,
        64,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands.insert_resource(GlobeImage(image.clone()));
    commands.spawn((
        GlobeCamera,
        Camera3d::default(),
        Camera {
            // (before the minimap, -2, the 3D view, -1, and the HUD, 0, which shows it)
            order: -3,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::srgb(SPACE[0], SPACE[1], SPACE[2])),
            ..default()
        },
        RenderTarget::Image(image.clone().into()),
        Projection::Perspective(PerspectiveProjection {
            fov: FOV,
            ..default()
        }),
        // (thin lines: without it they crawl as the globe turns)
        Msaa::Sample4,
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        bevy::core_pipeline::tonemapping::DebandDither::Disabled,
        RenderLayers::layer(LAYER),
        Transform::default(),
    ));
    commands
        .spawn((
            GlobeRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: Display::None,
                ..default()
            },
            ImageNode::new(image),
            // (over the 3D view and the HUD)
            GlobalZIndex(1000),
        ))
        .with_children(|p| {
            // Both lines of text on a dark plate: the land under them is light.
            let plate = |node: Node| {
                (
                    Node {
                        position_type: PositionType::Absolute,
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        column_gap: Val::Px(8.0),
                        align_items: AlignItems::Center,
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        ..node
                    },
                    BackgroundColor(Color::srgba(SPACE[0], SPACE[1], SPACE[2], 0.82)),
                )
            };
            let words = |s: &str| {
                (
                    Text::new(s),
                    TextFont {
                        font_size: 14.0.into(),
                        ..default()
                    },
                    TextColor(Color::srgb(0.86, 0.89, 0.93)),
                )
            };
            p.spawn(plate(Node {
                left: Val::Px(14.0),
                bottom: Val::Px(12.0),
                ..default()
            }))
            .with_children(|l| {
                l.spawn((Readout, words("")));
            });
            p.spawn(plate(Node {
                left: Val::Px(14.0),
                top: Val::Px(12.0),
                ..default()
            }))
            .with_children(|l| {
                for (c, name) in [(CLOUD, "in the cloud"), (DISK, "on this disk")] {
                    l.spawn((
                        Node {
                            width: Val::Px(13.0),
                            height: Val::Px(13.0),
                            ..default()
                        },
                        BackgroundColor(over_land(c)),
                    ));
                    l.spawn((
                        words(name),
                        Node {
                            margin: UiRect::right(Val::Px(10.0)),
                            ..default()
                        },
                    ));
                }
            });
        });

    let earth = match g::Globe::read(EARTH) {
        Ok(e) => e,
        Err(e) => {
            warn!("{e}");
            g::Globe::default()
        }
    };
    let mut part = |mesh: Mesh, material: StandardMaterial| {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(material)),
            Transform::default(),
            RenderLayers::layer(LAYER),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    };
    let rgb = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]);
    // The sea: the one opaque part.
    part(
        Sphere::new((R - SEA_UNDER) as f32).mesh().uv(180, 90),
        StandardMaterial {
            base_color: rgb(SEA),
            unlit: true,
            fog_enabled: false,
            ..default()
        },
    );
    part(fill_mesh(&earth.land), layer(rgb(LAND), -6.0));
    part(fill_mesh(&earth.water), layer(rgb(SEA), -5.0));
    part(fill_mesh(&earth.islands), layer(rgb(LAND), -4.0));
    let dirs = |lines: &Vec<Vec<[f32; 2]>>| -> Vec<Vec<[f64; 3]>> {
        lines
            .iter()
            .map(|l| {
                l.iter()
                    .map(|p| g::xyz([p[0] as f64, p[1] as f64]))
                    .collect()
            })
            .collect()
    };
    let (coast, shore) = (dirs(&earth.coast), dirs(&earth.shore));
    part(
        line_mesh(
            coast
                .iter()
                .map(|l| (&l[..], linear(COAST)))
                .chain(shore.iter().map(|l| (&l[..], linear(SHORE)))),
        ),
        layer(Color::WHITE, 0.0),
    );
    commands.insert_resource(OverlayLook {
        cells: materials.add(layer(Color::WHITE, -3.0)),
        lines: materials.add(layer(Color::WHITE, 0.0)),
    });
}

/// Opening and closing: the globe's camera and node on, the panels' layer off and the
/// game held still, and back. Esc closes it. The 3D view's camera stays on under the globe: under the real sky
/// Bevy 0.20.1's atmosphere stops the program when no camera with an atmosphere is drawn
/// (`bevy_pbr` `atmosphere/environment.rs`, the probe's bind group), so the scene is
/// still drawn, unseen, while the globe is open.
fn apply_open(
    mut globe: ResMut<Globe>,
    keys: Res<ButtonInput<KeyCode>>,
    mut flags: ResMut<crate::UiFlags>,
    mut cams: Query<&mut Camera, With<GlobeCamera>>,
    mut panels: Query<&mut Camera, (With<bevy_egui::PrimaryEguiContext>, Without<GlobeCamera>)>,
    mut root: Query<&mut Node, With<GlobeRoot>>,
) {
    if globe.open && keys.just_pressed(KeyCode::Escape) {
        globe.open = false;
    }
    if globe.applied == Some(globe.open) {
        return;
    }
    let open = globe.open;
    if open {
        globe.was_frozen = flags.frozen;
        flags.frozen = true;
        globe.drawn = None;
    } else if globe.applied.is_some() {
        flags.frozen = globe.was_frozen;
    }
    for mut c in &mut cams {
        c.is_active = open;
    }
    // (the drawer's tab and the panels are not part of the globe)
    for mut c in &mut panels {
        c.is_active = !open;
    }
    for mut n in &mut root {
        n.display = if open { Display::Flex } else { Display::None };
    }
    globe.applied = Some(open);
}

/// The globe's image at the size of what the HUD draws into, pixel for pixel.
fn fit_image(
    globe: Res<Globe>,
    image: Res<GlobeImage>,
    hud: Query<&Camera, With<HudCamera>>,
    mut cam: Query<&mut Camera, (With<GlobeCamera>, Without<HudCamera>)>,
    mut images: ResMut<Assets<Image>>,
) {
    if !globe.open {
        return;
    }
    let Some(want) = hud.single().ok().and_then(|c| c.physical_target_size()) else {
        return;
    };
    if want.x == 0 || want.y == 0 || images.get(&image.0).is_some_and(|i| i.size() == want) {
        return;
    }
    if let Some(mut img) = images.get_mut(&image.0) {
        img.resize(bevy::render::render_resource::Extent3d {
            width: want.x,
            height: want.y,
            depth_or_array_layers: 1,
        });
    }
    // (The camera's target size is recomputed only when the camera changes.)
    for mut c in &mut cam {
        c.set_changed();
    }
}

/// The view's size in points (the HUD's).
fn view_points(hud: &Query<&Camera, With<HudCamera>>) -> Option<Vec2> {
    hud.single().ok().and_then(|c| c.logical_viewport_size())
}

/// Turning and zooming: drag with the mouse (the ground follows the pointer), the wheel
/// (or two fingers on a trackpad) zooms; the arrow keys turn, Page Up and Page Down zoom.
/// Not in a screenshot run, whose window may be under the pointer.
#[allow(clippy::too_many_arguments)]
fn control(
    mut globe: ResMut<Globe>,
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    hud: Query<&Camera, With<HudCamera>>,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
) {
    if !globe.open || offscreen.is_some() {
        return;
    }
    let Some(size) = view_points(&hud) else {
        return;
    };
    let mut v = globe.view;
    // A point of the screen as degrees of the sphere under the camera (never more than
    // a quarter of a degree a point: from far away the sphere's edge moves faster).
    let deg = (v.km_per_point(size.y as f64) / R).to_degrees().min(0.25);
    let (mut dx, mut dy) = (0.0, 0.0);
    if buttons.pressed(MouseButton::Left) {
        dx -= motion.delta.x as f64;
        dy += motion.delta.y as f64;
    }
    let key = |k: KeyCode| keys.pressed(k) as i32 as f64;
    let pace = 500.0 * time.delta_secs_f64();
    dx += pace * (key(KeyCode::ArrowRight) - key(KeyCode::ArrowLeft));
    dy += pace * (key(KeyCode::ArrowUp) - key(KeyCode::ArrowDown));
    v.lon += dx * deg / v.lat.to_radians().cos().max(0.05);
    v.lat += dy * deg;
    let mut zoom = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y as f64,
        MouseScrollUnit::Pixel => scroll.delta.y as f64 / 40.0,
    };
    zoom += 6.0 * time.delta_secs_f64() * (key(KeyCode::PageUp) - key(KeyCode::PageDown));
    v.height *= (-0.15 * zoom).exp();
    let v = v.clamped();
    if v != globe.view {
        globe.view = v;
    }
}

fn place_camera(
    globe: Res<Globe>,
    mut cam: Query<(&mut Transform, &mut Projection), With<GlobeCamera>>,
) {
    if !globe.open {
        return;
    }
    let Ok((mut t, mut proj)) = cam.single_mut() else {
        return;
    };
    let v = globe.view;
    let [eye, _, _, _] = v.frame();
    let at = Transform::from_translation(Vec3::new(eye[0] as f32, eye[1] as f32, eye[2] as f32))
        .looking_at(Vec3::ZERO, Vec3::Y);
    if *t != at {
        *t = at;
    }
    if let Projection::Perspective(p) = &mut *proj {
        // Nothing is nearer than the ground under the camera (the land dips a kilometre
        // at most), nothing farther than the sphere's far side.
        let (near, far) = ((0.4 * v.height) as f32, (2.0 * R + v.height) as f32);
        if p.near != near || p.far != far {
            p.near = near;
            p.far = far;
        }
    }
}

/// What the overlay shows for a view: per level of the grid its lines' strength (0: not
/// shown), and the level the lit cells are shown at.
fn levels_for(view: View, h: f64) -> ([f32; 4], u8) {
    let km = view.km_per_point(h);
    let strength = LEVELS.map(|l| ((cell_km(l) / km / LINE_FROM - 1.0).clamp(0.0, 1.0)) as f32);
    let cells = LEVELS
        .iter()
        .rev()
        .copied()
        .find(|&l| cell_km(l) / km >= CELL_FROM)
        .unwrap_or(LEVELS[0]);
    (strength, cells)
}

/// The lit cells of a level over a cap: each with how much of it is in the cloud's
/// colour and how much on disk's (the share of its tiles that are on disk).
fn lit_cells(tiles: &GlobeTiles, level: u8, middle: [f64; 3], cap: f64) -> Vec<(Cell, f32)> {
    let mut all: std::collections::BTreeMap<Cell, (u32, u32)> = Default::default();
    for c in &tiles.cloud {
        all.entry(c.parent(level)).or_default().0 += 1;
    }
    for c in &tiles.disk {
        all.entry(c.parent(level)).or_default().1 += 1;
    }
    let reach = cap + 1.5 * cell_km(level) / R;
    all.into_iter()
        .filter(|(c, _)| {
            let k = c.corners_xyz();
            let mid = unit([0, 1, 2].map(|i| k[0][i] + k[1][i] + k[2][i] + k[3][i]));
            g::angle(mid, middle) <= reach
        })
        .map(|(c, (n, d))| (c, d as f32 / n.max(1) as f32))
        .collect()
}

/// The grid's lines and the lit cells, made again when the view has changed.
#[allow(clippy::too_many_arguments)]
fn overlay(
    mut commands: Commands,
    mut globe: ResMut<Globe>,
    tiles: Res<GlobeTiles>,
    look: Option<Res<OverlayLook>>,
    hud: Query<&Camera, With<HudCamera>>,
    old: Query<Entity, With<Overlay>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if !globe.open {
        return;
    }
    let (Some(look), Some(size)) = (look, view_points(&hud)) else {
        return;
    };
    let key = (globe.view, [size.x as u32, size.y as u32]);
    if globe.drawn == Some(key) && !tiles.is_changed() {
        return;
    }
    globe.drawn = Some(key);
    for e in &old {
        commands.entity(e).despawn();
    }
    let v = globe.view;
    let (w, h) = (size.x as f64, size.y as f64);
    let (middle, cap) = (v.middle(), v.cap(w, h));
    let (strength, cell_level) = levels_for(v, h);

    // The lit cells. A tile is in the cloud's colour or the disk's. A coarser cell holding
    // tiles of both is the cloud's colour with a square of the disk's in its middle, as
    // much of the cell's area as the share of its tiles that are on disk.
    let (mut pos, mut nor, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (cloud, disk) = (linear(CLOUD), linear(DISK));
    for (c, on_disk) in lit_cells(&tiles, cell_level, middle, cap) {
        // (a piece of a cell no longer than a degree, as the lines')
        let n = (cell_km(c.level) / R).to_degrees().ceil().max(1.0) as usize;
        let (square, frame) = g::cell_inset(c, n, on_disk as f64);
        for (parts, colour) in [(frame, cloud), (square, disk)] {
            for (p, t) in parts {
                let base = pos.len() as u32;
                pos.extend(p.iter().map(|&d| vertex(d, R)));
                nor.extend(p.iter().map(|&d| vertex(d, 1.0)));
                col.extend(std::iter::repeat_n(colour, p.len()));
                idx.extend(t.iter().map(|i| i + base));
            }
        }
    }
    if !idx.is_empty() {
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx));
        commands.spawn((
            Overlay,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(look.cells.clone()),
            Transform::default(),
            RenderLayers::layer(LAYER),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    }

    // The grid: every level whose cells are wide enough, the coarser the stronger.
    let piece = (cap / 48.0).clamp(1e-7, 1f64.to_radians());
    let mut lines: Vec<(Vec<[f64; 3]>, [f32; 4])> = Vec::new();
    let shown = strength.iter().filter(|&&s| s > 0.0).count();
    let mut rank = 0;
    for (l, s) in LEVELS.into_iter().zip(strength) {
        if s <= 0.0 {
            continue;
        }
        rank += 1;
        // (the finest level shown is the faintest)
        let alpha =
            s * (0.62 - 0.13 * (rank - 1) as f32).max(0.22) * if shown == 1 { 0.7 } else { 1.0 };
        let c = linear([GRID[0], GRID[1], GRID[2], alpha]);
        lines.extend(
            g::grid_lines(middle, cap, l, piece)
                .into_iter()
                .map(|line| (line, c)),
        );
    }
    if !lines.is_empty() {
        commands.spawn((
            Overlay,
            Mesh3d(meshes.add(line_mesh(lines.iter().map(|(l, c)| (&l[..], *c))))),
            MeshMaterial3d(look.lines.clone()),
            Transform::default(),
            RenderLayers::layer(LAYER),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    }
}

/// What a place is, for the readout: its latitude and longitude, its tile's token, and
/// whether the tile is in the cloud, on disk, or not there.
pub fn describe(tiles: &GlobeTiles, p: [f64; 3]) -> String {
    let [lat, lon] = s2cell::latlon_of_xyz(p);
    let tile = Cell::of_xyz(p, TILE);
    let state = if tiles.disk.contains(&tile) {
        "on this disk"
    } else if tiles.cloud.contains(&tile) {
        "in the cloud"
    } else {
        "no tile here"
    };
    // (no degree sign: the HUD's font has none)
    format!(
        "{} {:.4}  {} {:.4}    tile {}    {state}",
        if lat >= 0.0 { "N" } else { "S" },
        lat.abs(),
        if lon >= 0.0 { "E" } else { "W" },
        lon.abs(),
        tile.token()
    )
}

/// The line at the bottom: the place under the pointer (in a screenshot run, with no
/// pointer: the place under the camera).
fn readout(
    globe: Res<Globe>,
    tiles: Res<GlobeTiles>,
    hud: Query<&Camera, With<HudCamera>>,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
    mut text: Query<&mut Text, With<Readout>>,
) {
    if !globe.open {
        return;
    }
    let (Some(size), Ok(mut text)) = (view_points(&hud), text.single_mut()) else {
        return;
    };
    let (w, h) = (size.x as f64, size.y as f64);
    let pointer = match offscreen {
        Some(_) => None,
        None => window.single().ok().and_then(|w| w.cursor_position()),
    };
    let hit = match pointer {
        Some(c) => globe.view.pick(c.x as f64, c.y as f64, w, h),
        None => Some(globe.view.middle()),
    };
    let line = match hit {
        Some(p) => format!("{}    {:.0} km up", describe(&tiles, p), globe.view.height),
        None => format!("{:.0} km up", globe.view.height),
    };
    if text.0 != line {
        text.0 = line;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_busa_stands_in_for_the_cloud() {
        // The Busa's window: 104 tiles (the world scene's design, 4.2), all of level 13,
        // the start's among them.
        let cloud = cloud_stand_in();
        assert_eq!(cloud.len(), 104);
        assert!(cloud.iter().all(|c| c.level == TILE && c.face == 2));
        assert!(cloud.contains(&Cell::of_latlon(45.885, 10.842, TILE)));
    }

    #[test]
    fn view_values() {
        assert_eq!(
            View::parse("45.885, 10.842, 12"),
            Ok(View {
                lat: 45.885,
                lon: 10.842,
                height: 12.0
            })
        );
        for bad in [
            "",
            "45,10",
            "45,10,x",
            "95,10,100",
            "45,200,100",
            "45,10,0.5",
            "45,10,90000",
        ] {
            assert!(View::parse(bad).is_err(), "{bad}");
        }
        // Past the 180th meridian the longitude comes round; the poles are not reached.
        let v = View {
            lat: 95.0,
            lon: 190.0,
            height: 1e9,
        }
        .clamped();
        assert_eq!((v.lat, v.lon, v.height), (89.5, -170.0, HEIGHT[1]));
    }

    #[test]
    fn the_middle_of_the_view_is_the_place_under_the_camera() {
        // The ray through the middle of the view meets the sphere under the camera; one
        // to its right meets it east of there, one above it north; from far away the
        // corners look past the earth.
        let v = View {
            lat: 45.885,
            lon: 10.842,
            height: 12.0,
        };
        let (w, h) = (1600.0, 900.0);
        let mid = v.pick(w / 2.0, h / 2.0, w, h).unwrap();
        assert!(g::angle(mid, v.middle()) < 1e-9);
        let [lat, lon] = s2cell::latlon_of_xyz(v.pick(w / 2.0 + 100.0, h / 2.0, w, h).unwrap());
        assert!(lon > v.lon && (lat - v.lat).abs() < 1e-3);
        let [lat, _] = s2cell::latlon_of_xyz(v.pick(w / 2.0, h / 2.0 - 100.0, w, h).unwrap());
        assert!(lat > v.lat);
        // 100 points are 100 times the kilometres a point covers.
        let east = v.pick(w / 2.0 + 100.0, h / 2.0, w, h).unwrap();
        let km = g::angle(east, v.middle()) * R;
        assert!((km - 100.0 * v.km_per_point(h)).abs() < 0.01 * km, "{km}");
        assert!(View::START.pick(0.0, 0.0, w, h).is_none());
        assert!(View::START.cap(w, h) < std::f64::consts::FRAC_PI_2);
        assert!((v.cap(w, h) * R - 100.0 * v.km_per_point(h) * (8.0f64.hypot(4.5))).abs() < 0.2);
    }

    #[test]
    fn what_is_shown_at_each_height() {
        let h = 900.0;
        let at = |height: f64| {
            levels_for(
                View {
                    lat: 45.0,
                    lon: 10.0,
                    height,
                },
                h,
            )
        };
        // From far away: no tile lines, lit cells at directory level.
        let (s, cells) = at(20_000.0);
        assert_eq!((s[1], s[2], s[3], cells), (0.0, 0.0, 0.0, 5));
        // Over the Busa at 12 km: every level's lines, lit cells are the tiles.
        let (s, cells) = at(12.0);
        assert!(s.iter().all(|&x| x == 1.0), "{s:?}");
        assert_eq!(cells, 13);
        // In between the levels come in one after the other.
        let (s, cells) = at(600.0);
        assert!(s[0] == 1.0 && s[1] > 0.0 && s[3] == 0.0, "{s:?}");
        assert!((9..=11).contains(&cells));
    }

    #[test]
    fn lit_cells_share_out_cloud_and_disk() {
        let cloud = cloud_stand_in();
        let disk: BTreeSet<Cell> = cloud.iter().copied().take(26).collect();
        let tiles = GlobeTiles { cloud, disk };
        let middle = s2cell::xyz_of_latlon(45.885, 10.842);
        // At tile level each cell is all or nothing; at far level one cell, a quarter on
        // disk; a view on the other side of the earth has none.
        let near = lit_cells(&tiles, 13, middle, 0.01);
        assert_eq!(near.len(), 104);
        assert_eq!(near.iter().filter(|x| x.1 == 1.0).count(), 26);
        assert!(near.iter().all(|x| x.1 == 0.0 || x.1 == 1.0));
        let far = lit_cells(&tiles, 9, middle, 0.5);
        assert_eq!(far.len(), 1);
        assert_eq!(far[0].1, 0.25);
        assert!(lit_cells(&tiles, 9, [-middle[0], -middle[1], -middle[2]], 0.5).is_empty());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn tiles_on_disk_are_named_by_their_cells() {
        let dir = std::env::temp_dir().join(format!("m7-globe-test-{}", std::process::id()));
        let tiles = dir.join("f1").join("13");
        std::fs::create_dir_all(&tiles).unwrap();
        let a = Cell::of_latlon(45.885, 10.842, 13);
        let b = Cell::of_latlon(45.9, 10.86, 13);
        for name in [
            format!("{}.0123456789abcdef.m7t", a.token()),
            format!("{}.fedcba9876543210.m7t", b.token()),
            // not tiles: another level's cell, another kind of file, no token
            format!("{}.0123456789abcdef.m7t", a.parent(11).token()),
            format!("{}.0123456789abcdef.low.m7m", a.token()),
            "notes.txt".to_string(),
        ] {
            std::fs::write(tiles.join(name), b"").unwrap();
        }
        let found = tiles_in_folder(&dir);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(found, [a, b].into_iter().collect());
        assert!(tiles_in_folder(&dir.join("nowhere")).is_empty());
    }
}

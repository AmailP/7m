//! The simulation: car physics + input shaping + contacts + cones, advanced in fixed 1 ms
//! ticks. Plain Rust (no Bevy), shared by the windowed app and the self-test.

use crate::cars::CarKind;
use crate::cones::Cone;
use crate::contact::{resolve, CarKin, ContactForce, ContactState};
use crate::layout::Layout;
use crate::scene::{RoadScene, SceneId};
use crate::shaping::{InputShaper, RawInput};
use m7_physics::nalgebra::{Point3, Vector3};
use m7_physics::{Car, CarParams, Controls, Terrain};
use std::sync::Arc;

/// Fixed physics tick [s].
pub const DT: f64 = 0.001;
/// Most physics time simulated per rendered frame; beyond this the sim slows down instead
/// of spiralling.
pub const MAX_CATCH_UP: f64 = 0.05;

#[derive(Clone, Copy, Debug, Default)]
pub struct ContactStats {
    /// Contacts active in the last tick.
    pub active: usize,
    /// Largest total static contact force seen since the last `clear` [N].
    pub peak_force: f64,
    /// Deepest elastic penetration (beyond crush and rail deflection) since the last
    /// `clear` [m].
    pub peak_depth: f64,
    /// Largest permanent crush of a car piece face / deflection of a guard rail at a
    /// contact since the last `clear` [m].
    pub peak_crush: f64,
    pub peak_deflection: f64,
    /// Total static contact force in the last tick [N].
    pub force: f64,
    /// Largest per-tick total since the last `advance` began [N] (one value per rendered
    /// frame for the recorders, so short impacts are not missed between frames).
    pub frame_peak: f64,
    /// What the structure model allows in the last tick: the sum of
    /// `contact::face_force_bound` over the car piece faces in contact [N]; `force` never
    /// exceeds it.
    pub force_bound: f64,
}

pub struct Sim {
    pub car: Car,
    /// Which car this is (`set_car`).
    pub kind: CarKind,
    /// Bumped on every car change (the renderer, HUD, replay buffer and skid marks follow).
    pub car_gen: u32,
    pub layout: Layout,
    /// Ground under the car (also handed to the car): the lot's `layout.terrain()`, or the
    /// road scene's terrain.
    pub terrain: Arc<dyn Terrain>,
    /// Which world this is, and the road scene's data when it is one.
    pub scene: SceneId,
    pub road: Option<Arc<RoadScene>>,
    /// The world scene's baked objects when it is the scene (`world_store`; `road` is then
    /// None).
    pub world: Option<Arc<crate::world_store::World>>,
    /// The world scene: the simulation is holding, the ground round the car not read yet.
    pub world_hold: bool,
    /// This run's chosen start (`--at`) and the scene it was chosen in (`set_start`): in
    /// that scene `reset_to_start` puts the car there instead of the scene's own start, so
    /// the restart key keeps it.
    pub start_at: Option<(SceneId, String)>,
    /// Bumped on every scene change (the renderer, replay buffer and skid marks follow).
    pub scene_gen: u32,
    pub cones: Vec<Cone>,
    /// Per cone: whether it is out. The lot's training cones always are; a challenge's
    /// (the loop's, the yard's) only from the start of its run until the run is left
    /// (`course_run`). A cone that is not out is neither stepped nor touched by the car.
    pub cones_out: Vec<bool>,
    /// The coast road's route hints: cones across the side roads' mouths while a timed
    /// run's clock is going (`course_run`, `road_course::mouths`), with their spots; they
    /// are hit as the lot's cones are. Empty otherwise.
    pub hint_cones: Vec<Cone>,
    hint_spots: Vec<[f64; 2]>,
    /// Bumped when the hint cones are put out or taken in (the view follows).
    pub hint_gen: u32,
    pub shaper: InputShaper,
    /// Controls sent to the physics in the last tick.
    pub controls: Controls,
    pending_up: u32,
    pending_down: u32,
    pending_neutral: bool,
    pub stats: ContactStats,
    /// Ticks simulated since start.
    pub ticks: u64,
    /// Number of times the car state went non-finite and was reset (should stay 0).
    pub nan_resets: u32,
    /// Physics faults (steps the car model refused, see `m7_physics::Fault`) since start:
    /// should stay 0. While `fault` is set the car is frozen at its last good state until
    /// it is reset (R, or back to the start).
    pub faults: u32,
    pub fault: Option<String>,
    contacts: Vec<ContactForce>,
    /// Car crush and guard-rail deflection (`contact::resolve`).
    pub contact_state: ContactState,
    cone_forces: Vec<(Vector3<f64>, Point3<f64>)>,
    /// Physics-time accumulator for the windowed app.
    accumulator: f64,
    /// Optional 100 Hz drive log (control channel); off unless enabled.
    pub log: Option<Box<crate::drivelog::DriveLog>>,
    /// Steering-wheel torque from the tie rods [Nm], low-passed at `FFB_CUTOFF_HZ` (force
    /// feedback source; positive pushes the steering towards the right).
    pub steer_torque: f64,
    /// Steering rate [lock fractions / s], low-passed the same way (FFB damping).
    pub steer_rate: f64,
    /// Count of teleports / resets (FFB fades out across them).
    pub resets: u32,
    /// Of those, the resets in place (the reset key, `reset_in_place`): the coast road's
    /// timed run goes on across one (`course_run`).
    pub resets_in_place: u32,
    /// A gearbox without synchromesh is shifted for the driver (double declutching and
    /// matching the revs, `m7_physics::driveline::CrashBox::assist`); off: the lever does
    /// only what the driver does with it. Kept across car and setup changes.
    pub shift_assist: bool,
    /// The parts each car keeps from one choice of it to the next (`cars::options::Holder::Kept`:
    /// the cup hatchback's tyres and engine). While a car that keeps parts is driven they
    /// follow what is fitted, however that changed (`apply_params`, `set_engine`), and a
    /// change is marked for saving (`cars::options::save_on_change`).
    pub kept: crate::cars::options::KeptParts,
}

/// Low-pass cutoff for the force-feedback signals [Hz].
pub const FFB_CUTOFF_HZ: f64 = 35.0;

/// Distance kept from an end barrier when the car is put back on the road [m].
const RESET_CLEAR: f64 = 8.0;

/// The names `--at` takes in scene `id` without building it (`--help`): the lot's named
/// start points, a road scene's places (read from its baked file, `scene::place_names`).
pub fn start_names(id: SceneId) -> Result<Vec<String>, String> {
    match id {
        SceneId::Lot => Ok(Layout::parking_lot()
            .starts
            .into_iter()
            .map(|s| s.0)
            .collect()),
        // (`--at X,Z` only, for now)
        SceneId::World => Ok(Vec::new()),
        _ => crate::scene::place_names(id).map(|names| {
            let mut v = crate::road_course::start_names(id.key());
            v.extend(names);
            v
        }),
    }
}

impl Sim {
    pub fn new() -> Sim {
        let layout = Layout::parking_lot();
        let terrain: Arc<dyn Terrain> = Arc::new(layout.terrain());
        let cones: Vec<Cone> = layout
            .cones
            .iter()
            .map(|&c| Cone::on_spot(c, terrain.as_ref()))
            .collect();
        let mut car = Car::new(CarKind::default().params());
        car.set_terrain(terrain.clone());
        let cones_out = (0..cones.len()).map(|i| i < layout.lot_cones).collect();
        let mut sim = Sim {
            car,
            kind: CarKind::default(),
            car_gen: 0,
            layout,
            terrain,
            scene: SceneId::Lot,
            road: None,
            world: None,
            world_hold: false,
            scene_gen: 0,
            cones_out,
            cones,
            hint_cones: Vec::new(),
            hint_spots: Vec::new(),
            hint_gen: 0,
            shaper: InputShaper::default(),
            controls: Controls::default(),
            pending_up: 0,
            pending_down: 0,
            pending_neutral: false,
            stats: ContactStats::default(),
            ticks: 0,
            nan_resets: 0,
            faults: 0,
            fault: None,
            contacts: Vec::new(),
            contact_state: ContactState::default(),
            cone_forces: Vec::new(),
            accumulator: 0.0,
            log: None,
            steer_torque: 0.0,
            steer_rate: 0.0,
            resets: 0,
            resets_in_place: 0,
            shift_assist: true,
            kept: Default::default(),
            start_at: None,
        };
        sim.reset_to_start();
        sim
    }

    pub fn queue_shift(&mut self, up: bool) {
        if up {
            self.pending_up += 1;
        } else {
            self.pending_down += 1;
        }
    }

    /// Whether a change of a gearbox without synchromesh is in progress.
    pub fn shift_busy(&self) -> bool {
        matches!(self.car.gearbox().phase, m7_physics::driveline::ShiftPhase::Dog { .. })
    }

    /// Neutral on the next tick; drops any shifts still queued.
    pub fn queue_neutral(&mut self) {
        self.pending_neutral = true;
        self.pending_up = 0;
        self.pending_down = 0;
    }

    /// Switch worlds. The car goes to the new scene's start; cones exist on the lot only.
    /// On error (road scene not baked) nothing changes.
    pub fn set_scene(&mut self, id: SceneId) -> Result<(), String> {
        match id {
            SceneId::Lot => {
                self.layout = Layout::parking_lot();
                self.terrain = Arc::new(self.layout.terrain());
                self.road = None;
                self.world = None;
            }
            SceneId::TusaCefalu | SceneId::TusaVillage | SceneId::Busa => {
                let road = crate::scene::road(id)?;
                self.layout = Layout::road_scene(&road);
                self.terrain = road.terrain.clone();
                self.road = Some(road);
                self.world = None;
            }
            SceneId::World => {
                let w = crate::world_store::world()?;
                self.layout = w.layout();
                self.terrain = w.terrain.clone();
                self.road = None;
                self.world = Some(w);
            }
        }
        self.scene = id;
        self.take_in_hint_cones();
        // New obstacles: no rail is bent yet.
        self.contact_state = ContactState::default();
        self.scene_gen = self.scene_gen.wrapping_add(1);
        self.car.set_terrain(self.terrain.clone());
        self.reset_cones();
        self.reset_to_start();
        Ok(())
    }

    /// Switch cars: a new car model of that kind on its default setup, at the current
    /// scene's start (cones back, rails stay bent). Nothing happens for the same kind.
    /// (Runs and tests that build a car to start from; the player's car change is
    /// `change_car_in_place`.)
    pub fn set_car(&mut self, kind: CarKind) {
        if !self.rebuild_car(kind) {
            return;
        }
        self.reset_cones();
        self.reset_to_start();
    }

    /// The player's car change (O, the drawer's Car row, the touch menu): a new car model
    /// of that kind on its default setup where the old one stands, with its heading,
    /// stopped and put down on the ground there (`teleport_level` on the level the old
    /// car was on: a bridge deck, a tunnel floor; the road scenes' and the places' reset
    /// lift). The chassis origin is mid-wheelbase on every car, so the new car is centred
    /// on the old one's footprint. Cones and rails stay as they are. Nothing happens for
    /// the same kind.
    pub fn change_car_in_place(&mut self, kind: CarKind) {
        let pose = self.car.chassis_pose();
        let fwd = pose.rotation * Vector3::x();
        let yaw = (-fwd.z).atan2(fwd.x);
        let (p, level) = ([pose.translation.x, pose.translation.z], pose.translation.y);
        if self.rebuild_car(kind) {
            self.teleport_level(p, yaw, level);
        }
    }

    /// A new car model of `kind` in place of this one (at its rest pose, not yet put
    /// anywhere). False, and nothing changed, for the same kind.
    fn rebuild_car(&mut self, kind: CarKind) -> bool {
        if kind == self.kind {
            return false;
        }
        // (A car that keeps parts from one choice to the next comes with them.)
        let mut p = crate::cars::options::kept_params(kind, self);
        if let Some(cb) = &mut p.driveline.crash_box {
            cb.assist = self.shift_assist;
        }
        let mut car = Car::new(p);
        car.set_terrain(self.terrain.clone());
        self.car = car;
        self.kind = kind;
        self.car_gen = self.car_gen.wrapping_add(1);
        self.contacts.clear();
        true
    }

    /// Swap the engine by code (one of the car's, `cars::CarKind::engines`); a car that
    /// keeps its engine keeps this one.
    pub fn set_engine(&mut self, code: &str) -> Result<(), String> {
        let e = self.kind.engine(code)?;
        self.car.set_engine(e);
        self.follow_kept();
        Ok(())
    }

    /// While a car that keeps parts is driven: they follow what is fitted now
    /// (`cars::options::follow`).
    fn follow_kept(&mut self) {
        crate::cars::options::follow(self);
    }

    /// Move the 4x4 lever (a car without a transfer ignores it). Returns whether the
    /// rear drive is now engaged.
    pub fn toggle_transfer(&mut self) -> bool {
        if self.car.params().drive.transfer.is_some() {
            let on = !self.car.transfer_engaged();
            self.car.set_transfer(on);
        }
        self.car.transfer_engaged()
    }

    /// Whether the scene is the parking lot (with its places: the training area, the Scrub
    /// Loop, the Test Yard). Not the same as having no road scene: the world scene has none
    /// either.
    pub fn in_lot(&self) -> bool {
        self.scene == SceneId::Lot
    }

    /// Back to the start: this run's chosen start when there is one for this scene
    /// (`set_start`), else the scene's own.
    pub fn reset_to_start(&mut self) {
        if let Some((scene, at)) = self.start_at.clone() {
            if scene == self.scene && self.place(&at).is_ok() {
                return;
            }
        }
        let (p, yaw) = self.layout.spawn;
        self.teleport(p, yaw);
    }

    /// Put the car at `at` (`place`) and keep it as this run's start in this scene: the
    /// restart key, a return to this scene and `set_car` bring the car back to it (the
    /// player's car change keeps the car where it is).
    pub fn set_start(&mut self, at: &str) -> Result<String, String> {
        let what = self.place(at)?;
        self.start_at = Some((self.scene, at.to_string()));
        Ok(what)
    }

    /// `--at`: put the car at `X,Z[,YAW_DEG][,free]` (on a road scene on the nearest
    /// right-hand lane facing the way of travel closest to YAW_DEG, unless `,free`), at a
    /// station of the route or a place on a road scene (`place_at`), or at one of the
    /// scene's named start points (`Layout::starts`). Returns what was done, or why not
    /// with the names this scene knows.
    pub fn place(&mut self, at: &str) -> Result<String, String> {
        if let Some(c) = crate::cli::at_coords(at) {
            let (x, z, yaw_deg, free) = c?;
            let yaw = yaw_deg.to_radians();
            match (free, self.road_reset_point([x, z], yaw)) {
                (false, Some((p, y, level))) => self.teleport_level(p, y, level),
                _ => self.teleport([x, z], yaw),
            }
            return Ok(format!("at {x:.0}, {z:.0}"));
        }
        let norm = |n: &str| n.trim().to_lowercase().replace(['-', '_'], " ");
        if let Some((name, p, yaw)) = self
            .layout
            .starts
            .iter()
            .find(|(n, _, _)| norm(n) == norm(at))
            .cloned()
        {
            self.teleport(p, yaw);
            return Ok(name);
        }
        if let Some(road) = self.road.clone() {
            // The coast road's timed run: its start (`--at lampare`).
            if crate::road_course::start_names(&road.scene.name)
                .iter()
                .any(|n| norm(n) == norm(at))
            {
                let r = crate::road_course::resolve(&road.scene, &road.terrain)?;
                let (p, yaw, level) = crate::road_course::home(&road.terrain, &r);
                self.teleport_level(p, yaw, level);
                return Ok(format!("the timed run's start, {}", r.start.name));
            }
            return self.place_at(at);
        }
        let names = self.start_names();
        Err(format!(
            "no start point '{at}' in the {}; {}",
            self.scene.label(),
            if names.is_empty() {
                "it has no named ones: give X,Z[,YAW_DEG] in metres".to_string()
            } else {
                format!("known: {}; or X,Z[,YAW_DEG] in metres", names.join(", "))
            }
        ))
    }

    /// The names `--at` takes in this scene: its named start points and, on a road scene,
    /// its places.
    pub fn start_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.layout.starts.iter().map(|s| s.0.clone()).collect();
        if let Some(r) = &self.road {
            v.extend(crate::road_course::start_names(&r.scene.name));
            v.extend(r.scene.places.iter().map(|p| p.name.clone()));
        }
        v
    }

    /// Put the car back on its wheels where it is, same heading, stopped. On a road scene:
    /// at the nearest road point instead, in the right-hand lane for the direction the car
    /// was facing (on that road's own level: a bridge deck, a tunnel floor).
    pub fn reset_in_place(&mut self) {
        let pose = self.car.chassis_pose();
        let fwd = pose.rotation * Vector3::x();
        let yaw = (-fwd.z).atan2(fwd.x);
        let p = [pose.translation.x, pose.translation.z];
        match self.road_reset_point(p, yaw) {
            Some((q, y, level)) => self.teleport_level(q, y, level),
            None => self.teleport(p, yaw),
        }
        self.resets_in_place = self.resets_in_place.wrapping_add(1);
    }

    /// Nearest right-hand lane point, heading and the height of that road's own level there
    /// on the road scene (None on the lot).
    pub fn road_reset_point(&self, p: [f64; 2], yaw: f64) -> Option<([f64; 2], f64, f64)> {
        let road = self.road.as_ref()?;
        let t = &road.terrain;
        let (ri, s, _, ryaw) = t.nearest_section(p[0], p[1])?;
        // Same way as the road or against it?
        let along = (yaw - ryaw).cos() >= 0.0;
        // Keep clear of the end barriers: a car put down at the barrier would start inside it.
        let ss = t.samples(ri);
        let closed = m7_scene::format::flags::CLOSED;
        let lo = ss.iter().find(|q| q.flags & closed == 0).map_or(s, |q| q.s);
        let hi = ss
            .iter()
            .rev()
            .find(|q| q.flags & closed == 0)
            .map_or(s, |q| q.s);
        let s = if hi - lo > 2.0 * RESET_CLEAR {
            s.clamp(lo + RESET_CLEAR, hi - RESET_CLEAR)
        } else {
            s
        };
        let smp = &ss[(s.round().max(0.0) as usize).min(ss.len() - 1)];
        // A narrow street has room for one car only: its middle.
        // (offset to the right of the road's direction; the middle of the asphalt).
        let mid = 0.5 * (smp.hw[1] - smp.hw[0]);
        let total = smp.hw[0] + smp.hw[1];
        let d = if ri == 0 || smp.kerb == [0.0; 2] && smp.hw[0] == smp.hw[1] {
            if along {
                crate::scene::lane_offset(smp)
            } else {
                -m7_scene::bake::lane_offset_left(smp)
            }
        } else {
            mid + if total < 5.2 {
                0.0
            } else if along {
                (0.25 * total).min(1.3)
            } else {
                -(0.25 * total).min(1.3)
            }
        };
        let (q, ry, level) = t.road_point(ri, s, d);
        Some((q, if along { ry } else { ry + std::f64::consts::PI }, level))
    }

    /// On a road scene: put the car on the route (road 0) at a station [m] or at the route
    /// On a road scene: where the car is along road 0 and what lies ahead in the direction
    /// it faces: "km 12.3 | 8.6 km to Cefalù | next Finale 1.2 km". The far end is the
    /// last town (else any place) along the route that way.
    pub fn route_readout(&self) -> Option<String> {
        let road = self.road.as_ref()?;
        let t = &road.terrain;
        let cg = self.car.cg_position();
        let (s, _, ryaw) = t.nearest_on(0, cg.x, cg.z)?;
        let f = self.car.chassis_pose().rotation * m7_physics::nalgebra::Vector3::x();
        let yaw = (-f.z).atan2(f.x);
        let dir = if (yaw - ryaw).cos() >= 0.0 { 1.0 } else { -1.0 };
        let mut out = format!("km {:.1}", s / 1000.0);
        // Off the route on a named street of a village: its name first.
        if let Some((ri, _, d, _)) = t.nearest_section(cg.x, cg.z) {
            let r = &road.scene.roads[ri];
            if ri != 0
                && r.kind == m7_scene::format::RoadKind::Street
                && d.abs() < 8.0
                && !r.name.is_empty()
                && !r.name.ends_with(" street")
            {
                out = format!("{} | {out}", r.name);
            }
        }
        let places = &road.scene.places;
        let ahead = |p: &&m7_scene::format::Place| (p.s - s) * dir > 30.0;
        let towns = places.iter().filter(|p| p.kind == "town").filter(ahead);
        let end = towns
            .max_by(|a, b| (a.s * dir).total_cmp(&(b.s * dir)))
            .or_else(|| {
                places
                    .iter()
                    .filter(ahead)
                    .max_by(|a, b| (a.s * dir).total_cmp(&(b.s * dir)))
            });
        if let Some(e) = end {
            out += &format!(" | {:.1} km to {}", (e.s - s).abs() / 1000.0, e.name);
        }
        if let Some(n) = places
            .iter()
            .filter(ahead)
            .min_by(|a, b| (a.s - s).abs().total_cmp(&(b.s - s).abs()))
        {
            if end.is_none_or(|e| e.name != n.name) {
                out += &format!(" | next {} {:.1} km", n.name, (n.s - s).abs() / 1000.0);
            }
        }
        Some(out)
    }

    /// point nearest a named place (case-insensitive prefix; - and _ read as spaces), right-hand lane, facing west
    /// (decreasing station). Returns what was done.
    pub fn place_at(&mut self, what: &str) -> Result<String, String> {
        let road = self.road.clone().ok_or("not on a road scene")?;
        let t = &road.terrain;
        let want = what.trim();
        let (s, label) = match want.parse::<f64>() {
            Ok(s) if s.is_finite() => (s, format!("station {s:.0} m")),
            _ => {
                // "castel-di-tusa" and "castel_di_tusa" name the same place as "Castel di Tusa"
                let norm = |n: &str| n.to_lowercase().replace(['-', '_'], " ");
                let low = norm(want);
                let p = road
                    .scene
                    .places
                    .iter()
                    .find(|p| norm(&p.name) == low)
                    .or_else(|| {
                        road.scene
                            .places
                            .iter()
                            .find(|p| norm(&p.name).starts_with(&low))
                    })
                    .ok_or_else(|| {
                        format!(
                            "no place '{want}' on this road (known: {})",
                            road.scene
                                .places
                                .iter()
                                .map(|p| p.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    })?;
                // A place with its own start pose (off road 0: the camping's lane).
                if let Some([x, z, yaw]) = p.start {
                    let label = format!("{} (at {x:.0}, {z:.0})", p.name);
                    self.teleport([x, z], yaw);
                    return Ok(label);
                }
                (p.s, format!("{} (station {:.0} m)", p.name, p.s))
            }
        };
        let ss = t.samples(0);
        let closed = m7_scene::format::flags::CLOSED;
        let lo = ss
            .iter()
            .find(|q| q.flags & closed == 0)
            .map_or(0.0, |q| q.s);
        let hi = ss
            .iter()
            .rev()
            .find(|q| q.flags & closed == 0)
            .map_or(0.0, |q| q.s);
        let s = s.clamp(lo + RESET_CLEAR, hi - RESET_CLEAR);
        let smp = &ss[(s.round().max(0.0) as usize).min(ss.len() - 1)];
        let d = -m7_scene::bake::lane_offset_left(smp);
        let (q, ry, level) = t.road_point(0, s, d);
        self.teleport_level(q, ry + std::f64::consts::PI, level);
        Ok(format!("{label}, facing west"))
    }

    /// Place the car at (x, z) facing `yaw`, stopped. On a road scene it goes onto the level
    /// of the nearest road when it is on or next to that road's formation (the floor in a
    /// tunnel, not the hill above it), else onto the top level.
    pub fn teleport(&mut self, p: [f64; 2], yaw: f64) {
        let level = self
            .road
            .as_ref()
            .and_then(|r| {
                let t = &r.terrain;
                let (ri, s, d, _) = t.nearest_section(p[0], p[1])?;
                let smp =
                    &t.samples(ri)[(s.round().max(0.0) as usize).min(t.samples(ri).len() - 1)];
                let edge = if d < 0.0 { smp.hw[0] } else { smp.hw[1] } + smp.verge;
                (d.abs() <= edge + 2.0).then(|| t.design_y(ri, s, d.clamp(-edge, edge)))
            })
            .unwrap_or(f64::INFINITY);
        self.teleport_level(p, yaw, level);
    }

    /// `teleport` onto the terrain level nearest `level` (world Y).
    pub fn teleport_level(&mut self, p: [f64; 2], yaw: f64, level: f64) {
        // Road scenes are not flat: drop the car from a little higher so no wheel starts
        // below a sloping surface.
        // In a place outside the lot (the training area, the Scrub Loop, the Test Yard):
        // high enough that no wheel starts below a slope or a hump (the highest ground in
        // a square of 2.6 m half side, past the cars' half wheelbase and half track).
        let lift = if self.road.is_some() || self.world.is_some() {
            0.12
        } else if let Some(area) = crate::training::place_at(p[0], p[1]) {
            let h0 = area.height(p[0], p[1]);
            let top = area.highest_near(p[0], p[1], 2.6);
            if top > h0 {
                top - h0 + 0.05
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.car
            .reset_near(Vector3::new(p[0], lift, p[1]), yaw, level);
        // A fresh car: no crush (bent rails stay bent), no fault.
        self.contact_state.reset_car();
        self.fault = None;
        self.shaper.reset();
        self.pending_up = 0;
        self.pending_down = 0;
        self.pending_neutral = false;
        self.controls = Controls::default();
        self.steer_torque = 0.0;
        self.steer_rate = 0.0;
        self.resets = self.resets.wrapping_add(1);
    }

    /// Replace the car parameters (setup change). The one place that depends on how the
    /// physics crate swaps parameters. Returns whether the car kept its motion. On error the
    /// car is unchanged.
    pub fn apply_params(&mut self, p: CarParams) -> Result<bool, String> {
        // In-place swap in the physics: the motion state carries over (geometry changes
        // rebuild the model, a brief hitch). On error the car is unchanged.
        let mut p = p;
        // (The shift assist is the driver's option, not part of a setup.)
        if let Some(cb) = &mut p.driveline.crash_box {
            cb.assist = self.shift_assist;
        }
        self.car.apply_params(p)?;
        self.follow_kept();
        Ok(true)
    }

    /// Turn the shift assist of a gearbox without synchromesh on or off (a car with
    /// synchromesh keeps the choice for the next one). A change in progress is finished
    /// as it began.
    pub fn set_shift_assist(&mut self, on: bool) {
        self.shift_assist = on;
        if self.car.params().driveline.crash_box.is_some() {
            let p = self.car.params().clone();
            let _ = self.apply_params(p);
        }
    }

    /// Put out the route hints' cones, upright on their spots (`hint_cones`).
    pub fn put_out_hint_cones(&mut self, spots: &[[f64; 2]]) {
        self.hint_spots = spots.to_vec();
        self.hint_cones = spots
            .iter()
            .map(|c| Cone::on_road(*c, self.terrain.height(c[0], c[1])))
            .collect();
        self.hint_gen = self.hint_gen.wrapping_add(1);
    }

    /// Take the route hints' cones in (none out: nothing happens).
    pub fn take_in_hint_cones(&mut self) {
        if !self.hint_cones.is_empty() {
            self.hint_cones.clear();
            self.hint_spots.clear();
            self.hint_gen = self.hint_gen.wrapping_add(1);
        }
    }

    /// Put all cones back where they started (which of them are out stays as it is; in
    /// a new scene only the lot's are).
    pub fn reset_cones(&mut self) {
        self.cones = self
            .layout
            .cones
            .iter()
            .map(|&c| Cone::on_spot(c, self.terrain.as_ref()))
            .collect();
        let lot = self.layout.lot_cones;
        if self.cones_out.len() != self.cones.len() {
            self.cones_out = (0..self.cones.len()).map(|i| i < lot).collect();
        }
    }

    /// Brings the cones `range` (of the layout's list) out, each fresh on its spot, or
    /// takes them away as they lie (not stepped, not touched; `reset_cones_in` puts
    /// them back).
    pub fn set_cones_out(&mut self, range: std::ops::Range<usize>, out: bool) {
        for i in range {
            let (Some(&c), Some(flag)) = (self.layout.cones.get(i), self.cones_out.get_mut(i))
            else {
                continue;
            };
            *flag = out;
            if let (true, Some(cone)) = (out, self.cones.get_mut(i)) {
                *cone = Cone::on_spot(c, self.terrain.as_ref());
            }
        }
    }

    /// Stands the cones `range` (of the layout's list) up on their spots again, except
    /// those within `keep` [m] of `near` (x, z): a cone under or beside the car stays.
    pub fn reset_cones_in(&mut self, range: std::ops::Range<usize>, near: [f64; 2], keep: f64) {
        for i in range {
            let (Some(&c), Some(cone)) = (self.layout.cones.get(i), self.cones.get(i)) else {
                continue;
            };
            let close = |p: [f64; 2]| (p[0] - near[0]).hypot(p[1] - near[1]) < keep;
            if close(c) || close([cone.x.x, cone.x.z]) {
                continue;
            }
            self.cones[i] = Cone::on_spot(c, self.terrain.as_ref());
        }
    }

    pub fn car_is_finite(&self) -> bool {
        self.car.state().iter().all(|v| v.is_finite())
    }

    /// The contacts applied in the last tick.
    pub fn contacts_debug(&self) -> &[ContactForce] {
        &self.contacts
    }

    /// The on-screen message while the car is frozen by a physics fault.
    pub fn fault_message(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    /// A step the physics refused (or a non-finite state): the car stays frozen at its
    /// last good state; the message goes on screen and the state to stderr once, with
    /// enough to set the situation up again.
    fn on_fault(&mut self, why: String) {
        self.faults += 1;
        // (The HUD adds the reset key as bound now.)
        self.fault = Some(format!("physics fault ({why})"));
        let pose = self.car.chassis_pose();
        let q = pose.rotation.quaternion();
        let v = self.car.velocity();
        let w = self.car.angular_velocity();
        let cg = self.car.cg_position();
        let mut msg = format!(
            "PHYSICS FAULT at tick {} (car time {:.3} s): {why}\n  scene {:?} road position {:?}\n  CG {:.4} {:.4} {:.4}  chassis origin {:.4} {:.4} {:.4}\n  orientation (w, i, j, k) {:.6} {:.6} {:.6} {:.6}  up {:?}\n  velocity (world) {:.4} {:.4} {:.4} m/s  angular velocity (chassis) {:.4} {:.4} {:.4} rad/s\n  gear {}  wheel travel {:?}\n  contacts last tick: {} totalling {:.1} kN",
            self.ticks, self.car.time(), self.scene, self.road_position(), cg.x, cg.y, cg.z, pose.translation.x, pose.translation.y, pose.translation.z,
            q.w, q.i, q.j, q.k, (pose.rotation * Vector3::y()).as_slice(), v.x, v.y, v.z, w.x, w.y, w.z, self.car.gear(),
            self.car.telemetry().wheels.map(|t| t.travel), self.contacts.len(), self.stats.force / 1e3
        );
        for c in &self.contacts {
            msg += &format!("\n    at {:.3} {:.3} {:.3} force {:.1} {:.1} {:.1} kN depth {:.3} crush {:.3} deflection {:.3}", c.point.x, c.point.y, c.point.z, c.force.x / 1e3, c.force.y / 1e3, c.force.z / 1e3, c.depth, c.crush, c.deflection);
        }
        msg += &format!(
            "\n  crush per piece (front, rear, right, left, top, bottom) {:?}",
            self.contact_state.crush
        );
        eprintln!("{msg}");
    }

    /// Advance one fixed tick. Frozen (nothing moves) while a physics fault stands.
    pub fn tick(&mut self, raw: &RawInput) {
        if self.fault.is_some() {
            self.stats.active = 0;
            self.stats.force = 0.0;
            return;
        }
        let t = self.car.telemetry();
        // The traction aid watches the spin of the wheels of the car's own axle
        // (`cars::CarDef::traction_axle`).
        let driven = self.kind.def().traction_axle.wheels();
        let rear_slip = driven.map(|i| t.wheels[i].kappa).fold(f64::NEG_INFINITY, f64::max);
        let rear_alpha = 0.5 * (t.wheels[2].alpha + t.wheels[3].alpha);
        self.shaper.front_alpha = 0.5 * (t.wheels[0].alpha + t.wheels[1].alpha);
        self.shaper.full_lock_deg = self.car.info().full_lock_deg.abs();
        self.shaper.wheel_turn_deg = self.kind.wheel_turn_deg(self.car.params());
        self.shaper.wheelbase = self.car.params().wheelbase;
        self.shaper.slip_rate = InputShaper::slip_rate_of(t.yaw_rate, t.lat_g, t.speed);
        let mut c = self.shaper.update(raw, t.speed, rear_slip, rear_alpha, DT);
        if self.pending_neutral {
            self.pending_neutral = false;
            self.car.shift_neutral();
        }
        // A gearbox without synchromesh makes one change at a time: the lever is busy until
        // it is done (a second press would start it again from the beginning).
        if self.shift_busy() {
            self.pending_up = 0;
            self.pending_down = 0;
        }
        // Edge-triggered shifts: true for exactly one physics call each.
        if self.pending_up > 0 {
            c.shift_up = true;
            self.pending_up -= 1;
        } else if self.pending_down > 0 {
            c.shift_down = true;
            self.pending_down -= 1;
        }

        // (The outline for the parameters fitted: the cup hatchback's follows its tyres.)
        let shape = (self.kind.def().shape)(self.car.params());
        let kin = CarKin::with_shape(&self.car, shape);

        // Static world contacts.
        resolve(
            &kin,
            &self.layout,
            &mut self.contact_state,
            &mut self.contacts,
        );
        let mut total = Vector3::zeros();
        for cf in &self.contacts {
            self.car.add_external_force(cf.force, cf.point);
            total += cf.force;
            self.stats.peak_depth = self.stats.peak_depth.max(cf.depth);
            self.stats.peak_crush = self.stats.peak_crush.max(cf.crush);
            self.stats.peak_deflection = self.stats.peak_deflection.max(cf.deflection);
        }
        self.stats.active = self.contacts.len();
        let mut faces: Vec<(u8, u8)> = self.contacts.iter().map(|c| (c.piece, c.face)).collect();
        faces.sort_unstable();
        faces.dedup();
        self.stats.force_bound = faces
            .iter()
            .map(|&(p, f)| crate::contact::face_force_bound(p as usize, f as usize))
            .sum();
        self.stats.force = total.norm();
        self.stats.peak_force = self.stats.peak_force.max(self.stats.force);
        self.stats.frame_peak = self.stats.frame_peak.max(self.stats.force);

        // Cones (they also push back on the car).
        self.cone_forces.clear();
        for (cone, out) in self.cones.iter_mut().zip(&self.cones_out) {
            if *out {
                cone.step(DT, &kin, self.terrain.as_ref(), &mut self.cone_forces);
            }
        }
        // (The route hints are out while they exist.)
        for cone in &mut self.hint_cones {
            cone.step(DT, &kin, self.terrain.as_ref(), &mut self.cone_forces);
        }
        for (f, p) in &self.cone_forces {
            self.car.add_external_force(*f, *p);
        }

        self.car.step(DT, &c);
        let k = 1.0 - (-2.0 * std::f64::consts::PI * FFB_CUTOFF_HZ * DT).exp();
        let rate = (c.steer - self.controls.steer) / DT;
        self.steer_rate += (rate - self.steer_rate) * k;
        self.steer_torque += (self.car.telemetry().rack_torque - self.steer_torque) * k;
        self.controls = c;
        self.ticks += 1;
        if self.log.is_some() && self.ticks % 10 == 0 {
            let sample = self.sample(raw);
            if let Some(log) = self.log.as_mut() {
                log.push(sample);
            }
        }

        if let Some(f) = self.car.fault() {
            self.on_fault(f.to_string());
        } else if !self.car_is_finite() {
            // The physics refuses non-finite steps, so this should never happen; keep the
            // app alive and count it (the self-test fails on it).
            self.nan_resets += 1;
            self.reset_to_start();
            self.on_fault("non-finite state; car put back at the start".into());
        }
        for (i, cone) in self.cones.iter_mut().enumerate() {
            if !cone.is_finite() {
                *cone = Cone::on_spot(self.layout.cones[i], self.terrain.as_ref());
            }
        }
        for (cone, c) in self.hint_cones.iter_mut().zip(&self.hint_spots) {
            if !cone.is_finite() {
                *cone = Cone::on_road(*c, self.terrain.height(c[0], c[1]));
            }
        }
    }

    /// One drive-log sample of the current state (channel order: `drivelog::CHANNELS`).
    pub fn sample(&self, raw: &RawInput) -> crate::drivelog::Sample {
        let t = self.car.telemetry();
        let c = &self.controls;
        let pose = self.car.chassis_pose();
        let v = pose.rotation.inverse() * self.car.velocity();
        let speed = (v.x * v.x + v.z * v.z).sqrt();
        let beta = if speed > 1.0 {
            let b = v.z.atan2(v.x.abs()).to_degrees();
            if v.x < 0.0 {
                (180.0 - b.abs()) * b.signum()
            } else {
                b
            }
        } else {
            0.0
        };
        let w = &t.wheels;
        let d = f64::to_degrees;
        let road = self.road_position();
        let vals: [f64; crate::drivelog::NCH] = [
            self.ticks as f64 * DT,
            t.speed * 3.6,
            t.gear as f64,
            t.rpm,
            c.throttle,
            c.brake,
            c.steer,
            c.handbrake,
            raw.throttle,
            raw.steer,
            t.lat_g,
            t.long_g,
            d(t.yaw_rate),
            beta,
            w[0].fz,
            w[1].fz,
            w[2].fz,
            w[3].fz,
            w[0].kappa,
            w[1].kappa,
            w[2].kappa,
            w[3].kappa,
            d(w[0].alpha),
            d(w[1].alpha),
            d(w[2].alpha),
            d(w[3].alpha),
            w[0].sliding,
            w[1].sliding,
            w[2].sliding,
            w[3].sliding,
            d(w[0].camber),
            d(w[1].camber),
            d(w[2].camber),
            d(w[3].camber),
            t.frame_twist_deg,
            t.lsd_torque,
            pose.translation.x,
            pose.translation.z,
            pose.translation.y,
            road.map_or(f64::NAN, |r| r.0 as f64),
            road.map_or(f64::NAN, |r| r.1),
            road.map_or(f64::NAN, |r| r.2),
            self.stats.force,
        ];
        vals.map(|x| x as f32)
    }

    /// Where the CG is on the road scene: (road, station s [m], lateral offset d from the
    /// centre line [m], positive to the right looking along s). None on the lot.
    pub fn road_position(&self) -> Option<(usize, f64, f64)> {
        let p = self.car.cg_position();
        let (ri, s, d, _) = self.road.as_ref()?.terrain.nearest_section(p.x, p.z)?;
        Some((ri, s, d))
    }

    /// Advance by real elapsed time `dt` using the accumulator. Returns ticks run.
    /// Physics time not yet stepped [s] (`advance`).
    pub fn accumulator(&self) -> f64 {
        self.accumulator
    }

    pub fn advance(&mut self, dt: f64, raw: &RawInput) -> u32 {
        self.stats.frame_peak = 0.0;
        // The world scene: its tiles come and go round the car; the simulation holds while
        // the ground round the car is not read yet (time stops; nothing is lost).
        if let Some(w) = self.world.clone() {
            let p = self.car.cg_position();
            w.pump([p.x, p.z], &mut self.layout);
            let ready = w.ready_near([p.x, p.z]);
            if ready != !self.world_hold {
                bevy::log::info!("world: {}", if ready { "the ground is there, driving on" } else { "holding: the ground round the car is not read yet" });
            }
            self.world_hold = !ready;
            if !ready {
                self.accumulator = 0.0;
                return 0;
            }
        }
        self.accumulator += dt.min(MAX_CATCH_UP);
        let mut n = 0;
        while self.accumulator >= DT {
            self.tick(raw);
            self.accumulator -= DT;
            n += 1;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A knocked cone keeps to its own place: a yard cone is not thrown back to the lot's
    /// walls (the owner's "cones fly away!"). (The Scrub Loop has no cones.)
    #[test]
    fn knocked_cones_stay_in_their_place() {
        let sim = Sim::new();
        let kin = crate::contact::CarKin::of(&sim.car); // the car in the lot, far from these cones
        for (what, i) in [("lot", 0), ("yard", sim.layout.lot_cones)] {
            let spot = sim.layout.cones[i];
            let mut c = sim.cones[i].clone();
            c.asleep = false;
            c.v.x = 1.0;
            c.v.z = 1.0;
            let mut f = Vec::new();
            for _ in 0..1000 {
                c.step(DT, &kin, sim.terrain.as_ref(), &mut f);
            }
            let d = (c.x.x - spot[0]).hypot(c.x.z - spot[1]);
            assert!(d < 2.0, "{what} cone {i} ended {d:.1} m from its spot");
        }
    }

    /// A yard or loop cone thrown hard at its own place's edge bounces off it and stays
    /// inside the place (`layout::place_bounds`), not in the neighbouring one.
    #[test]
    fn cones_thrown_at_their_place_edge_stay_inside() {
        let sim = Sim::new();
        // The car in the lot, far away; each cone just inside an edge, going towards it.
        let kin = crate::contact::CarKin::of(&sim.car);
        for (what, at, v) in [
            ("yard east", [100.3, 150.0], [6.0, 0.0]),
            ("yard south", [0.0, 60.9], [0.0, -6.0]),
            ("loop west", [100.9, 0.0], [-6.0, 0.0]),
            ("loop north", [200.0, 149.7], [0.0, 6.0]),
        ] {
            let b = crate::layout::place_bounds(at);
            let mut c = Cone::on_spot(at, sim.terrain.as_ref());
            c.asleep = false;
            (c.v.x, c.v.z) = (v[0], v[1]);
            let mut f = Vec::new();
            for _ in 0..3000 {
                c.step(DT, &kin, sim.terrain.as_ref(), &mut f);
                assert!(
                    c.x.x >= b[0] && c.x.x <= b[1] && c.x.z >= b[2] && c.x.z <= b[3],
                    "{what} cone left its place: at ({:.2}, {:.2}), place {b:?}",
                    c.x.x,
                    c.x.z
                );
                assert_eq!(crate::layout::place_bounds([c.x.x, c.x.z]), b, "{what}");
            }
            assert!(c.is_finite());
        }
    }

    /// What one square hit does, for `cone_hit_square_figures`.
    struct ConeHit {
        /// The car's speed at the first contact [m/s].
        v_car: f64,
        /// The cone's peak horizontal speed after it [m/s].
        v_peak: f64,
        /// The peak height of the cone's lowest point above the ground [m].
        h_peak: f64,
        /// Its peak spin [rad/s].
        w_peak: f64,
        /// How far from its spot it came to rest [m].
        rest: f64,
        /// The most the car's vertical speed [m/s] and yaw rate [rad/s] differ from the same
        /// run without the cone, and the largest force the cone put on it [N].
        car_vy: f64,
        car_yaw: f64,
        car_force: f64,
        /// The cone's peak speed across the car's way (in the car's frame) [m/s].
        v_side: f64,
        /// The furthest the cone's base centre came behind the car's nose while within
        /// the car's width (in its frame) [m]: past its own base radius, it went into the
        /// outline.
        into: f64,
        /// Where it came to rest against the car stopped: ahead of the nose (`> 0`),
        /// beside or behind it (in its frame, x from the nose) [m]; and off its centre
        /// line [m].
        rest_ahead: f64,
        rest_side: f64,
        /// The most the cone sat inside the car's outline beyond what its wall can fold
        /// there [m] (`Cone::overlap_past_fold`).
        past_fold: f64,
    }

    /// The car (clutch in, coasting) hits the yard's first slalom cone square at
    /// `kmh`, then brakes hard 0.3 s after the first contact.
    fn cone_hit(kind: CarKind, kmh: f64) -> ConeHit {
        // The same run twice, with the cones and without: what the car does differently is
        // the cone's doing.
        let start = |cones: bool| {
            let mut sim = Sim::new();
            sim.set_car(kind);
            // (The yard's cones out, as with its run started: `course_run`.)
            sim.set_cones_out(sim.layout.lot_cones..sim.cones.len(), true);
            let spot = sim.layout.cones[sim.layout.lot_cones]; // the slalom's first
            if !cones {
                sim.cones.clear();
            }
            let south = crate::test_yard::yaw_of(0.0, 1.0);
            sim.teleport([spot[0], spot[1] - 8.0], south);
            sim.car
                .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
            (sim, spot)
        };
        let ((mut sim, spot), (mut twin, _)) = (start(true), start(false));
        let i = sim.layout.lot_cones;
        let mut h = ConeHit {
            v_car: 0.0,
            v_peak: 0.0,
            h_peak: 0.0,
            w_peak: 0.0,
            rest: 0.0,
            car_vy: 0.0,
            car_yaw: 0.0,
            car_force: 0.0,
            v_side: 0.0,
            into: f64::NEG_INFINITY,
            rest_ahead: 0.0,
            rest_side: 0.0,
            past_fold: 0.0,
        };
        // The car's frame: x forward from the nose (the outline's foremost face), z across.
        let shape = (kind.def().shape)(sim.car.params());
        let nose = shape.pieces.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        let half_w = shape
            .pieces
            .iter()
            .map(|p| p.2.abs().max(p.3.abs()))
            .fold(0.0, f64::max);
        let in_car = |sim: &Sim, c: &Cone| {
            let inv = sim.car.chassis_pose().inverse();
            let b = inv.transform_point(&Point3::from(c.base_position())).coords;
            let v = inv.rotation * c.v;
            (b.x - nose, b.z, v.z)
        };
        let mut hit_at = None;
        for k in 0..20_000 {
            let brake = matches!(hit_at, Some(t) if k > t + 300);
            let input = RawInput {
                clutch: 1.0,
                brake: if brake { 1.0 } else { 0.0 },
                ..Default::default()
            };
            sim.tick(&input);
            twin.tick(&input);
            let c = &sim.cones[i];
            if c.hit && hit_at.is_none() {
                hit_at = Some(k);
                h.v_car = sim.car.velocity().norm();
            }
            let (v, vt) = (sim.car.velocity(), twin.car.velocity());
            let (w, wt) = (sim.car.angular_velocity(), twin.car.angular_velocity());
            h.car_vy = h.car_vy.max((v.y - vt.y).abs());
            h.car_yaw = h.car_yaw.max((w.y - wt.y).abs());
            let f: Vector3<f64> = sim.cone_forces.iter().map(|x| x.0).sum();
            h.car_force = h.car_force.max(f.norm());
            if let (Some(t), true) = (hit_at, std::env::var("CONE_TRACE").is_ok()) {
                if k < t + 600 && (k - t) % 10 == 0 {
                    eprintln!(
                        "  t+{:3} ms touch {} v ({:5.2},{:5.2},{:5.2}) w {:5.1} y {:.2} low {:.2} car vy {:.2}",
                        k - t,
                        sim.cone_forces.len(),
                        c.v.x,
                        c.v.y,
                        c.v.z,
                        c.w.norm(),
                        c.x.y,
                        c.min_height(),
                        sim.car.velocity().y
                    );
                }
            }
            if hit_at.is_some() {
                let (ahead, side, v_side) = in_car(&sim, c);
                let kin = CarKin::with_shape(&sim.car, shape);
                h.past_fold = h.past_fold.max(c.overlap_past_fold(&kin));
                h.v_side = h.v_side.max(v_side.abs());
                if side.abs() < half_w {
                    h.into = h.into.max(-ahead);
                }
                h.v_peak = h.v_peak.max(c.v.x.hypot(c.v.z));
                h.h_peak = h.h_peak.max(c.min_height());
                h.w_peak = h.w_peak.max(c.w.norm());
                if c.asleep {
                    break;
                }
            }
        }
        assert!(
            hit_at.is_some(),
            "the car never touched the cone at {kmh} km/h"
        );
        let c = &sim.cones[i];
        h.rest = (c.x.x - spot[0]).hypot(c.x.z - spot[1]);
        (h.rest_ahead, h.rest_side, _) = in_car(&sim, c);
        h
    }

    /// The roadster hits a cone square at 20, 40, 60, 90 and 120 km/h: prints how fast, how
    /// high and how far the cone goes, whether it went into the car's outline, and what it
    /// does to the car (`cargo test --release -p m7-app cone_hit_square_figures -- --ignored
    /// --nocapture`; `CONE_TRACE=1` traces each hit, `CONE_CARS=1` runs every car).
    #[test]
    #[ignore]
    fn cone_hit_square_figures() {
        let kinds: Vec<CarKind> = match std::env::var("CONE_CARS") {
            Ok(_) => CarKind::ALL.to_vec(),
            Err(_) => vec![CarKind::default()],
        };
        for kind in kinds {
            for kmh in [20.0, 40.0, 60.0, 90.0, 120.0] {
                let h = cone_hit(kind, kmh);
                eprintln!(
                    "{kind:?} {kmh} km/h: car {:.1} km/h at contact, cone peak {:.2} x car speed, \
                 sideways {:.2} x, peak height {:.2} m, spin {:.0} rad/s, base centre at most \
                 {:.2} m behind the nose within the width, rest {:.1} m from its spot, \
                 {:.1} m ahead of the stopped nose, {:.1} m off its line, at most {:.2} m inside \
                 the car past its fold; the car's vertical speed \
                 {:.3} m/s and yaw rate {:.3} rad/s off the run without it, cone force {:.0} N",
                    h.v_car * 3.6,
                    h.v_peak / h.v_car,
                    h.v_side / h.v_car,
                    h.h_peak,
                    h.w_peak,
                    h.into,
                    h.rest,
                    h.rest_ahead,
                    h.rest_side,
                    h.past_fold,
                    h.car_vy,
                    h.car_yaw,
                    h.car_force,
                );
            }
        }
    }

    /// A square hit does not throw the cone up (the owner's "cones fly away!"). At 40 km/h the cone's lowest point stays
    /// under 0.2 m: to rise that far it would need sqrt(2 g h) = 2.0 m/s upwards, 18 % of
    /// the car's speed, where the bumper's push on the flank has no upward part (the flank
    /// normal presses the cone down by sin 18.8 deg = 0.32 of the push, friction up the
    /// flank, 0.28, almost cancels it: `cones` module doc) and a cone tipping over about its
    /// rim raises no point of it; 0.2 m is also about the front lower edges' height
    /// (`contact::CAR_PIECES`), so a cone under it has not flown over the bumper.
    #[test]
    fn a_square_hit_does_not_lift_the_cone() {
        for kind in [CarKind::Roadster, CarKind::CityCar] {
            let h = cone_hit(kind, 40.0);
            assert!(
                h.h_peak < 0.2,
                "{kind:?} at 40 km/h: the cone up {:.2} m",
                h.h_peak
            );
        }
    }

    /// The cost of one awake cone's step beside the car, touching it and not (`cargo test
    /// --release -p m7-app cone_step_cost -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn cone_step_cost() {
        let sim = Sim::new();
        let kin = crate::contact::CarKin::of(&sim.car);
        let p = sim.car.chassis_pose().translation.vector;
        let ahead = kin.to_world(1.85, 0.0, 0.0); // 0.13 m in front of the nose
        for (what, at) in [
            ("touching", [ahead.x, ahead.z]),
            ("beside, apart", [p.x + 2.0, p.z + 1.6]),
        ] {
            let c0 = Cone::on_spot(at, sim.terrain.as_ref());
            let mut f = Vec::new();
            let n = 200_000;
            let t = std::time::Instant::now();
            for _ in 0..n / 100 {
                let mut c = c0.clone();
                c.asleep = false;
                for _ in 0..100 {
                    f.clear();
                    c.step(DT, &kin, sim.terrain.as_ref(), &mut f);
                }
                std::hint::black_box(&c);
            }
            let ns = t.elapsed().as_secs_f64() / n as f64 * 1e9;
            eprintln!("cone step, {what}: {ns:.0} ns");
        }
    }

    /// Lot -> Tusa-Cefalù -> lot. Without the baked scene the switch must fail cleanly and leave
    /// the lot as it was.
    #[test]
    fn scene_switch_round_trip() {
        let mut sim = Sim::new();
        let cones = sim.cones.len();
        assert!(cones > 0);
        match sim.set_scene(SceneId::TusaCefalu) {
            Err(e) => {
                assert!(e.contains("not baked") || e.contains("m7scene"), "{e}");
                assert_eq!(sim.scene, SceneId::Lot);
                assert_eq!(sim.cones.len(), cones);
                eprintln!("tusa-cefalu scene not baked: switch test reduced to the error path");
            }
            Ok(()) => {
                assert_eq!(sim.scene, SceneId::TusaCefalu);
                assert!(sim.cones.is_empty(), "no cones on the road");
                assert!(!sim.layout.obstacles.is_empty(), "guard rails and barriers");
                // Drive off from the start: 3 s of throttle, the car stays finite and on
                // the asphalt of the main road.
                let raw = RawInput {
                    throttle: 0.6,
                    ..Default::default()
                };
                let t0 = std::time::Instant::now();
                for _ in 0..3000 {
                    sim.tick(&raw);
                }
                let road_rate = 3000.0 / t0.elapsed().as_secs_f64();
                assert!(sim.car_is_finite());
                assert_eq!(sim.nan_resets, 0);
                let p = sim.car.cg_position();
                let (surface, _) = sim
                    .road
                    .as_ref()
                    .unwrap()
                    .terrain
                    .surface_near(p.x, p.z, p.y);
                assert!(
                    matches!(
                        surface,
                        m7_scene::Surface::Asphalt | m7_scene::Surface::Paint
                    ),
                    "{surface:?} at {p:?}"
                );
                assert!(sim.car.telemetry().speed > 5.0);
                // Reset in place puts it back in a lane.
                sim.reset_in_place();
                assert!(sim.car_is_finite());
                sim.set_scene(SceneId::Lot).unwrap();
                assert_eq!(sim.cones.len(), cones);
                let t0 = std::time::Instant::now();
                for _ in 0..3000 {
                    sim.tick(&raw);
                }
                let lot_rate = 3000.0 / t0.elapsed().as_secs_f64();
                eprintln!("full sim ticks/s (car + contacts), first 3 s from the start: tusa-cefalu {road_rate:.0}, lot {lot_rate:.0}");
                assert_eq!(sim.layout.spawn, Layout::parking_lot().spawn);
            }
        }
    }

    /// The player's car change keeps the car where it stands, facing the same way, and
    /// puts it down clear of the ground: every wheel centre over the ground under it, no
    /// body contact point under it, and it settles without a jump. Checked in the lot, at
    /// every named start point outside it (the training area, the Scrub Loop, the Test
    /// Yard) and 6 m on into the piece there (on its slope, ramp, ruts or steps), with
    /// and without a chosen start (`--at`), for every car in turn; back to the start still goes to
    /// the start.
    #[test]
    fn a_car_change_keeps_the_car_in_place() {
        let mut spots: Vec<(String, [f64; 2], f64)> = vec![("lot".into(), [10.0, -20.0], 0.7)];
        let lot = Sim::new();
        for (n, p, yaw) in &lot.layout.starts {
            spots.push((n.clone(), *p, *yaw));
            let on = [p[0] + 6.0 * yaw.cos(), p[1] - 6.0 * yaw.sin()];
            spots.push((format!("{n} +6 m"), on, *yaw));
        }
        // (Held on the brake: a car put down on a slope stays there.)
        let hold = RawInput {
            brake: 1.0,
            direct_pedals: true,
            ..Default::default()
        };
        // (With and without the chosen start in their own threads: the runs are independent.)
        crate::par::par_map(&[None, Some("-60,12,90")], |&chosen| {
            let mut sim = Sim::new();
            if let Some(at) = chosen {
                sim.set_start(at).unwrap();
            }
            let start = pose(&sim);
            for (name, p, yaw) in &spots {
                sim.teleport(*p, *yaw);
                for _ in 0..100 {
                    sim.tick(&hold);
                }
                let was = pose(&sim);
                let kind = sim.kind.next();
                sim.change_car_in_place(kind);
                assert_eq!(sim.kind, kind);
                let now = pose(&sim);
                assert!(
                    (now.0 - was.0).hypot(now.1 - was.1) < 1e-9
                        && (now.2 - was.2).sin().abs() < 1e-3,
                    "{name}, {kind:?}: {now:?} vs {was:?}"
                );
                assert_clear(&sim, &format!("{name}, {kind:?}"));
                for _ in 0..200 {
                    sim.tick(&hold);
                }
                assert!(sim.car_is_finite(), "{name}, {kind:?}");
                assert!(sim.fault.is_none(), "{name}, {kind:?}: {:?}", sim.fault);
                assert!(
                    sim.car.telemetry().speed < 4.0,
                    "{name}, {kind:?}: {} m/s after 2 s",
                    sim.car.telemetry().speed
                );
            }
            // Back to the start: the start (the chosen one when there is one).
            sim.reset_to_start();
            assert!(near(pose(&sim), start), "{chosen:?}: {:?}", pose(&sim));
        });
    }

    /// Every wheel centre over the ground under it, and no body contact point under it.
    fn assert_clear(sim: &Sim, what: &str) {
        let t = &sim.terrain;
        for i in 0..4 {
            let w = sim.car.wheel_pose(i).translation.vector;
            let g = t.height_near(w.x, w.z, w.y);
            assert!(
                w.y > g + 0.1,
                "{what}: wheel {i} centre {:.3} over ground {g:.3}",
                w.y
            );
        }
        // (The physics' own check, `reset_lift`, asks nothing more of a car just put down.)
        let pose = sim.car.chassis_pose();
        let p = sim.car.params();
        let f = &p.body.frame;
        for (n, dy) in &p.body.contact.points {
            for right in [false, true] {
                let name = format!("{n}_{}", if right { "r" } else { "l" });
                let Some(i) = f.try_index(&name) else {
                    continue;
                };
                let q = pose * Point3::from(f.nodes[i] + Vector3::new(0.0, *dy, 0.0));
                let g = t.height_near(q.x, q.z, q.y);
                assert!(
                    q.y >= g - 1e-6,
                    "{what}: {name} at {:.3} under ground {g:.3}",
                    q.y
                );
            }
        }
    }

    /// On a road scene (when it is baked): a car change keeps the car where it is, off
    /// the lane too, on the level it was on; back to the start goes to the start.
    #[test]
    fn a_car_change_in_place_on_a_road_scene() {
        let mut sim = Sim::new();
        if sim.set_scene(SceneId::TusaCefalu).is_err() {
            eprintln!("tusa-cefalu not baked: the road part of the in-place test skipped");
            return;
        }
        let hold = RawInput {
            brake: 1.0,
            direct_pedals: true,
            ..Default::default()
        };
        for chosen in [None, Some("2000")] {
            if let Some(at) = chosen {
                sim.set_start(at).unwrap();
            }
            let start = {
                sim.reset_to_start();
                pose(&sim)
            };
            for station in ["1000", "5000", "12000"] {
                sim.place(station).unwrap();
                // Off the lane by a metre, turned a little: kept as it is, not snapped.
                let (x, z, yaw) = pose(&sim);
                sim.teleport([x + 1.0 * yaw.sin(), z + 1.0 * yaw.cos()], yaw + 0.2);
                for _ in 0..100 {
                    sim.tick(&hold);
                }
                let was = pose(&sim);
                let y = sim.car.chassis_pose().translation.y;
                let kind = sim.kind.next();
                sim.change_car_in_place(kind);
                let now = pose(&sim);
                assert!(
                    (now.0 - was.0).hypot(now.1 - was.1) < 1e-9
                        && (now.2 - was.2).sin().abs() < 1e-3,
                    "{station}, {kind:?}: {now:?} vs {was:?}"
                );
                // On the level it was on: the same ground under its centre, not dropped in
                // from high up, and not set down lower than the car stood by more than the
                // sleepers stand over the ballast (4 cm; rounded up to 5): 1 m off the lane
                // at 12000 two wheels stand on the railway's bed beside the road, now felt,
                // and the car rolled on it stood its origin 8.7 mm over the next car set
                // down level there (on plain road the next car starts 3 cm higher).
                let y1 = sim.car.chassis_pose().translation.y;
                let level = |y: f64| sim.terrain.height_near(was.0, was.1, y);
                assert_eq!(level(y1), level(y), "{station}, {kind:?}: another level");
                assert!(
                    (-0.05..0.5).contains(&(y1 - y)),
                    "{station}, {kind:?}: {} m up",
                    y1 - y
                );
                assert_clear(&sim, &format!("{station}, {kind:?}"));
                for _ in 0..200 {
                    sim.tick(&hold);
                }
                assert!(
                    sim.car_is_finite() && sim.fault.is_none(),
                    "{station}, {kind:?}"
                );
            }
            sim.reset_to_start();
            assert!(near(pose(&sim), start), "{chosen:?}");
        }
    }

    /// Where the car is (x, z) and which way it faces [rad].
    fn pose(sim: &Sim) -> (f64, f64, f64) {
        let p = sim.car.chassis_pose();
        let f = p.rotation * Vector3::x();
        (p.translation.x, p.translation.z, (-f.z).atan2(f.x))
    }

    fn near(a: (f64, f64, f64), b: (f64, f64, f64)) -> bool {
        (a.0 - b.0).hypot(a.1 - b.1) < 0.3
            && (a.2 - b.2).sin().abs() < 0.02
            && (a.2 - b.2).cos() > 0.0
    }

    /// `--at` is this run's start: `set_car` (a run's car built at the start), the restart
    /// key and a return to its scene bring the car back there, not to the scene's own
    /// start; another scene has its own. (The player's car change keeps the car where it
    /// is: `a_car_change_keeps_the_car_in_place`.)
    #[test]
    fn the_chosen_start_survives_a_car_change() {
        let mut sim = Sim::new();
        let spawn = pose(&sim);
        sim.set_start("-60,12,90").unwrap();
        let chosen = pose(&sim);
        assert!(
            near(chosen, (-60.0, 12.0, 90f64.to_radians())),
            "{chosen:?}"
        );
        assert!(!near(chosen, spawn));
        // Driven away, then every car in turn: each starts at the chosen start.
        for kind in CarKind::ALL.into_iter().skip(1).chain([CarKind::Roadster]) {
            sim.teleport([10.0, -20.0], 0.0);
            sim.set_car(kind);
            assert_eq!(sim.kind, kind);
            assert!(near(pose(&sim), chosen), "{kind:?} at {:?}", pose(&sim));
        }
        // The restart key: the chosen start too.
        sim.teleport([10.0, -20.0], 0.0);
        sim.reset_to_start();
        assert!(near(pose(&sim), chosen));
        // A start chosen in another scene does not apply here: the lot's own start.
        sim.start_at = Some((SceneId::TusaCefalu, "-60,12,90".into()));
        sim.set_car(CarKind::CityCar);
        assert!(near(pose(&sim), spawn), "{:?}", pose(&sim));
    }

    /// A named start point of the scene (`Layout::starts`) is kept the same way; an
    /// unknown name is an error that names what the scene has, and changes nothing.
    #[test]
    fn named_start_points_and_unknown_names() {
        let mut sim = Sim::new();
        let e = sim.set_start("nowhere").unwrap_err();
        assert!(
            e.contains("no start point 'nowhere' in the parking lot"),
            "{e}"
        );
        assert!(e.contains("X,Z[,YAW_DEG]"), "{e}");
        assert!(sim.start_at.is_none());
        // The lot's own names are the training area's start points.
        assert!(e.contains("offroad"), "{e}");
        assert_eq!(sim.set_start("twister").unwrap(), "twister");
        // A list of one, to check the error names exactly what the scene knows.
        sim.layout.starts.clear();
        sim.layout
            .starts
            .push(("North Corner".into(), [40.0, 30.0], 1.0));
        let e = sim.set_start("south").unwrap_err();
        assert!(e.contains("known: North Corner"), "{e}");
        assert_eq!(sim.set_start("north-corner").unwrap(), "North Corner");
        let chosen = pose(&sim);
        assert!(near(chosen, (40.0, 30.0, 1.0)), "{chosen:?}");
        sim.set_car(CarKind::Hatchback4x4);
        assert!(near(pose(&sim), chosen));
    }

    /// On the road scene (when it is baked): a place's start is kept across a car change
    /// and a trip to the lot and back.
    #[test]
    fn the_chosen_start_on_a_road_scene() {
        let mut sim = Sim::new();
        if sim.set_scene(SceneId::TusaCefalu).is_err() {
            eprintln!("tusa-cefalu not baked: road part of the start test skipped");
            return;
        }
        let names = start_names(SceneId::TusaCefalu).unwrap();
        assert_eq!(names, sim.start_names());
        let place = names.last().expect("the road has places").clone();
        sim.set_start(&place).unwrap();
        let chosen = pose(&sim);
        sim.set_car(CarKind::CupHatchback);
        assert!(near(pose(&sim), chosen), "{:?} vs {chosen:?}", pose(&sim));
        sim.set_scene(SceneId::Lot).unwrap();
        assert!(near(pose(&sim), (-80.0, 0.0, 0.0)), "the lot's own start");
        sim.set_scene(SceneId::TusaCefalu).unwrap();
        assert!(
            near(pose(&sim), chosen),
            "back on the road: the chosen start"
        );
        let e = sim.place("atlantis").unwrap_err();
        assert!(e.contains(&place), "{e}");
    }
}

//! `7m --where [FILE]`: where on the road each off-road excursion and each impact of a
//! recorded drive (`telemetry.csv`) happened. Columns are found by name, so the reader
//! does not depend on the column order; the position columns (appended to the drive
//! recorder's row, see [`HEADER`]) are required.
//!
//! Off-road: the car's centre, or a point half a track width either side of it across
//! the road, on verge or open ground (`SceneTerrain::surface_near`). Impacts: the recorded
//! static contact force (guard rails, barriers, walls); recordings without it fall back to
//! a spike in the horizontal acceleration.

use crate::cars::CarKind;
use crate::scene::SceneId;
use m7_scene::roads::{Roads, Which, AROUND};
use m7_scene::Surface;

/// Columns appended to the drive recorder's row: CG position [m], scene id (`lot`,
/// `world`), in the world the road's number
/// (`m7_scene::format::RoadPiece::number`; its place in the scene's list in recordings of 0.7 and before), station along it [m] and offset from its
/// centre line [m, positive right] (empty on the lot), the largest static contact
/// force since the previous row [N] and the car (`scheggia`, `camoscio`, `piera`, `peperina`, `paciosa`, `berta`, `gipippa`,
/// `lepre`, `scatoletta`, `zeppa`, `codamozza`, `soffione`, `visiera`, `tozza`, `briciola`, `cassapanca`, `grintosa`).
pub const HEADER: &str = "x,y,z,scene,road,station,offset,contact_n,car";

/// The appended fields for one row (same order as [`HEADER`]).
pub fn fields(
    p: [f64; 3],
    scene: SceneId,
    road: Option<(u32, f64, f64)>,
    contact_n: f64,
    car: CarKind,
) -> String {
    let road = road
        .map(|(r, s, d)| format!("{r},{s:.2},{d:.3}"))
        .unwrap_or_else(|| ",,".into());
    format!(
        "{:.3},{:.3},{:.3},{},{road},{contact_n:.0},{}",
        p[0],
        p[1],
        p[2],
        scene.key(),
        car.key()
    )
}

/// Half the car's track: its wheel centre lines either side of the CG [m] (the mean of
/// front and rear).
pub fn half_track(car: CarKind) -> f64 {
    let p = car.params();
    0.25 * (p.track_front + p.track_rear)
}
/// Contact force above which the car is touching something [N].
const IMPACT_N: f64 = 100.0;
/// Without a contact column: horizontal acceleration counted as an impact [g] (above
/// what the tyres can give).
const IMPACT_G: f64 = 2.0;
/// Events closer together than this merge into one [s].
const MERGE_S: f64 = 0.3;
/// A position jump larger than this between rows (reset, teleport) splits events [m].
const JUMP_M: f64 = 3.0;

/// One recorded row (the columns this tool uses).
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub t: f64,
    pub speed_kmh: f64,
    pub long_g: f64,
    pub lat_g: f64,
    pub x: f64,
    pub z: f64,
    pub road: Option<u32>,
    /// Station and offset (NaN off a road).
    pub s: f64,
    pub d: f64,
    pub contact_n: Option<f64>,
}

pub struct Recording {
    /// (`scene_of`)
    pub scene: Result<Option<SceneId>, String>,
    /// The car driven (no car column, an older recording: the roadster, the only car then).
    pub car: CarKind,
    pub rows: Vec<Row>,
    /// The recording has the contact force column.
    pub contact: bool,
}

/// The scene a recording was made in (`None`: no scene column, an older recording). One this game has no
/// more (a road of its own file, in recordings of before the world of bricks) is an error that names it.
pub fn scene_of(text: &str) -> Result<Option<SceneId>, String> {
    let name = || {
        let mut lines = text.lines();
        let i = lines.next()?.split(',').position(|c| c.trim() == "scene")?;
        lines.next()?.split(',').nth(i).map(str::trim).filter(|n| !n.is_empty())
    };
    let Some(name) = name() else { return Ok(None) };
    SceneId::parse(name).map(Some).ok_or_else(|| format!("driven in the scene \"{name}\", which this game does not have"))
}

pub fn parse(text: &str) -> Result<Recording, String> {
    let mut lines = text.lines();
    let head: Vec<&str> = lines
        .next()
        .ok_or("empty recording")?
        .split(',')
        .map(str::trim)
        .collect();
    let col = |n: &str| head.iter().position(|c| *c == n);
    let need = |n: &str| col(n).ok_or_else(|| format!("no '{n}' column"));
    let (Some(ix), Some(iz)) = (col("x"), col("z")) else {
        return Err(
            "no position columns: recorded by an older 7m; drive again to record one".into(),
        );
    };
    let (it, iv, ilg, ilat) = (
        need("t")?,
        need("speed_kmh")?,
        need("long_g")?,
        need("lat_g")?,
    );
    let (icar, iroad, is, id, ic) = (
        col("car"),
        col("road"),
        col("station"),
        col("offset"),
        col("contact_n"),
    );
    // (Of before there was a choice of car: the car of the files that name none.)
    let first = lines.clone().next().and_then(|l| l.split(',').nth(icar?)).map(str::trim).filter(|v| !v.is_empty());
    let car = match first {
        Some(key) => CarKind::saved(key).ok_or_else(|| format!("driven in the car \"{key}\", which this run does not have (the changelog has the names of older files)"))?,
        None => crate::cars::original().ok_or("it names no car: it was driven in one that is not in this run")?,
    };
    let mut rec = Recording {
        scene: scene_of(text),
        car,
        rows: Vec::new(),
        contact: ic.is_some(),
    };
    for line in lines {
        let c: Vec<&str> = line.split(',').map(str::trim).collect();
        let f = |i: Option<usize>| i.and_then(|i| c.get(i)).and_then(|v| v.parse::<f64>().ok());
        let (Some(t), Some(x), Some(z)) = (f(Some(it)), f(Some(ix)), f(Some(iz))) else {
            continue;
        };
        rec.rows.push(Row {
            t,
            speed_kmh: f(Some(iv)).unwrap_or(0.0),
            long_g: f(Some(ilg)).unwrap_or(0.0),
            lat_g: f(Some(ilat)).unwrap_or(0.0),
            x,
            z,
            road: f(iroad).map(|r| r as u32),
            s: f(is).unwrap_or(f64::NAN),
            d: f(id).unwrap_or(f64::NAN),
            contact_n: f(ic),
        });
    }
    Ok(rec)
}

/// Runs of rows whose severity is `Some`: (first, last, row of the largest severity), with
/// runs less than [`MERGE_S`] apart merged and split at position jumps.
pub fn runs(rows: &[Row], sev: &[Option<f64>]) -> Vec<(usize, usize, usize)> {
    let jump = |a: &Row, b: &Row| (a.x - b.x).hypot(a.z - b.z) > JUMP_M;
    let mut out: Vec<(usize, usize, usize)> = Vec::new();
    let mut best = f64::MIN;
    for (i, v) in sev.iter().enumerate() {
        let Some(v) = *v else { continue };
        match out.last_mut() {
            Some(e)
                if rows[i].t - rows[e.1].t <= MERGE_S
                    && !rows[e.1..=i].windows(2).any(|w| jump(&w[0], &w[1])) =>
            {
                e.1 = i;
                if v > best {
                    best = v;
                    e.2 = i;
                }
            }
            _ => {
                out.push((i, i, i));
                best = v;
            }
        }
    }
    out
}

/// One excursion or impact, as printed.
#[derive(Clone, Debug)]
pub struct Event {
    pub t: f64,
    pub duration: f64,
    pub road: Option<u32>,
    pub s: f64,
    pub d: f64,
    pub x: f64,
    pub z: f64,
    pub speed_kmh: f64,
    /// Excursion: the car's centre left the road (not only a wheel), and the largest
    /// offset on the same road [m, signed]. Impact: unused.
    pub centre: bool,
    pub worst_d: f64,
    /// Impact: peak contact force [N] (NaN without the contact column), peak horizontal
    /// acceleration [g], speed lost [km/h].
    pub force: f64,
    pub g: f64,
    pub speed_loss: f64,
}

/// The event of run `a..=b`, located at row `at`.
fn event(rows: &[Row], a: usize, b: usize, at: usize) -> Event {
    // Duration: until the first row after the run (the car is back), else the last row.
    let end = rows.get(b + 1).map_or(rows[b].t, |r| r.t);
    let tail = rows[a..].iter().take_while(|r| r.t <= rows[b].t + MERGE_S);
    let r = &rows[at];
    Event {
        t: rows[a].t,
        duration: end - rows[a].t,
        road: r.road,
        s: r.s,
        d: r.d,
        x: r.x,
        z: r.z,
        speed_kmh: rows[a].speed_kmh.abs(),
        centre: false,
        worst_d: r.d,
        force: rows[a..=b]
            .iter()
            .filter_map(|r| r.contact_n)
            .fold(f64::NAN, f64::max),
        g: rows[a..=b]
            .iter()
            .map(|r| r.long_g.hypot(r.lat_g))
            .fold(0.0, f64::max),
        speed_loss: rows[a].speed_kmh.abs()
            - tail.map(|r| r.speed_kmh.abs()).fold(f64::MAX, f64::min),
    }
}

/// Off-road excursions; `off` says whether a row is off the asphalt (`Some(true)`: the
/// car's centre, `Some(false)`: a wheel only). Located where the car left the road.
pub fn excursions(rows: &[Row], off: impl FnMut(&Row) -> Option<bool>) -> Vec<Event> {
    let flags: Vec<Option<bool>> = rows.iter().map(off).collect();
    let sev: Vec<Option<f64>> = flags.iter().map(|f| f.map(|_| 1.0)).collect();
    runs(rows, &sev)
        .into_iter()
        .map(|(a, b, _)| Event {
            centre: flags[a..=b].contains(&Some(true)),
            worst_d: rows[a..=b]
                .iter()
                .filter(|r| r.road == rows[a].road && r.d.is_finite())
                .map(|r| r.d)
                .fold(f64::NAN, |m, d| {
                    if m.is_nan() || d.abs() > m.abs() {
                        d
                    } else {
                        m
                    }
                }),
            ..event(rows, a, b, a)
        })
        .collect()
}

/// Impacts, located where the contact began: from the contact force, or without that
/// column from the acceleration.
pub fn impacts(rec: &Recording) -> Vec<Event> {
    let sev: Vec<Option<f64>> = rec
        .rows
        .iter()
        .map(|r| match rec.contact {
            true => r.contact_n.filter(|c| *c > IMPACT_N),
            false => Some(r.long_g.hypot(r.lat_g)).filter(|g| *g > IMPACT_G),
        })
        .collect();
    runs(&rec.rows, &sev)
        .into_iter()
        .map(|(a, b, _)| event(&rec.rows, a, b, a))
        .collect()
}

/// Off the asphalt at this row? Checks the centre and a wheel either side across the road.
pub(crate) fn off_road(roads: &dyn Roads, r: &Row, half_track: f64) -> Option<bool> {
    let on = r.road.and(roads.street_at(r.x, r.z, AROUND, Which::Any))?;
    let n = on.at.n;
    // On the car's own level (a tunnel floor, not the hill above it): the road's level there.
    let (t, ri) = on.on_part();
    let y = t.road_point(ri, on.s, on.d).2 + 0.3;
    let off = |k: f64| {
        let (x, z) = (r.x + k * n[0], r.z + k * n[1]);
        roads.part_at(x, z).is_none_or(|p| {
            !matches!(p.terrain().surface_near(x, z, y).0, Surface::Asphalt | Surface::Paint)
        })
    };
    let centre = off(0.0);
    (centre || off(-half_track) || off(half_track)).then_some(centre)
}

fn side(d: f64) -> &'static str {
    if !d.is_finite() {
        "-"
    } else if d < 0.0 {
        "left"
    } else {
        "right"
    }
}

const PLACE_HEAD: &str = "      time  road                      station  side      offset";

/// Time and place of an event (columns of [`PLACE_HEAD`]).
fn place(e: &Event, roads: Option<&dyn Roads>) -> String {
    match e.road {
        Some(r) if e.s.is_finite() => format!(
            "{:8.1} s  {:<22.22}  {:7.0} m  {:<5}  {:+8.2} m",
            e.t,
            roads
                .and_then(|w| w.street_at(e.x, e.z, AROUND, Which::Any))
                .map(|on| on.road().name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| r.to_string()),
            e.s,
            side(e.d),
            e.d
        ),
        _ => format!("{:8.1} s  x {:7.1} m  z {:7.1} m{:>27}", e.t, e.x, e.z, ""),
    }
}

/// A recording in the pieces that were driven in one area of the world each, in their order: the
/// area's name (empty on the lot; `None` in a recording of before it was written) and the piece's
/// rows under the header.
fn parts(text: &str) -> Vec<(Option<&str>, String)> {
    let Some((head, rows)) = text.split_once('\n') else { return vec![(None, text.to_string())] };
    let Some(col) = head.split(',').position(|c| c.trim() == "area") else { return vec![(None, text.to_string())] };
    let columns = head.split(',').count();
    let mut out: Vec<(Option<&str>, String)> = Vec::new();
    for row in rows.lines() {
        // (a last row cut short belongs to the piece it is in)
        let whole = row.split(',').count() >= columns;
        let area = row.split(',').nth(col).map(str::trim).filter(|_| whole).or(out.last().and_then(|p| p.0));
        if out.is_empty() || out.last().is_some_and(|p| p.0 != area) {
            out.push((area, format!("{head}\n")));
        }
        let piece = &mut out.last_mut().unwrap().1;
        piece.push_str(row);
        piece.push('\n');
    }
    if out.is_empty() {
        out.push((None, text.to_string()));
    }
    out
}

/// Makes the scene, and in the world the area, of a recording the one `sim` has. Whether it has
/// roads to look at; the error says why they cannot be had.
fn there(sim: &mut crate::sim::Sim, rec: &Recording, area: Option<&str>) -> Result<bool, String> {
    let scene = rec.scene.clone()?.unwrap_or_default();
    if scene == SceneId::Lot {
        return Ok(false);
    }
    if sim.scene != scene {
        sim.set_scene(scene)?;
    }
    let Some((root, several)) = sim.world.as_ref().map(|w| (w.root.clone(), w.areas.len() > 1)) else { return Ok(true) };
    let Some(area) = area else {
        return if several { Err("these bricks hold several areas, and the recording does not say which".into()) } else { Ok(true) };
    };
    // An area's name is known within its set of bricks only (the first of every set has the same), so
    // a road it was by says which it is: the area of that name first, then every other with ground there.
    let regions = crate::world_bricks::regions(&root)?;
    let named = regions.iter().filter(|b| b.area == area);
    let by: Vec<&Row> = rec.rows.iter().filter(|r| r.road.is_some()).collect();
    if by.is_empty() {
        return match named.count() {
            0 => Err(format!("no area {area} in these bricks, and no road to know it by")),
            _ => open(sim, &root, area).map(|_| true),
        };
    }
    // (eight moments spread over it)
    let by: Vec<&Row> = by.iter().step_by(by.len().div_ceil(8)).copied().collect();
    let mut unread = false;
    for b in named.chain(regions.iter().filter(|b| b.area != area)) {
        let there: Vec<&Row> = by.iter().filter(|r| b.has_ground(b.frame.cell(r.x, r.z, crate::world_bricks::BRICK_LEVEL))).copied().collect();
        if there.is_empty() {
            continue;
        }
        match open(sim, &root, &b.area).ok().and_then(|_| on_its_roads(sim, &there)) {
            Some(true) => return Ok(true),
            Some(false) => {}
            None => unread = true,
        }
    }
    Err(match unread {
        true => "the ground it was driven on could not be read",
        false => "the roads it was driven on are not in these bricks, or have another number since a newer map",
    }
    .into())
}

/// Opens area `area` of the bricks at `root`, unless it is the one open.
fn open(sim: &mut crate::sim::Sim, root: &std::path::Path, area: &str) -> Result<(), String> {
    match sim.world.as_ref().is_some_and(|w| w.area == area) {
        true => Ok(()),
        false => sim.set_world_at(root, area),
    }
}

/// Whether one of these moments is by the road that it was recorded by, going by the road's number. None:
/// the ground there could not be read before one was found.
fn on_its_roads(sim: &mut crate::sim::Sim, by: &[&Row]) -> Option<bool> {
    let w = sim.world.clone()?;
    for r in by {
        if !w.read_round([r.x, r.z], &mut sim.layout) {
            return None;
        }
        let on = sim.roads().and_then(|roads| roads.street_at(r.x, r.z, AROUND, Which::Any));
        if on.map(|on| on.whole().number()) == r.road {
            return Some(true);
        }
    }
    Some(false)
}

/// Print where the excursions and impacts of a recording happened. Returns false when no part of it
/// could be read.
pub fn run(path: &str) -> bool {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("7m --where {path}: {e}");
            return false;
        }
    };
    // The scene as the game has it; scene bricks are read as the recording comes to them.
    // (Nothing is driven: its controller's figures do not matter.)
    let mut sim = crate::sim::Sim::with_settings(crate::controls::settings::Settings::fixture());
    !look(&mut sim, path, &text).is_empty()
}

/// Prints the parts of the recording `text`, one after another. What `report` gave for each that could be read.
fn look(sim: &mut crate::sim::Sim, path: &str, text: &str) -> Vec<Option<usize>> {
    let mut told = Vec::new();
    for (area, rows) in parts(text) {
        // (a part that cannot be read, its first row in a car this run does not have, leaves the others)
        let rec = match parse(&rows) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("7m --where {path}: {} rows left out: {e}", rows.lines().count().saturating_sub(1));
                continue;
            }
        };
        let rows = &rec.rows;
        let span = rows.last().map_or(0.0, |r| r.t) - rows.first().map_or(0.0, |r| r.t);
        println!(
            "{}{path}: {}, {}, {:.1} s, {} rows",
            if told.is_empty() { "" } else { "\n" },
            rec.car.label(),
            rec.scene.as_ref().map_or("another scene", |s| s.unwrap_or_default().label()),
            span,
            rows.len()
        );
        let there = there(sim, &rec, area).unwrap_or_else(|e| {
            println!("(off-road check skipped: {e})");
            false
        });
        told.push(report(&rec, sim, there));
    }
    told
}

/// Prints where the recorded car left the asphalt and what it hit. `sim`: in the recording's
/// scene when `there`; without it nothing is said of the asphalt. How often it left it (None: not looked at).
pub fn report(rec: &Recording, sim: &mut crate::sim::Sim, there: bool) -> Option<usize> {
    let rows = &rec.rows;
    let layout = std::cell::RefCell::new(std::mem::take(&mut sim.layout));
    let roads = sim.roads().filter(|_| there);
    // (at the first ground that cannot be had the check ends: it is not waited for again)
    let lost = std::cell::Cell::new(false);
    let read = |x: f64, z: f64| {
        if let Some(w) = sim.world.as_ref().filter(|_| there && !lost.get()) {
            if !w.read_round([x, z], &mut layout.borrow_mut()) {
                println!("(the ground round {x:.0}, {z:.0} could not be read: not checked from there on)");
                lost.set(true);
            }
        }
        !lost.get()
    };
    let see = |e: &Event| {
        read(e.x, e.z);
        place(e, roads)
    };
    let mut left = None;
    if let Some(roads) = roads {
        let ht = half_track(rec.car);
        let ex = excursions(rows, |r| {
            read(r.x, r.z).then(|| off_road(roads, r, ht))?
        });
        left = Some(ex.len());
        println!(
            "\noff-road excursions: {} (a wheel or the car's centre off the asphalt)",
            ex.len()
        );
        if !ex.is_empty() {
            println!(
                "{PLACE_HEAD}  {:>8}  {:>8}  {:>8}  {:>9}  worst",
                "edge", "speed", "time off", "furthest"
            );
        }
        for e in &ex {
            let place = see(e);
            let edge = roads
                .street_at(e.x, e.z, AROUND, Which::Any)
                .map_or(f64::NAN, |on| on.at.hw[usize::from(on.d >= 0.0)]);
            println!(
                "{}  {:6.1} m  {:3.0} km/h  {:6.2} s  {:+7.2} m  {}",
                place,
                edge,
                e.speed_kmh,
                e.duration,
                e.worst_d,
                if e.centre { "car off" } else { "wheels off" }
            );
        }
    } else if rec.scene.clone().is_ok_and(|s| s.unwrap_or_default() == SceneId::Lot) {
        println!("\nparking lot: no road, so no off-road check");
    }

    let im = impacts(rec);
    println!(
        "\nimpacts: {} ({})",
        im.len(),
        if rec.contact {
            "recorded contact force with rails, barriers, walls"
        } else {
            "no contact column: horizontal acceleration above 2 g"
        }
    );
    if !im.is_empty() {
        println!(
            "{PLACE_HEAD}  {:>8}  {:>8}  {:>10}  {:>6}  {:>10}",
            "speed", "contact", "peak force", "peak g", "speed lost"
        );
    }
    for e in &im {
        let force = if e.force.is_finite() {
            format!("{:.1} kN", e.force / 1000.0)
        } else {
            "-".into()
        };
        println!(
            "{}  {:3.0} km/h  {:6.2} s  {:>10}  {:6.1}  {:5.0} km/h",
            see(e),
            e.speed_kmh,
            e.duration,
            force,
            e.g,
            e.speed_loss.max(0.0)
        );
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD_HEADER: &str = "t,raw_steer,raw_thr,raw_brk,raw_hb,analog,steer,thr,brk,hb,gear,rpm,speed_kmh,vx,vz,yaw_rate,\
        long_g,lat_g,thr_actual,eng_torque,clutch_slip,clutch_torque,rack,fz_fl,fz_fr,fz_rl,fz_rr,k_fl,k_fr,k_rl,k_rr,\
        a_fl,a_fr,a_rl,a_rr,s_fl,s_fr,s_rl,s_rr,fx_rl,fx_rr,fy_fl,fy_fr,fy_rl,fy_rr,w_rl,w_rr";

    /// An old-format row with `t`, speed and g set (47 columns).
    fn old_row(t: f64, kmh: f64, long_g: f64) -> String {
        let mut c = vec!["0".to_string(); 47];
        c[0] = format!("{t:.3}");
        c[10] = "2".into();
        c[12] = format!("{kmh:.2}");
        c[16] = format!("{long_g:.3}");
        c.join(",")
    }

    #[test]
    fn csv_round_trip_and_old_format() {
        let mut text = format!("{OLD_HEADER},{HEADER}\n");
        text += &format!(
            "{},{}\n",
            old_row(1.0, 80.0, 0.1),
            fields(
                [10.0, 2.5, -4.0],
                SceneId::World,
                Some((1, 1234.5, -2.25)),
                0.0,
                CarKind::Camoscio
            )
        );
        text += &format!(
            "{},{}\n",
            old_row(1.02, 79.0, -3.0),
            fields([10.5, 2.5, -4.0], SceneId::World, None, 51234.0, CarKind::Camoscio)
        );
        assert_eq!(scene_of(&text), Ok(Some(SceneId::World)));
        let rec = parse(&text).unwrap();
        assert_eq!(rec.scene, Ok(Some(SceneId::World)));
        assert_eq!(rec.car, CarKind::Camoscio);
        assert!(rec.contact);
        assert_eq!(rec.rows.len(), 2);
        let r = &rec.rows[0];
        assert_eq!(
            (r.t, r.speed_kmh, r.x, r.z, r.road),
            (1.0, 80.0, 10.0, -4.0, Some(1))
        );
        assert_eq!((r.s, r.d, r.contact_n), (1234.5, -2.25, Some(0.0)));
        let r = &rec.rows[1];
        assert!(r.road.is_none() && r.s.is_nan() && r.d.is_nan());
        assert_eq!((r.long_g, r.contact_n), (-3.0, Some(51234.0)));
        let lot = fields([1.0, 0.0, 2.0], SceneId::Lot, None, 0.0, CarKind::Scheggia);
        assert_eq!(lot, "1.000,0.000,2.000,lot,,,,0,scheggia");
        // Without a car column (recorded before there was a choice): the roadster.
        let no_car = text.replace(",contact_n,car", ",contact_n");
        assert_eq!(parse(&no_car).unwrap().car, CarKind::Scheggia);
        // The off-road check looks half the recorded car's track either side.
        assert!((half_track(CarKind::Scheggia) - 0.67).abs() < 0.03);
        assert!((half_track(CarKind::Camoscio) - 0.628).abs() < 0.01);

        // Of a road that was a scene of its own: replay refuses it by its name, the lot is not taken for it, and
        // its rows are still read.
        let gone = text.replace(",world,", ",tusa-cefalu,");
        assert!(scene_of(&gone).unwrap_err().contains("\"tusa-cefalu\""));
        let rec = parse(&gone).unwrap();
        assert!(rec.scene.is_err() && rec.rows.len() == 2 && rec.rows[1].contact_n == Some(51234.0));

        // An older recording: no position, no scene; a clear error, and replay still reads
        // its first columns.
        let old = format!("{OLD_HEADER}\n{}\n", old_row(0.5, 10.0, 0.0));
        assert_eq!(scene_of(&old), Ok(None));
        assert!(parse(&old).err().unwrap().contains("older"));
    }

    fn trace(d: impl Fn(f64) -> f64, contact: impl Fn(f64) -> f64) -> Vec<Row> {
        (0..600)
            .map(|k| {
                let t = k as f64 / 60.0;
                Row {
                    t,
                    speed_kmh: 90.0 - t,
                    x: 25.0 * t,
                    s: 100.0 + 25.0 * t,
                    d: d(t),
                    road: Some(0),
                    contact_n: Some(contact(t)),
                    ..Default::default()
                }
            })
            .collect()
    }

    /// A recording of a car that is not there is not taken for another's.
    #[test]
    fn a_recording_of_an_unknown_car_is_refused() {
        let text = |car: &str| {
            let head: Vec<&str> = HEADER.split(',').map(str::trim).collect();
            let row: Vec<&str> = head.iter().map(|c| if *c == "car" { car } else { "0" }).collect();
            let row: Vec<&str> = head.iter().zip(row).map(|(c, v)| if *c == "scene" { "lot" } else { v }).collect();
            format!("{OLD_HEADER},{HEADER}\n{},{}\n", vec!["0"; OLD_HEADER.split(',').count()].join(","), row.join(","))
        };
        let e = parse(&text("roadster")).err().unwrap();
        assert!(e.contains("\"roadster\"") && e.contains("does not have"), "{e}");
        assert_eq!(parse(&text("piera")).unwrap().car, CarKind::Piera);
        assert_eq!(parse(&text("")).unwrap().car, CarKind::Scheggia);
    }

    #[test]
    fn excursions_on_a_synthetic_trace() {
        // Asphalt edge at 3.5 m; drifts right to 5 m between 2 and 3 s (centre off above
        // 4.2 m), dips left past the edge for 0.2 s at 7 s, with a 0.1 s flicker back on the
        // road inside the first one (merged).
        let d = |t: f64| {
            if (2.0..3.0).contains(&t) && !(2.5..2.6).contains(&t) {
                3.6 + 1.4 * (1.0 - (2.0 * (t - 2.5)).abs())
            } else if (7.0..7.2).contains(&t) {
                -3.8
            } else {
                0.5
            }
        };
        let rows = trace(d, |_| 0.0);
        let off = |r: &Row| (r.d.abs() > 3.5).then_some(r.d.abs() > 4.2);
        let ex = excursions(&rows, off);
        assert_eq!(ex.len(), 2, "{ex:?}");
        let e = &ex[0];
        assert!(
            (e.t - 2.0).abs() < 0.02 && (e.duration - 1.0).abs() < 0.03,
            "{e:?}"
        );
        assert!(
            e.centre
                && side(e.d) == "right"
                && (e.d - 3.6).abs() < 0.1
                && (e.worst_d - 5.0).abs() < 0.1,
            "{e:?}"
        );
        assert!(
            (e.s - 150.0).abs() < 1.0 && (e.speed_kmh - 88.0).abs() < 0.1,
            "{e:?}"
        );
        let e = &ex[1];
        assert!(
            !e.centre
                && side(e.d) == "left"
                && e.worst_d == -3.8
                && (e.duration - 0.2).abs() < 0.03,
            "{e:?}"
        );
        assert!(impacts(&Recording {
            scene: Ok(Some(SceneId::World)),
            car: CarKind::Scheggia,
            rows,
            contact: true
        })
        .is_empty());

        // A position jump (reset) splits an excursion.
        let mut rows = trace(|t| if t > 1.0 && t < 2.0 { 4.0 } else { 0.0 }, |_| 0.0);
        for r in &mut rows[90..] {
            r.x += 50.0;
        }
        assert_eq!(excursions(&rows, off).len(), 2);
    }

    #[test]
    fn impacts_from_contact_force_or_g() {
        // A rail hit at 4 s: 0.15 s of contact at 60 kN, the car slowing 20 km/h.
        let mut rows = trace(
            |_| 4.4,
            |t| {
                if (4.0..4.15).contains(&t) {
                    60_000.0
                } else {
                    0.0
                }
            },
        );
        for r in rows.iter_mut().filter(|r| r.t > 4.1) {
            r.speed_kmh -= 20.0;
        }
        rows[244].lat_g = 3.5;
        let rec = Recording {
            scene: Ok(Some(SceneId::World)),
            car: CarKind::Scheggia,
            rows: rows.clone(),
            contact: true,
        };
        let im = impacts(&rec);
        assert_eq!(im.len(), 1, "{im:?}");
        let e = &im[0];
        assert!(
            (e.t - 4.0).abs() < 0.02 && (e.duration - 0.15).abs() < 0.03,
            "{e:?}"
        );
        assert!(
            e.force == 60_000.0 && (e.g - 3.5).abs() < 1e-9 && (e.speed_loss - 20.0).abs() < 1.0,
            "{e:?}"
        );
        assert_eq!((side(e.d), e.road), ("right", Some(0)));
        // Without the contact column: the g spike.
        let rows = rows
            .into_iter()
            .map(|r| Row {
                contact_n: None,
                ..r
            })
            .collect();
        let im = impacts(&Recording {
            contact: false,
            rows,
            ..rec
        });
        assert_eq!(im.len(), 1);
        assert!(
            im[0].force.is_nan() && (im[0].t - 244.0 / 60.0).abs() < 1e-9,
            "{:?}",
            im[0]
        );
    }

    /// A recording that goes from one area of the world to another is looked at on the ground of
    /// each: a drive off the road in the second is found there, and nothing is said of the first.
    #[test]
    fn a_recording_is_judged_on_the_area_it_was_driven_in() {
        use crate::recorder::{csv_header, recorded};
        let base = crate::world_bricks::tests::scratch("where-areas");
        let (root, _) = crate::globe_jump::tests::two_areas(&base);
        let mut sim = crate::road_bricks_tests::in_world(&root, None);
        let mut text = csv_header() + "\n";
        let raw = crate::controls::shaping::RawInput::default();
        let mut areas = Vec::new();
        // (standing on the road in one town, then beside it in the other: the road runs from west to east)
        for (town, off) in [("South Town", 0.0), ("North Town", 25.0)] {
            sim.set_start(0, town).unwrap();
            crate::last_drive::ground(&mut sim).unwrap();
            areas.push(sim.world.as_ref().unwrap().area.clone());
            if off > 0.0 {
                let p = sim.cars[0].car.cg_position();
                sim.teleport(0, [p.x, p.z + off], 0.0);
                crate::last_drive::ground(&mut sim).unwrap();
            }
            for _ in 0..10 {
                sim.advance(1.0 / 60.0, &raw);
                text += &(recorded(&sim, &raw, [16.7, 1.0, 17.0]) + "\n");
            }
        }
        assert_ne!(areas[0], areas[1]);
        let recs = parts(&text);
        assert_eq!(recs.iter().map(|r| r.0).collect::<Vec<_>>(), areas.iter().map(|a| Some(a.as_str())).collect::<Vec<_>>());
        let recs: Vec<_> = recs.iter().map(|(area, rows)| (area.unwrap(), parse(rows).unwrap())).collect();
        let at = |sim: &crate::sim::Sim| sim.world.as_ref().unwrap().area.clone();
        for (area, rec) in &recs {
            assert_eq!(rec.rows.len(), 10);
            assert_eq!((there(&mut sim, rec, Some(area)), at(&sim).as_str()), (Ok(true), *area));
        }
        // One of before the area was written.
        let mut rec = recs.into_iter().next().unwrap().1;
        assert!(there(&mut sim, &rec, None).unwrap_err().contains("several areas"));
        // Another set calls the same ground by another name, one that these bricks have not or have for another area.
        for name in ["elsewhere", &areas[1]] {
            sim.set_world_area(&areas[1]).unwrap();
            assert_eq!((there(&mut sim, &rec, Some(name)), at(&sim)), (Ok(true), areas[0].clone()), "{name}");
        }
        // Another road on the same metres is not taken for the one it was by.
        for r in &mut rec.rows {
            r.road = r.road.map(|n| n + 1);
        }
        assert!(there(&mut sim, &rec, Some(&areas[0])).unwrap_err().contains("not in these bricks"));
        // Never by a road: the area's name alone says where.
        for r in &mut rec.rows {
            r.road = None;
        }
        assert_eq!(there(&mut sim, &rec, Some(&areas[0])), Ok(true));
        assert!(there(&mut sim, &rec, Some("elsewhere")).unwrap_err().contains("no area elsewhere"));
        // The whole command: a part in each area, one on the lot, one in a car that is not there, the first
        // area again and a last row cut short in the area's name.
        let (head, rows) = text.split_once('\n').unwrap();
        let rows: Vec<&str> = rows.lines().collect();
        let lot = recorded(&crate::sim::Sim::new(), &raw, [16.7, 1.0, 17.0]);
        let car = sim.cars[0].kind.key();
        let strange = rows[10].replace(&format!(",{car},"), ",nobody,");
        assert_ne!(strange, rows[10]);
        let cut = &rows[0][..rows[0].rfind(&areas[0]).unwrap() + 1];
        let mixed = [head, rows[0], rows[11], &lot, &strange, rows[1], cut].join("\n");
        let found: Vec<_> = parts(&mixed).into_iter().map(|(a, r)| (a.map(str::to_string), r.lines().count() - 1)).collect();
        let of = |a: &str, n| (Some(a.to_string()), n);
        assert_eq!(found, [of(&areas[0], 1), of(&areas[1], 1), of("", 1), of(&areas[1], 1), of(&areas[0], 2)]);
        assert_eq!(look(&mut sim, "mixed", &mixed), [Some(0), Some(1), None, Some(0)]);
        for (text, told) in [([head, &lot].join("\n"), true), ([head, &strange].join("\n"), false), (String::new(), false)] {
            let file = base.join("one.csv");
            std::fs::write(&file, text).unwrap();
            assert_eq!(run(&file.display().to_string()), told);
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

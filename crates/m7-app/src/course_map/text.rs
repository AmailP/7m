//! The course map's notes as text: where on the course a note lies (`Whereabouts`), its lines
//! (`note_lines`) and what its picture shows (`Taken`), the set's file (`set_text`) and the way back (`read_set`), so that whoever
//! works through a set reads it by the same words it was written with. Also the building a
//! note's ray went through, and the scripted notes of `M7_COURSE_MAP_NOTES`.

use crate::notes::{one_line, Ground, Pin, View};
use crate::road_course::{Path, Resolved};
use crate::snapshot::{f2, xyz};
use m7_scene::format::{roof, Building};
use m7_scene::roads::{Roads, Which};

/// How far from a note's ground its street is looked for [m] (a choice: the width of a
/// street with its pavements and a front garden).
const STREET_REACH: f64 = 25.0;

/// Where a ground point lies: on the course and on the earth.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Whereabouts {
    /// The course: its id, how far along it [m], how far off it [m], and the way nearest
    /// (`way_at`). None where the ground has no course.
    pub course: Option<(String, f64, f64, String)>,
    pub street: Option<String>,
    pub latlon: Option<[f64; 2]>,
}

/// The main way's word, and the one for a point beyond the off-route limit of every way.
pub const MAIN: &str = "main";
pub const NONE: &str = "none";

/// The way `p` is on: the course's own line (`main`), another way in by its name, or none
/// where every one is farther than the course's off-route limit. (Where a way in leaves the
/// route both lie at the point: the main one unless the other is nearer by more than the
/// 0.1 m `Resolved::locate` allows.)
pub fn way_at(r: &Resolved, main: &Path, p: [f64; 2]) -> String {
    let mut best = (
        MAIN,
        main.nearest(p).map_or(f64::INFINITY, |(_, d)| d - 0.1),
    );
    for w in r.ins.iter().skip(1) {
        if let Some((_, d)) = w.path.nearest(p).filter(|(_, d)| *d < best.1) {
            best = (&w.name, d);
        }
    }
    if best.1 > crate::road_course::OFF_ROUTE {
        return NONE.into();
    }
    field(best.0)
}

/// A name inside a line whose fields are parted by `|`.
fn field(s: &str) -> String {
    one_line(s).replace('|', "/")
}

/// Where `p` (x, z) lies. `course`: the course's id, the course and its main way.
pub fn whereabouts(
    course: Option<(&str, &Resolved, &Path)>,
    roads: Option<&dyn Roads>,
    p: [f64; 2],
) -> Whereabouts {
    let street = roads
        .and_then(|r| r.street_at(p[0], p[1], STREET_REACH, Which::Any))
        .and_then(|on| Some(on.road().name.clone()).filter(|n| !n.is_empty()));
    Whereabouts {
        course: course.and_then(|(id, r, main)| {
            let (m, off) = r.locate(p)?;
            Some((id.to_string(), m, off, way_at(r, main, p)))
        }),
        street: street.map(|s| field(&s)),
        latlon: roads.map(|r| r.georef().latlon(p)),
    }
}

impl Whereabouts {
    /// `course ID | km K | M m off | way W | street S | lat A lon B`.
    pub fn line(&self) -> String {
        let mut out = match &self.course {
            Some((id, m, off, way)) => format!(
                "course {id} | km {:.3} | {off:.1} m off | way {way}",
                m / 1000.0
            ),
            None => format!("course {NONE}"),
        };
        out += &format!(" | street {}", self.street.as_deref().unwrap_or(NONE));
        if let Some([lat, lon]) = self.latlon {
            out += &format!(" | lat {lat:.6} lon {lon:.6}");
        }
        out
    }
}

/// One note as it was dropped.
#[derive(Clone, Debug)]
pub struct Dropped {
    /// Its own for the visit, whatever its number becomes.
    pub id: u64,
    pub pin: Pin,
    pub ground: [f64; 3],
    /// The camera it was dropped from, and the point it looked at.
    pub view: View,
    pub target: [f64; 3],
    pub place: Whereabouts,
    /// How far before the ground the ray went through a building [m].
    pub building: Option<f64>,
    /// The picture it is to be seen in (none in a browser, which has no files), and the one it was
    /// in before, kept until that is taken.
    pub pic: Option<Pic>,
    pub was: Option<Pic>,
}

/// A picture of the set by its number, which it keeps whatever the notes' numbers become: a
/// note's own (the number the note had when it was given one), or one that bare pins share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pic {
    Note(usize),
    Pins(usize),
}

impl Pic {
    pub fn file(self, base: &str) -> String {
        match self {
            Pic::Note(n) => format!("{base}-note-{n}.png"),
            Pic::Pins(n) => format!("{base}-pins-{n}.png"),
        }
    }
}

/// A pin as a picture shows it: whose, its number and its words.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    id: u64,
    k: usize,
    words: String,
}

/// The pins that picture `pic` is to show, as they are now.
pub fn marks(notes: &[Dropped], pic: Pic) -> Vec<Mark> {
    let its = notes.iter().enumerate().filter(|n| n.1.pic == Some(pic));
    its.map(|(i, n)| Mark {
        id: n.id,
        k: i + 1,
        words: n.pin.text.clone(),
    })
    .collect()
}

/// A picture of the set: the view it is, or is to be, taken from, and what its file shows (none:
/// there is no file yet).
#[derive(Clone, Debug)]
pub struct Taken {
    pub pic: Pic,
    pub view: View,
    pub target: [f64; 3],
    pub shows: Option<Vec<Mark>>,
}

impl Taken {
    /// Why its file is not the picture of its pins as they are `now`; none when it is.
    pub fn late(&self, now: &[Mark]) -> Option<String> {
        let Some(then) = &self.shows else {
            return Some("not taken yet".into());
        };
        if then == now {
            return None;
        }
        let before = |m: &Mark| then.iter().find(|t| t.id == m.id);
        let pins = |of: Vec<usize>| {
            let s = if of.len() == 1 { "" } else { "s" };
            (!of.is_empty()).then(|| format!("pin{s} {}", ranges(&of)))
        };
        let of = |f: &dyn Fn(&Mark) -> bool| now.iter().filter(|m| f(m)).map(|m| m.k).collect();
        let added = pins(of(&|m| before(m).is_none()));
        let moved = pins(of(&|m| before(m).is_some_and(|t| t.k != m.k)));
        let old = now.iter().filter_map(|m| before(m).filter(|t| t.k != m.k));
        let old = ranges(&old.map(|t| t.k).collect::<Vec<_>>());
        let reworded = now
            .iter()
            .any(|m| before(m).is_some_and(|t| t.words != m.words));
        let gone = then.iter().any(|t| now.iter().all(|m| m.id != t.id));
        let why = [
            added.map(|p| format!("taken before {p} came in")),
            moved.map(|p| format!("it has {p} as {old}")),
            reworded.then(|| "taken before the words were changed".to_string()),
            gone.then(|| "it has a pin that is no longer one of its own".to_string()),
        ];
        let why: Vec<String> = why.into_iter().flatten().collect();
        Some(format!("out of date: {}", why.join("; ")))
    }
}

/// Numbers in order, a run of them by its ends: `1, 4 to 9`.
fn ranges(ks: &[usize]) -> String {
    let mut runs: Vec<[usize; 2]> = Vec::new();
    for &k in ks {
        match runs.last_mut() {
            Some(r) if r[1] + 1 == k => r[1] = k,
            _ => runs.push([k, k]),
        }
    }
    let one = |[a, b]: &[usize; 2]| match a == b {
        true => a.to_string(),
        false => format!("{a} to {b}"),
    };
    runs.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// How near its eye a shared picture shows a pin [m], and how far inside its edges [share of its
/// width and height] (choices: the pin's surroundings large enough to be told).
const SHARED_NEAR: f64 = 300.0;
const SHARED_MARGIN: f32 = 0.1;

/// Whether a picture from `view` shows the ground point `p` well enough to be its picture.
pub fn shows(view: &View, p: [f64; 3]) -> bool {
    let lens = super::lens(view, 1.0);
    let far = (0..3).map(|i| (p[i] - view.eye[i]).powi(2)).sum::<f64>();
    let inside = lens.rect.shrink2(SHARED_MARGIN * lens.rect.size());
    far.sqrt() <= SHARED_NEAR && lens.point(p).is_some_and(|q| inside.contains(q))
}

/// What a pin without words has in their place.
pub const BARE: &str = "(pin)";

/// A note's words, a bare pin's `BARE`.
pub fn words(pin: &Pin) -> &str {
    if pin.text.is_empty() {
        BARE
    } else {
        &pin.text
    }
}

/// The lines of note `k` of the set `base`, seen in the picture `of` (none: no picture), which is
/// `late` in some way. Its pixel, distance and view are that picture's.
pub fn note_lines(
    base: &str,
    k: usize,
    n: &Dropped,
    of: Option<&Taken>,
    late: Option<&str>,
) -> Vec<String> {
    let [x, y, z] = n.ground;
    let (view, target) = of.map_or((&n.view, n.target), |s| (&s.view, s.target));
    let eye = view.eye;
    let far = (0..3)
        .map(|i| (n.ground[i] - eye[i]).powi(2))
        .sum::<f64>()
        .sqrt();
    let hit = Ground::Hit([x, y, z], far);
    let taken = of.map_or(String::new(), |t| {
        format!("picture {} | ", t.pic.file(base))
    });
    let shared = of.filter(|t| matches!(t.pic, Pic::Pins(_)));
    let seen = shared.and_then(|_| super::lens(view, 1.0).point(n.ground));
    let pin = Pin {
        text: words(&n.pin).into(),
        px: seen.map_or(n.pin.px, |p| [p.x, p.y]),
    };
    // (`--shots`: the car, which it hides, on the note's ground, where the scene is then
    // read; heading the way the camera looks.)
    let yaw = (eye[2] - target[2]).atan2(target[0] - eye[0]).to_degrees();
    // (A line's own picture, whatever picture the note shares.)
    let repro = format!("{base}-note-{k}-repro.png");
    let mut out = vec![
        crate::notes::note_line(k, &pin, view.size, &hit),
        format!("note {k} place: {}", n.place.line()),
    ];
    out.extend(n.place.latlon.map(|at| crate::notes::lat_lng_line(k, at)));
    out.push(
        format!(
            "note {k} view: {taken}eye {} | target {} | shots line {} {},{},{},free look {},{}",
            xyz(eye),
            xyz(target),
            repro,
            f2(x),
            f2(z),
            f2(yaw),
            xyz(eye),
            xyz(target)
        ),
    );
    if let Some(late) = late {
        out.push(format!("note {k} picture: {late}"));
    }
    if let Some(d) = n.building {
        out.push(format!(
            "note {k} building: the ray passed through a building {d:.1} m before the ground"
        ));
    }
    out
}

/// What the head of a set's file says.
#[derive(Clone, Debug, Default)]
pub struct Head {
    pub taken: String,
    pub scene: String,
    /// Id, name, version and length [m].
    pub course: Option<(String, String, String, f64)>,
    pub size: [u32; 2],
    pub quality: String,
    pub fps: f64,
    pub problems: Vec<String>,
}

/// The set's file: a `key: value` a line.
pub fn set_text(base: &str, head: &Head, notes: &[Dropped], pics: &[Taken]) -> String {
    let course = match &head.course {
        Some((id, name, version, m)) => format!(
            "{} | {} | version {version} | {:.2} km",
            field(id),
            field(name),
            m / 1000.0
        ),
        None => NONE.into(),
    };
    let mut s = String::new();
    for (k, v) in [
        ("kind", "course map".to_string()),
        ("taken", head.taken.clone()),
        ("version", env!("CARGO_PKG_VERSION").to_string()),
        ("scene", head.scene.clone()),
        ("course", course),
        ("window", format!("{}x{}", head.size[0], head.size[1])),
        ("quality", head.quality.clone()),
        ("fps", format!("{:.0}", head.fps)),
    ] {
        s += &format!("{k}: {v}\n");
    }
    for p in &head.problems {
        s += &format!("problem: {}\n", one_line(p));
    }
    let find = |p: Option<Pic>| pics.iter().position(|t| Some(t.pic) == p);
    let late: Vec<Option<String>> = pics.iter().map(|t| t.late(&marks(notes, t.pic))).collect();
    let block = |(i, n): (usize, &Dropped)| {
        let at = find(n.pic);
        let why = at.and_then(|a| late[a].clone());
        lines_of(base, i, n, pics, why).join("\n")
    };
    let blocks: Vec<String> = notes.iter().enumerate().map(block).collect();
    crate::notes::notes_text(&s, &blocks)
}

/// The picture note `n` was in before the one it is to have, with its pin there.
fn had<'a>(n: &Dropped, pics: &'a [Taken]) -> Option<(Pic, &'a Mark)> {
    let was = pics.iter().find(|t| Some(t.pic) == n.was)?;
    Some((was.pic, was.shows.as_ref()?.iter().find(|m| m.id == n.id)?))
}

/// The lines of note `n`, the `i`th from 0, whose picture is `late`.
fn lines_of(base: &str, i: usize, n: &Dropped, pics: &[Taken], mut late: Option<String>) -> Vec<String> {
    // (Until its own is taken, the picture it was in has it.)
    if let (Some(why), Some((pic, m))) = (late.as_mut(), had(n, pics)) {
        *why += &format!(": it is pin {} of {}", m.k, pic.file(base));
    }
    let of = pics.iter().find(|t| Some(t.pic) == n.pic);
    note_lines(base, i + 1, n, of, late.as_deref())
}

/// Note `i` (from 0) alone, to be told of: its lines as the set's file has them, and the picture
/// there is of it, its own or until then the one it was in.
pub fn alone(base: &str, i: usize, notes: &[Dropped], pics: &[Taken]) -> (Vec<String>, Option<Pic>) {
    let n = &notes[i];
    let own = pics.iter().find(|t| Some(t.pic) == n.pic);
    let late = own.and_then(|t| t.late(&marks(notes, t.pic)));
    let there = own.filter(|t| t.shows.is_some()).map(|t| t.pic);
    let there = there.or_else(|| had(n, pics).map(|h| h.0));
    (lines_of(base, i, n, pics, late), there)
}

/// A note as its set's file has it.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(not(test), allow(dead_code))] // (for the readers of a set; the game writes them)
pub struct ReadNote {
    pub n: usize,
    pub ground: [f64; 3],
    pub km: Option<f64>,
    pub off: Option<f64>,
    pub way: Option<String>,
    pub street: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub text: String,
    /// Why its picture is not as the note is (`Taken::late`); none when it is.
    pub picture: Option<String>,
}

/// The notes of a set's file, in order. Lines of no note, and a note without its ground, are
/// passed over.
#[cfg_attr(not(test), allow(dead_code))]
pub fn read_set(text: &str) -> Vec<ReadNote> {
    let mut out: Vec<ReadNote> = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(": ") else {
            continue;
        };
        let mut words = key.split(' ');
        let (Some("note"), Some(n)) = (words.next(), words.next().and_then(|n| n.parse().ok()))
        else {
            continue;
        };
        match words.next() {
            // `pixel X,Y of WxH; ground x,y,z (D m from the camera); TEXT`
            None => {
                let mut parts = value.splitn(3, "; ").skip(1);
                let (Some(ground), Some(words)) = (parts.next(), parts.next()) else {
                    continue;
                };
                let at = ground.trim_start_matches("ground ").split(' ').next();
                let at: Vec<f64> = at
                    .into_iter()
                    .flat_map(|p| p.split(','))
                    .filter_map(|v| v.parse().ok())
                    .collect();
                if let [x, y, z] = at[..] {
                    out.push(ReadNote {
                        n,
                        ground: [x, y, z],
                        text: words.to_string(),
                        ..ReadNote::default()
                    });
                }
            }
            Some("place") => {
                let Some(note) = out.iter_mut().find(|o| o.n == n) else {
                    continue;
                };
                for f in value.split(" | ") {
                    let after = |head: &str| f.strip_prefix(head);
                    if let Some(km) = after("km ") {
                        note.km = km.parse().ok();
                    } else if let Some(way) = after("way ") {
                        note.way = (way != NONE).then(|| way.to_string());
                    } else if let Some(street) = after("street ") {
                        note.street = (street != NONE).then(|| street.to_string());
                    } else if let Some((lat, lon)) =
                        after("lat ").and_then(|l| l.split_once(" lon "))
                    {
                        (note.lat, note.lon) = (lat.parse().ok(), lon.parse().ok());
                    } else if let Some(off) = f.strip_suffix(" m off") {
                        note.off = off.parse().ok();
                    }
                }
            }
            Some("picture") => {
                if let Some(note) = out.iter_mut().find(|o| o.n == n) {
                    note.picture = Some(value.to_string());
                }
            }
            Some(_) => {}
        }
    }
    out
}

/// How far before `ground` the straight line from `eye` to it first goes through one of
/// `buildings`, inside its footprint and below its roof's top [m]. (Its walls are taken up to
/// the ridge: a ray just over the eaves of a pitched roof counts. Shelters, open under their
/// roof, and rocks do not.)
pub fn through_building<'a>(
    eye: [f64; 3],
    ground: [f64; 3],
    buildings: impl Iterator<Item = &'a Building>,
) -> Option<f64> {
    let d: [f64; 3] = std::array::from_fn(|i| ground[i] - eye[i]);
    let far = d.iter().map(|v| v * v).sum::<f64>().sqrt();
    let mut first = f64::INFINITY;
    for b in buildings {
        if matches!(b.roof, roof::SHELTER | roof::ROCK) || b.pts.len() < 3 {
            continue;
        }
        let top = b.floor + b.height + b.roof_h;
        // (From where the line is under the roof's top to the ground.)
        let under = if eye[1] <= top {
            0.0
        } else if d[1] < 0.0 {
            (top - eye[1]) / d[1]
        } else {
            continue;
        };
        if under > 1.0 {
            continue;
        }
        let at = |t: f64| [eye[0] + t * d[0], eye[2] + t * d[2]];
        if inside(&b.pts, at(under)) {
            first = first.min(under);
            continue;
        }
        for (i, p) in b.pts.iter().enumerate() {
            let q = b.pts[(i + 1) % b.pts.len()];
            let e = [q[0] - p[0], q[1] - p[1]];
            let den = d[0] * e[1] - d[2] * e[0];
            if den.abs() < 1e-12 {
                continue;
            }
            let o = [p[0] - eye[0], p[1] - eye[2]];
            let t = (o[0] * e[1] - o[1] * e[0]) / den;
            let u = (o[0] * d[2] - o[1] * d[0]) / den;
            if (0.0..=1.0).contains(&u) && (under..=1.0).contains(&t) {
                first = first.min(t);
            }
        }
    }
    first.is_finite().then(|| (1.0 - first) * far)
}

/// Whether `p` is inside the polygon `pts`.
fn inside(pts: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut odd = false;
    for (i, a) in pts.iter().enumerate() {
        let b = pts[(i + 1) % pts.len()];
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            odd = !odd;
        }
    }
    odd
}

/// `M7_COURSE_MAP_NOTES`: `KM,text;KM,text`. An entry without a distance or a text is told
/// of, by itself.
pub fn parse_script(v: &str) -> Result<Vec<(f64, String)>, String> {
    v.split(';')
        .filter(|e| !e.trim().is_empty())
        .map(|e| {
            let wrong = || format!("\"{}\" is not KM,text", e.trim());
            let (km, text) = e.split_once(',').ok_or_else(wrong)?;
            let km: f64 = km.trim().parse().map_err(|_| wrong())?;
            let text = one_line(text);
            if !km.is_finite() || text.is_empty() {
                return Err(wrong());
            }
            Ok((km, text))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course_map::tests::resolved;
    use bevy::math::DQuat;

    fn view() -> View {
        View {
            eye: [100.0, 60.0, -200.0],
            rot: DQuat::IDENTITY,
            fov_y: 1.0,
            aspect: 16.0 / 9.0,
            rect: [0.0, 0.0, 1600.0, 900.0],
            size: [1600, 900],
        }
    }

    fn dropped(ground: [f64; 3], place: Whereabouts, text: &str) -> Dropped {
        Dropped {
            id: 0,
            pin: Pin {
                px: [800.0, 450.4],
                text: text.into(),
            },
            ground,
            view: view(),
            target: [130.0, 60.0, -200.0],
            place,
            building: None,
            pic: None,
            was: None,
        }
    }

    /// A set written and read back: every line is a `key: value`, and each note comes back
    /// with its ground, its place on the course and its words.
    #[test]
    fn a_set_is_read_back_as_written() {
        let on = Whereabouts {
            course: Some(("coast".into(), 24_105.4, 3.2, MAIN.into())),
            street: Some("Via Roma".into()),
            latlon: Some([38.038315, 14.020064]),
        };
        let mut a = dropped(
            [-68623.05, 2.95, -36567.98],
            on,
            "cone missing; at: the fork",
        );
        a.building = Some(14.23);
        let off = dropped([5.0, -0.5, 7.25], Whereabouts::default(), "no course here");
        let head = Head {
            taken: "2026-12-25 10:40:02 +01:00".into(),
            scene: "world".into(),
            course: Some(("coast".into(), "A | B".into(), "abc".into(), 24_310.0)),
            size: [1600, 900],
            quality: "high".into(),
            fps: 60.2,
            problems: vec!["the ground at km 3 was not read in 20 s".into()],
        };
        // (The first has its picture to come; the second has none, as in a browser.)
        a.pic = Some(Pic::Note(1));
        let its = Taken {
            pic: Pic::Note(1),
            view: a.view.clone(),
            target: a.target,
            shows: None,
        };
        let text = set_text("shot-1", &head, &[a, off], &[its]);
        println!("{text}");
        for l in text.lines() {
            assert!(l.contains(": "), "{l:?}");
        }
        for want in [
            "kind: course map\n",
            "\ncourse: coast | A / B | version abc | 24.31 km\n",
            "\nwindow: 1600x900\n",
            "\nnotes: 2\n",
            "\nnote 1: pixel 800,450 of 1600x900; ground -68623.05,2.95,-36567.98 (",
            "\nnote 1 place: course coast | km 24.105 | 3.2 m off | way main | street Via Roma | lat 38.038315 lon 14.020064\n",
            "\nnote 1 lat lng: 38.038315, 14.020064\n",
            "\nnote 1 view: picture shot-1-note-1.png | eye 100.00,60.00,-200.00 | target 130.00,60.00,-200.00 | shots line shot-1-note-1-repro.png -68623.05,-36567.98,0.00,free look 100.00,60.00,-200.00,130.00,60.00,-200.00\n",
            "\nnote 1 picture: not taken yet\n",
            "\nnote 1 building: the ray passed through a building 14.2 m before the ground\n",
            "\nnote 2 place: course none | street none\n",
        ] {
            assert!(text.contains(want), "{want:?}");
        }
        let read = read_set(&text);
        assert_eq!(
            read,
            [
                ReadNote {
                    n: 1,
                    ground: [-68623.05, 2.95, -36567.98],
                    km: Some(24.105),
                    off: Some(3.2),
                    way: Some("main".into()),
                    street: Some("Via Roma".into()),
                    lat: Some(38.038315),
                    lon: Some(14.020064),
                    text: "cone missing; at: the fork".into(),
                    picture: Some("not taken yet".into()),
                },
                ReadNote {
                    n: 2,
                    ground: [5.0, -0.5, 7.25],
                    text: "no course here".into(),
                    ..ReadNote::default()
                }
            ]
        );
        assert_eq!(read_set(&set_text("s", &Head::default(), &[], &[])), []);
    }

    /// A pin without words says so in the file; a set without files names no pictures.
    #[test]
    fn a_bare_pin_and_a_set_without_files() {
        let bare = dropped([5.0, -0.5, 7.25], Whereabouts::default(), "");
        let text = set_text("", &Head::default(), &[bare], &[]);
        assert_eq!(read_set(&text)[0].text, BARE);
        assert!(!text.contains("picture"), "{text}");
        assert!(text.contains("\nnote 1 view: eye "), "{text}");
    }

    /// The main way's own points are its; a point well down another way in has that one's
    /// name; far from all of them there is none.
    #[test]
    fn a_point_is_on_the_way_nearest_to_it() {
        let r = resolved();
        let main = r.main_way();
        for m in [-3.0, 100.0, 5000.0, r.length() - 20.0] {
            assert_eq!(way_at(&r, &main, r.point_at(m).unwrap().0), MAIN, "{m}");
        }
        let mut named = 0;
        for w in &r.ins[1..] {
            // (Its point farthest from the main way.)
            let far = |p: &[f64; 2]| main.nearest(*p).unwrap().1;
            let p = w.path.pts.iter().max_by(|a, b| far(a).total_cmp(&far(b)));
            let p = *p.unwrap();
            assert!(far(&p) > 1.0, "{}", w.name);
            assert_eq!(way_at(&r, &main, p), field(&w.name));
            named += 1;
        }
        assert!(named > 0);
        let p = r.point_at(9000.0).unwrap().0;
        let (x, z) = (p[0], p[1]);
        let away = [[x, z - 5000.0], [x, z + 5000.0]];
        let lost = away.iter().filter(|p| way_at(&r, &main, **p) == NONE);
        assert!(lost.count() > 0);
    }

    fn house(x: f64, floor: f64) -> Building {
        Building {
            pts: vec![[x, -5.0], [x, 5.0], [x + 10.0, 5.0], [x + 10.0, -5.0]],
            foot: floor - 1.0,
            floor,
            height: 6.0,
            roof: roof::GABLE,
            roof_h: 2.0,
            ridge: 0.0,
            wall_rgb: [0; 3],
            roof_rgb: [0; 3],
            marks: Default::default(),
        }
    }

    /// A ray 45 degrees down through a house of 8 m: from the face it comes in by, or the
    /// height of the ridge inside; one over the roof, and one beside the house, miss it.
    #[test]
    fn a_ray_through_a_house_says_how_far_before_the_ground() {
        let near = |a: Option<f64>, b: f64| assert!((a.unwrap() - b).abs() < 1e-9, "{a:?} {b}");
        let r2 = std::f64::consts::SQRT_2;
        let eye = [0.0, 20.0, 0.0];
        let down = [20.0, 0.0, 0.0];
        // Its near face at x = 14, 6 m up.
        near(
            through_building(eye, down, [house(14.0, 0.0)].iter()),
            6.0 * r2,
        );
        // Over the near half of the roof, down through the ridge's height at x = 12.
        near(
            through_building(eye, down, [house(5.0, 0.0)].iter()),
            8.0 * r2,
        );
        // The first of two.
        let both = [house(14.0, 0.0), house(5.0, 0.0)];
        near(through_building(eye, down, both.iter()), 8.0 * r2);
        // Over it, beside it, past the ground point; a shelter.
        for (eye, ground) in [
            (eye, [40.0, 0.0, 0.0]),
            ([0.0, 20.0, 9.0], [20.0, 0.0, 9.0]),
            (eye, [2.0, 0.0, 0.0]),
        ] {
            assert_eq!(
                through_building(eye, ground, [house(5.0, 0.0)].iter()),
                None
            );
        }
        let mut shelter = house(14.0, 0.0);
        shelter.roof = roof::SHELTER;
        assert_eq!(through_building(eye, down, [shelter].iter()), None);
    }

    #[test]
    fn the_scripts_notes() {
        assert_eq!(
            parse_script("0.3,first; 24.1 , by, the finish ;"),
            Ok(vec![(0.3, "first".into()), (24.1, "by, the finish".into())])
        );
        assert_eq!(parse_script(""), Ok(vec![]));
        for wrong in ["x,text", "1.0", "1.0, ", "nan,text"] {
            assert!(parse_script(wrong).unwrap_err().contains("KM,text"));
        }
    }
}

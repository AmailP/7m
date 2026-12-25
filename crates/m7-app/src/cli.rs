//! The command line: one list of every option, `all()`: the game's own in the table
//! `OPTIONS`, and the cars' option flags (`--paint`, `--tyres`, ...) from the cars'
//! descriptors (`cars::options::Flag`: a car's flag, its value names, its help lines and
//! its example are written with the car, never here). The same list checks the arguments
//! before the game starts (`check`: an unknown option, a missing value or a bad value is
//! an error, never ignored) and writes `--help` (`help_text`), so the two cannot drift
//! apart. The names an option accepts come from the code that reads them (the car list,
//! the scene list, the palette, the drawer's tabs, ...), not from a copy here.
//!
//! Checks that need the game's world (an `--at` place name on a road scene, a `--setup`
//! name, a road scene's file) are made when the world is built, in `main`, and fail the
//! same way (`fail`).

use crate::cars::options::{self, Flag};
use crate::cars::CarKind;
use crate::scene::SceneId;

/// What an option takes after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    /// Nothing: a switch.
    Nothing,
    /// One value, always the next argument (`--at -120,40` too: a value may start with `-`).
    Value(&'static str),
    /// Two values, the next two arguments (`--export-car paciosa paciosa.glb`): `Opt::check`
    /// checks the first, the second is the file written (`output_file`).
    ValueAndFile(&'static str, &'static str),
    /// An optional value: the next argument unless it starts with `--`.
    Optional(&'static str),
}

/// One command-line option.
pub struct Opt {
    pub name: &'static str,
    /// A short form (`-h`), if any.
    pub short: Option<&'static str>,
    pub takes: Takes,
    /// The heading it is listed under in `--help`.
    pub group: Group,
    /// What it does (lines of the help).
    pub about: &'static str,
    /// The values it accepts, as the help lists them (empty: see `about`).
    pub values: fn() -> String,
    /// The default when the option is not given (empty: none worth naming).
    pub default: &'static str,
    /// Another option it only works with (`--raw` with `--replay`).
    pub needs: Option<&'static str>,
    /// Checks a value (`Takes::Value`, `Takes::Optional`, the first of
    /// `Takes::ValueAndFile`): `Err` says what is wrong.
    pub check: fn(&str) -> Result<(), String>,
    /// A whole example command line, without the leading `7m`.
    pub example: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Start,
    Car,
    Window,
    Controls,
    Shots,
    Bench,
    Tools,
    Info,
}

impl Group {
    const ALL: [Group; 8] = [
        Group::Start,
        Group::Car,
        Group::Window,
        Group::Controls,
        Group::Shots,
        Group::Bench,
        Group::Tools,
        Group::Info,
    ];
    fn title(self) -> &'static str {
        match self {
            Group::Start => "WHERE AND HOW TO START",
            Group::Car => "THE CAR'S OPTIONS FOR THIS RUN",
            Group::Window => "WINDOW, GRAPHICS AND PANELS",
            Group::Controls => "CONTROLLERS, WHEEL AND LIVE TUNING",
            Group::Shots => "SCREENSHOTS (render offscreen, save, exit)",
            Group::Bench => "FRAME-RATE BENCH (--bench and its options)",
            Group::Tools => "TOOLS (run, print and exit; no game window)",
            Group::Info => "INFORMATION",
        }
    }
}

fn none() -> String {
    String::new()
}
fn any(_: &str) -> Result<(), String> {
    Ok(())
}
fn not_empty(v: &str) -> Result<(), String> {
    if v.trim().is_empty() {
        Err("an empty value".into())
    } else {
        Ok(())
    }
}

/// The file a model is written to: named as one, so that two values given the wrong way
/// round, or a forgotten one, are found here.
fn output_file(v: &str) -> Result<(), String> {
    if v.to_ascii_lowercase().ends_with(".glb") {
        Ok(())
    } else {
        Err("the file to write must end in .glb".into())
    }
}

/// `v` is one of `names` (compared as the option's reader compares).
fn one_of(v: &str, names: &[String], ok: bool) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("'{v}' is not one of: {}", names.join(", ")))
    }
}

// (No trimming: the readers parse the value as it is, so a check that trimmed would pass
// " 600" and the reader would then ignore it.)
fn number(v: &str) -> Result<f64, String> {
    v.parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("'{v}' is not a number"))
}
fn positive(v: &str) -> Result<(), String> {
    match number(v)? {
        x if x > 0.0 => Ok(()),
        _ => Err(format!("'{v}' is not a number above 0")),
    }
}
fn not_negative(v: &str) -> Result<(), String> {
    match number(v)? {
        x if x >= 0.0 => Ok(()),
        _ => Err(format!("'{v}' is not a number of 0 or more")),
    }
}
/// `--keys`: frames and functions (`input::keys_of`).
fn keys(v: &str) -> Result<(), String> {
    crate::input::keys_of(v).map(|_| ())
}
fn whole(v: &str) -> Result<(), String> {
    v.parse::<u32>()
        .map(|_| ())
        .map_err(|_| format!("'{v}' is not a whole number of 0 or more"))
}
/// `n` numbers separated by commas (any of the counts in `n`; spaces round each are
/// allowed, as their readers trim them).
fn numbers(v: &str, n: &[usize]) -> Result<Vec<f64>, String> {
    let parts: Vec<&str> = v.split(',').collect();
    let want = n
        .iter()
        .map(|k| k.to_string())
        .collect::<Vec<_>>()
        .join(" or ");
    if !n.contains(&parts.len()) {
        return Err(format!(
            "'{v}' has {} comma-separated numbers, not {want}",
            parts.len()
        ));
    }
    parts.iter().map(|p| number(p.trim())).collect()
}

// --- the names each option accepts, from the code that reads them -----------------------

pub fn car_names() -> Vec<String> {
    CarKind::ALL.iter().map(|k| k.key().to_string()).collect()
}
pub fn scene_names() -> Vec<String> {
    SceneId::PLAYED.iter().map(|s| s.key().to_string()).collect()
}
fn reverse_view_names() -> Vec<String> {
    crate::camera::ReverseView::ALL
        .iter()
        .map(|r| r.key().to_string())
        .collect()
}

fn quality_names() -> Vec<String> {
    let mut v: Vec<String> = crate::quality::Preset::ALL
        .iter()
        .map(|p| p.name().to_string())
        .collect();
    v.push("auto".into());
    v
}
/// `--camera` names (`camera_from_name`).
pub const CAMERAS: [&str; 5] = ["chase", "cockpit", "orbit", "top", "high"];
/// `--body` names (`body_from_name`).
pub const BODIES: [&str; 3] = ["solid", "translucent", "frame"];
fn window_names() -> Vec<String> {
    crate::telemetry::WINDOWS
        .iter()
        .map(|v| v.to_string())
        .collect()
}
/// The drawer's tabs, then the groups of figures in them (`controls::figures::GROUPS`).
fn drawer_names() -> Vec<String> {
    let groups = crate::controls::figures::GROUPS.iter().map(|g| g.key());
    let tabs = crate::drawer::Tab::all().into_iter().map(|t| t.key());
    tabs.chain(groups).map(str::to_string).collect()
}
fn view_counts() -> Vec<String> {
    (1..=crate::views::MAX).map(|n| n.to_string()).collect()
}
fn vehicle_names() -> Vec<String> {
    crate::vehicles::VehicleKind::ALL
        .iter()
        .map(|k| k.name().to_string())
        .collect()
}

/// `--views N`: 1 to `views::MAX`.
pub fn views_from_text(v: &str) -> Option<usize> {
    let n: usize = v.parse().ok()?;
    (1..=crate::views::MAX).contains(&n).then_some(n)
}

/// `--camera NAME`: the camera mode and whether it is the high top view.
pub fn camera_from_name(name: &str) -> Option<(crate::camera::CamMode, bool)> {
    use crate::camera::CamMode;
    Some(match name {
        "chase" => (CamMode::Chase, false),
        "cockpit" => (CamMode::Cockpit, false),
        "orbit" => (CamMode::Orbit, false),
        "top" => (CamMode::TopDown, false),
        "high" => (CamMode::TopDown, true),
        _ => return None,
    })
}

/// `--body NAME`.
pub fn body_from_name(name: &str) -> Option<crate::car_view::BodyMode> {
    use crate::car_view::BodyMode;
    Some(match name {
        "solid" => BodyMode::Solid,
        "translucent" => BodyMode::Translucent,
        "frame" => BodyMode::FrameOnly,
        _ => return None,
    })
}

/// `--size WxH` (the window at least 320x240).
pub fn size_from(v: &str) -> Option<(u32, u32)> {
    let (w, h) = v.split_once('x')?;
    Some((
        w.trim().parse::<u32>().ok()?.max(320),
        h.trim().parse::<u32>().ok()?.max(240),
    ))
}

/// `--bench-switch S:PRESET,...`: (seconds, preset or `None` for auto).
pub fn bench_switch_from(v: &str) -> Option<Vec<(f64, Option<crate::quality::Preset>)>> {
    v.split(',')
        .map(|e| {
            let (t, q) = e.split_once(':')?;
            let t: f64 = t.trim().parse().ok().filter(|t: &f64| t.is_finite())?;
            let q = q.trim();
            Some((
                t,
                if q == "auto" {
                    None
                } else {
                    Some(crate::quality::Preset::parse(q)?)
                },
            ))
        })
        .collect()
}

/// `--at`'s value as coordinates: `X,Z[,YAW_DEG][,free]` -> (x, z, yaw in degrees, free).
/// `None`: not coordinates (a name or a station).
pub fn at_coords(v: &str) -> Option<Result<(f64, f64, f64, bool), String>> {
    if !v.contains(',') {
        return None;
    }
    let (body, free) = match v.strip_suffix(",free") {
        Some(b) => (b, true),
        None => (v, false),
    };
    Some(numbers(body, &[2, 3]).map(|n| (n[0], n[1], n.get(2).copied().unwrap_or(0.0), free)))
}

/// `--at` names: the start points of each scene, from the scene itself (the lot's own list;
/// a road scene's places, read from its baked file when it is there).
fn at_values() -> String {
    let mut out = String::from(
        "X,Z[,YAW_DEG][,free]: a position in metres; on a road scene on the nearest right-hand\n\
         lane, facing the way closest to YAW_DEG (exactly there with ,free)\n\
         STATION: on a road scene, metres along the route (facing west)\n\
         NAME: one of the scene's names below (case, - and _ as spaces do not matter; on a\n\
         road scene the start of a name will do: castel, finale)",
    );
    for id in SceneId::PLAYED {
        let line = match crate::sim::start_names(id) {
            Ok(names) if names.is_empty() => "(no named start points)".to_string(),
            Ok(names) => names.join(", "),
            Err(e) => format!("(not known here: {e})"),
        };
        out += &format!("\nnames in {}: {line}", id.key());
    }
    out
}

fn setup_values() -> String {
    let dir = crate::control::default_setups_dir();
    CarKind::ALL
        .iter()
        .map(|k| {
            let names = crate::control::setup_names_for(&dir, *k);
            format!(
                "{}: {}",
                k.key(),
                if names.is_empty() {
                    "(none saved)".to_string()
                } else {
                    names.join(", ")
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn scene_values() -> String {
    SceneId::PLAYED
        .iter()
        .map(|s| {
            format!(
                "{}: {}{}",
                s.key(),
                s.label(),
                if s.available() {
                    ""
                } else {
                    " (no bricks on this machine)"
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every option the game reads, bar the cars' option flags (`all` adds those from the
/// cars' descriptors). Add a new option here, with its check and example: the help and the
/// checks follow, and a test fails for an option read in the code but missing from `all`.
pub static OPTIONS: &[Opt] = &[
    // --- where and how to start
    Opt {
        name: "--car",
        short: None,
        takes: Takes::Value("NAME"),
        group: Group::Start,
        about: "Drive this car this run (not saved).",
        values: || car_names().join(", "),
        default: "the car last chosen in the game (car.json); la Scheggia in screenshot and bench runs",
        needs: None,
        check: |v| one_of(v, &car_names(), CarKind::parse(v).is_some()),
        example: "--car piera",
    },
    Opt {
        name: "--scene",
        short: None,
        takes: Takes::Value("NAME"),
        group: Group::Start,
        about: "Start in this scene: the parking lot, or the world, the roads baked in bricks.\n\
                The world is read from this machine (--baked-url, M7_WORLD, assets/world/v11);\n\
                without bricks there 7m stops with an error. The online bricks are chosen on\n\
                the globe (Cmd-G or Ctrl-G, then Space), or by giving their address with --baked-url.",
        values: scene_values,
        default: "lot",
        needs: None,
        check: |v| match SceneId::parse(v).filter(|id| !id.played()) {
            Some(id) => Err(crate::scene::no_file_scene(id)),
            None => one_of(v, &scene_names(), SceneId::parse_played(v).is_some()),
        },
        example: "--scene world",
    },
    Opt {
        name: "--watch-challenges",
        short: None,
        takes: Takes::Nothing,
        group: Group::Start,
        about: "Read the list of challenges and the coast run's file again whenever your copies\n\
                of them change (list.json and coast.json in the challenges folder of your data\n\
                folder): the scene is rebuilt round the car with the boxes, flags and course\n\
                where the files now put them. A run under way is left as it is until it is\n\
                over. Not in the browser.",
        values: none,
        default: "off",
        needs: None,
        check: any,
        example: "--scene world --watch-challenges",
    },
    Opt {
        name: "--at",
        short: None,
        takes: Takes::Value("WHERE"),
        group: Group::Start,
        about: "Start the car there. It stays this run's start: the restart key brings the car\n\
                back to it (in this scene; another scene has its own start).",
        values: at_values,
        default: "the scene's own start",
        needs: None,
        check: |v| match at_coords(v) {
            Some(r) => r.map(|_| ()),
            None => not_empty(v),
        },
        example: "--scene world --at finale",
    },
    Opt {
        name: "--setup",
        short: None,
        takes: Takes::Value("NAME"),
        group: Group::Start,
        about: "Start on a saved setup of this car, or a built-in one (la Scheggia's road: for\n\
                the real roads and keyboard driving; drift: more lock and caster for slides).",
        values: setup_values,
        default: "the car's default setup",
        needs: None,
        check: not_empty,
        example: "--setup drift",
    },
    Opt {
        name: "--driver",
        short: None,
        takes: Takes::Value("NAME"),
        group: Group::Start,
        about: "Drive under this name this run (not saved): the timed run on the coast road keeps\n\
                its records by driver and by car. The records pane sets the saved name.",
        values: none,
        default: "the name last set in the records pane, else Player",
        needs: None,
        check: not_empty,
        example: "--scene world --at lampare --driver Mia",
    },
    Opt {
        name: "--road-roughness",
        short: None,
        takes: Takes::Value("K"),
        group: Group::Start,
        about: "Road surface roughness on the real roads: 0 glass smooth, 1 as baked, 2 twice as rough.",
        values: none,
        default: "1",
        needs: None,
        check: not_negative,
        example: "--scene world --road-roughness 0.5",
    },
    // --- window, graphics and panels
    Opt {
        name: "--quality",
        short: None,
        takes: Takes::Value("Q"),
        group: Group::Window,
        about: "Graphics quality this run. auto picks from the graphics adapter and lowers\n\
                itself when the frame rate stays under 55 fps.",
        values: || quality_names().join(", "),
        default: "the quality last chosen in the drawer, else auto; screenshot and bench runs: auto",
        needs: None,
        check: |v| one_of(v, &quality_names(), v.trim().eq_ignore_ascii_case("auto") || crate::quality::Preset::parse(v).is_some()),
        example: "--quality low",
    },
    Opt {
        name: "--reverse-view",
        short: None,
        takes: Takes::Value("V"),
        group: Group::Window,
        about: "What the chase camera does while reversing, this run: turn round to look the\n\
                way the car goes, rise overhead, or stay behind the car (off: the cockpit's\n\
                driver looks ahead too).",
        values: || reverse_view_names().join(", "),
        default: "the choice last made in the drawer, else turn; screenshot and bench runs: turn",
        needs: None,
        check: |v| one_of(v, &reverse_view_names(), crate::camera::ReverseView::parse(v).is_some()),
        example: "--reverse-view overhead",
    },
    Opt {
        name: "--size",
        short: None,
        takes: Takes::Value("WxH"),
        group: Group::Window,
        about: "Window and screenshot size in pixels (at least 320x240).",
        values: none,
        default: "1600x900",
        needs: None,
        check: |v| size_from(v).map(|_| ()).ok_or_else(|| format!("'{v}' is not WIDTHxHEIGHT, as 1600x900")),
        example: "--size 1280x720",
    },
    Opt {
        name: "--time",
        short: None,
        takes: Takes::Value("TIME"),
        group: Group::Window,
        about: "The sky's date and time this run, Rome time: HH:MM today or\n\
                YYYY-MM-DDTHH:MM. The sky stands still at it; not saved.",
        values: none,
        default: "the clock plus the drawer's time shift; screenshot and bench runs: the clock",
        needs: None,
        check: |v| {
            crate::sky_clock::parse_time(v, crate::solar::local_hm(crate::sky_clock::now_unix()).0)
                .map(|_| ())
        },
        example: "--time 16:46",
    },
    Opt {
        name: "--telemetry",
        short: None,
        takes: Takes::Nothing,
        group: Group::Window,
        about: "Open the telemetry panel at start.",
        values: none,
        default: "closed",
        needs: None,
        check: any,
        example: "--telemetry",
    },
    Opt {
        name: "--telemetry-window",
        short: None,
        takes: Takes::Value("S"),
        group: Group::Window,
        about: "The telemetry panel's time window in seconds.",
        values: || window_names().join(", "),
        default: "30",
        needs: None,
        check: |v| {
            let ok = v.parse::<f64>().is_ok_and(|w| crate::telemetry::WINDOWS.contains(&w));
            one_of(v, &window_names(), ok)
        },
        example: "--telemetry --telemetry-window 60",
    },
    Opt {
        name: "--drawer",
        short: None,
        takes: Takes::Value("TAB"),
        group: Group::Window,
        about: "Open the setup drawer on this tab (records: the records pane), or on a group of figures in one, unfolded.",
        values: || drawer_names().join(", "),
        default: "closed",
        needs: None,
        check: |v| one_of(v, &drawer_names(), drawer_names().iter().any(|n| n == v)),
        example: "--drawer setups",
    },
    Opt {
        name: "--help-overlay",
        short: None,
        takes: Takes::Nothing,
        group: Group::Window,
        about: "Show the help card in a screenshot or bench run too (it is on at a normal start).",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--screenshot help.png --help-overlay",
    },
    Opt {
        name: "--qr-card",
        short: None,
        takes: Takes::Nothing,
        group: Group::Window,
        about: "Show the tuning page's QR code card in a screenshot or bench run too (it is on at a normal start with the control channel open; the card carries the page's key). Does nothing without --control, --control-lan or --control-key.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--screenshot qr.png --control-key my-garage-7 --qr-card",
    },
    Opt {
        name: "--try-card",
        short: None,
        takes: Takes::Value("FILE"),
        group: Group::Window,
        about: "Show a \"Try this\" card over the game at a normal start, with the lines of a text file: the first line is its subtitle, then up to 8 lines (what to look at, which keys). A click closes it, and so do the keys it names. For whoever opens the game for someone else. Not in the browser.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--try-card try.txt",
    },
    Opt {
        name: "--try",
        short: None,
        takes: Takes::Value("LINES"),
        group: Group::Window,
        about: "The same card with up to 8 lines given here, separated by semicolons (added after the file's, with --try-card).",
        values: none,
        default: "",
        needs: None,
        check: not_empty,
        example: "--try \"Brake-hard;Look-left\"",
    },
    Opt {
        name: "--try-card-shot",
        short: None,
        takes: Takes::Nothing,
        group: Group::Window,
        about: "Show the \"Try this\" card in a screenshot run too (it is on at a normal start, off in tool runs and the bench).",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--screenshot try.png --try Look-here --try-card-shot",
    },
    Opt {
        name: "--camera",
        short: None,
        takes: Takes::Value("NAME"),
        group: Group::Window,
        about: "The camera at start: chase, cockpit, orbit, top (45 m above) or high (260 m above).",
        values: || CAMERAS.join(", "),
        default: "chase",
        needs: None,
        check: |v| one_of(v, &CAMERAS.map(String::from), camera_from_name(v).is_some()),
        example: "--camera cockpit",
    },
    Opt {
        name: "--views",
        short: None,
        takes: Takes::Value("N"),
        group: Group::Window,
        about: "For development: split the window into this many views of the car (1 to 4), each with its own camera, HUD and minimap. The first starts in --camera's mode, each next one a mode on; the keys act on the first.",
        values: || view_counts().join(", "),
        default: "1",
        needs: None,
        check: |v| one_of(v, &view_counts(), views_from_text(v).is_some()),
        example: "--views 2",
    },
    Opt {
        name: "--body",
        short: None,
        takes: Takes::Value("MODE"),
        group: Group::Window,
        about: "How the car's body is drawn at start.",
        values: || BODIES.join(", "),
        default: "solid",
        needs: None,
        check: |v| one_of(v, &BODIES.map(String::from), body_from_name(v).is_some()),
        example: "--body translucent",
    },
    Opt {
        name: "--orbit",
        short: None,
        takes: Takes::Value("YAW,PITCH,DIST"),
        group: Group::Window,
        about: "The orbit camera at these angles (degrees) and distance (metres).",
        values: none,
        default: "",
        needs: None,
        check: |v| numbers(v, &[3]).map(|_| ()),
        example: "--orbit 30,15,8",
    },
    Opt {
        name: "--eye",
        short: None,
        takes: Takes::Value("EX,EY,EZ,TX,TY,TZ[,FOV]"),
        group: Group::Window,
        about: "A camera fixed in the car, from the eye to the target (metres, car frame: X\n\
                forwards, Y up, Z right, from mid-wheelbase on the ground), field of view in\n\
                degrees (10 to 120, default 75).",
        values: none,
        default: "",
        needs: None,
        check: |v| numbers(v, &[6, 7]).map(|_| ()),
        example: "--eye 0.2,1.1,-0.35,3,0.9,-0.35,70",
    },
    Opt {
        name: "--top-height",
        short: None,
        takes: Takes::Value("M"),
        group: Group::Window,
        about: "The top camera's height in metres (5 to 3000).",
        values: none,
        default: "45",
        needs: None,
        check: positive,
        example: "--camera top --top-height 120",
    },
    Opt {
        name: "--show-vehicle",
        short: None,
        takes: Takes::Value("KIND[,COLOUR[,body]]"),
        group: Group::Window,
        about: "Park a vehicle 4 m to the car's right; the orbit camera turns round it. COLOUR\n\
                is a palette name (pastel_blue, red, ...) or number; body: without its wheels.",
        values: || vehicle_names().join(", "),
        default: "",
        needs: None,
        check: |v| {
            crate::vehicles::parse_show(v)?;
            match v.split(',').nth(2).map(str::trim) {
                None | Some("body") => Ok(()),
                Some(x) => Err(format!("'{x}' is not body")),
            }
        },
        example: "--show-vehicle berta,ivory --orbit 30,15,8",
    },
    Opt {
        name: "--models",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Window,
        about: "Try car models of one's own: DIR/cars/CAR.glb or DIR/parked/KIND.glb, where\n\
                there is one, takes the place of the game's own file of that car or parked\n\
                kind, in every paint; the rest are the game's. A car's file also gives the same\n\
                car parked, where DIR/parked has none. DIR/people/NAME.glb is a figure for the\n\
                seats in the cars' files, over the game's of that name or beside them. A file\n\
                that breaks the rules stops the run and says why, as does a folder with no\n\
                model in it. The environment variable M7_MODELS=DIR does the same. Desktop\n\
                only.",
        values: || {
            let cars = crate::cars::CarKind::ALL.map(|k| k.key()).join(", ");
            format!("KIND: {}; CAR: {cars}", vehicle_names().join(", "))
        },
        default: "",
        needs: None,
        check: not_empty,
        example: "--models my-models --show-vehicle paciosa,mustard --orbit 30,15,8",
    },
    // --- controllers, wheel, tuning
    Opt {
        name: "--no-ffb",
        short: None,
        takes: Takes::Nothing,
        group: Group::Controls,
        about: "No force feedback (no access to the wheel's HID device).",
        values: none,
        default: "force feedback on when a wheel is found",
        needs: None,
        check: any,
        example: "--no-ffb",
    },
    Opt {
        name: "--pad-debug",
        short: None,
        takes: Takes::Nothing,
        group: Group::Controls,
        about: "Log controller connections, raw axis changes and buttons.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--pad-debug",
    },
    Opt {
        name: "--demo-wheel",
        short: None,
        takes: Takes::Nothing,
        group: Group::Controls,
        about: "Pretend a steering wheel is connected (to look at the wheel's screens without one).",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--demo-wheel --drawer controller",
    },
    Opt {
        name: "--touch",
        short: None,
        takes: Takes::Nothing,
        group: Group::Controls,
        about: "The touch controls (as on the iPad) on a touch screen. A screenshot is drawn at\n\
                2 pixels a point, as on the iPad (--size 2360x1640 is the iPad Air 11-inch's\n\
                screen).",
        values: none,
        default: "off (on iOS always on)",
        needs: None,
        check: any,
        example: "--touch --screenshot ipad.png --size 2360x1640",
    },
    Opt {
        name: "--touch-menu",
        short: None,
        takes: Takes::Nothing,
        group: Group::Controls,
        about: "The touch menu opened 30 frames before the screenshot.",
        values: none,
        default: "closed",
        needs: Some("--touch"),
        check: any,
        example: "--touch --touch-menu --screenshot menu.png --size 2360x1640",
    },
    Opt {
        name: "--results-demo",
        short: None,
        takes: Takes::Value("WHICH"),
        group: Group::Shots,
        about: "A picture of the run's results without driving a run: the test yard's finish\n\
                card (yard: with penalties; yard-clean; yard-record; yard-no-time), a yard run\n\
                under way with its pop-ups (yard-running), the scrub loop's lap card, lap list\n\
                and gap (loop), a visit's summary (summary), the name prompt (prompt), or the\n\
                quit card (quit). Invented times; nothing is saved. Start in the place: --at yard-park or\n\
                --at circuit.",
        values: || crate::results_demo::NAMES.join(", "),
        default: "",
        needs: Some("--screenshot"),
        check: |v| {
            let names: Vec<String> = crate::results_demo::NAMES.map(String::from).to_vec();
            one_of(v, &names, crate::results_demo::parse(v).is_some())
        },
        example: "--car piera --at yard-park --results-demo yard --screenshot card.png --size 1600x900",
    },
    Opt {
        name: "--control",
        short: None,
        takes: Takes::Nothing,
        group: Group::Controls,
        about: "Open the live-tuning control channel on 127.0.0.1: the m7-mcp server's channel and the tuning page (its address, key included, is printed and shown in the game).",
        values: none,
        default: "closed; port 47777 when open",
        needs: None,
        check: any,
        example: "--control",
    },
    Opt {
        name: "--control-port",
        short: None,
        takes: Takes::Value("PORT"),
        group: Group::Controls,
        about: "Open the control channel on this port instead.",
        values: none,
        default: "47777",
        needs: None,
        check: |v| {
            v.parse::<u16>()
                .map(|_| ())
                .map_err(|_| format!("'{v}' is not a port number (0 to 65535)"))
        },
        example: "--control-port 47800",
    },
    Opt {
        name: "--control-lan",
        short: None,
        takes: Takes::Nothing,
        group: Group::Controls,
        about: "Open the control channel and let phones and tablets on the same network open the tuning page (the m7-mcp channel still answers this computer only).",
        values: none,
        default: "this computer only",
        needs: None,
        check: any,
        example: "--control-lan",
    },
    Opt {
        name: "--control-key",
        short: None,
        takes: Takes::Value("KEY"),
        group: Group::Controls,
        about: "Open the control channel with this key for the tuning page instead of a new one each run, so a bookmark keeps working (10 to 64 lowercase letters, digits or '-'; not a word or a name).",
        values: none,
        default: "a new random key each run",
        needs: None,
        check: crate::control_web::check_key,
        example: "--control-key my-garage-7",
    },
    Opt {
        name: "--no-control",
        short: None,
        takes: Takes::Nothing,
        group: Group::Controls,
        about: "Keep the control channel closed (it is anyway unless asked for; kept for old scripts).",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--no-control",
    },
    // --- screenshots
    Opt {
        name: "--screenshot",
        short: None,
        takes: Takes::Value("FILE.png"),
        group: Group::Shots,
        about: "Render offscreen, save a PNG and exit. Set M7_SNAPSHOT_AT_FRAME=999999 to keep\n\
                the window hidden. The car is la Scheggia unless --car; nothing is saved.",
        values: none,
        default: "",
        needs: None,
        check: not_empty,
        example: "--screenshot out.png --car piera --camera cockpit",
    },
    Opt {
        name: "--shots",
        short: None,
        takes: Takes::Value("FILE"),
        group: Group::Shots,
        about: "Many screenshots in one run, one per line of FILE: OUT AT CAMERA [YAW,PITCH,DIST]\n\
                (AT as --at; CAMERA chase, top, high, orbit, left, right) or OUT AT look\n\
                EX,EY,EZ,TX,TY,TZ (a fixed world camera, the car hidden). # starts a comment.",
        values: none,
        default: "",
        needs: None,
        check: not_empty,
        example: "--shots shots.txt --scene world",
    },
    Opt {
        name: "--frames",
        short: None,
        takes: Takes::Value("N"),
        group: Group::Shots,
        about: "Frames to run before the screenshot (after the streamed scene has settled).",
        values: none,
        default: "240",
        needs: None,
        check: whole,
        example: "--screenshot out.png --frames 600",
    },
    Opt {
        name: "--keys",
        short: None,
        takes: Takes::Value("FRAME:FUNCTION,..."),
        group: Group::Shots,
        about: "Press these functions in these frames of the run (counted from its first), as\n\
                their keys would: the names of the keyboard file (next_scene, back_to_start,\n\
                camera, ...). One-shot functions only: a held one (the throttle, the\n\
                brake) does nothing. For picture runs that go somewhere first.",
        values: none,
        default: "",
        needs: None,
        check: keys,
        example: "--keys 300:next_scene,900:next_scene --frames 1500",
    },
    Opt {
        name: "--autodrive",
        short: None,
        takes: Takes::Nothing,
        group: Group::Shots,
        about: "The car drives itself (screenshots in motion; the bench always does).",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--screenshot out.png --autodrive --frames 900",
    },
    Opt {
        name: "--autodrive-reverse",
        short: None,
        takes: Takes::Nothing,
        group: Group::Shots,
        about: "The car selects reverse and backs straight up at about 1.5 m/s (pictures of the\n\
                reverse view).",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--screenshot out.png --at 26,222,90,free --autodrive-reverse --frames 360",
    },
    Opt {
        name: "--rewind",
        short: None,
        takes: Takes::Value("S"),
        group: Group::Shots,
        about: "Open the telemetry panel, pause 30 frames before the capture and put the replay\n\
                cursor S seconds back.",
        values: none,
        default: "",
        needs: None,
        check: not_negative,
        example: "--screenshot out.png --autodrive --frames 900 --rewind 4",
    },
    // --- bench
    Opt {
        name: "--bench",
        short: None,
        takes: Takes::Optional("S"),
        group: Group::Bench,
        about: "Measure the frame rate for S seconds on autodrive, vsync off, print the report\n\
                and exit (docs/manual.md). Always opens a visible window.",
        values: none,
        default: "30 seconds",
        needs: None,
        check: positive,
        example: "--bench 20 --scene world --quality low",
    },
    Opt {
        name: "--bench-speed",
        short: None,
        takes: Takes::Value("KMH"),
        group: Group::Bench,
        about: "Autodrive's target speed on a road scene (with --bench or --autodrive).",
        values: none,
        default: "50",
        needs: None,
        check: positive,
        example: "--bench --scene world --bench-speed 80",
    },
    Opt {
        name: "--bench-road",
        short: None,
        takes: Takes::Value("NAME"),
        group: Group::Bench,
        about: "Autodrive follows the road of this name, or the one road whose name holds\n\
                it, instead of the main road (with --bench or --autodrive; start on it\n\
                with --at). A name the scene lacks, or held by several, stops the run.",
        values: none,
        default: "the main road",
        needs: None,
        check: |v| {
            if v.trim().is_empty() {
                Err("a road name".into())
            } else {
                Ok(())
            }
        },
        example: "--bench 20 --scene world --bench-road Ruggero --bench-speed 20",
    },
    Opt {
        name: "--bench-off",
        short: None,
        takes: Takes::Value("LIST"),
        group: Group::Bench,
        about: "Switch these features off, comma-separated (to rank their cost).",
        values: || crate::bench::OFF.join(", "),
        default: "",
        needs: Some("--bench"),
        check: |v| {
            for f in v.split(',').map(str::trim).filter(|f| !f.is_empty()) {
                if !crate::bench::OFF.contains(&f) {
                    return Err(format!("'{f}' is not one of: {}", crate::bench::OFF.join(", ")));
                }
            }
            Ok(())
        },
        example: "--bench --bench-off shadows,msaa",
    },
    Opt {
        name: "--bench-stress",
        short: None,
        takes: Takes::Nothing,
        group: Group::Bench,
        about: "The low-end proxy: every frame burns twice the main thread's measured time again.",
        values: none,
        default: "",
        needs: Some("--bench"),
        check: any,
        example: "--bench --bench-stress",
    },
    Opt {
        name: "--bench-load",
        short: None,
        takes: Takes::Value("MS"),
        group: Group::Bench,
        about: "An artificial load: MS milliseconds of busy main thread every frame.",
        values: none,
        default: "0",
        needs: Some("--bench"),
        check: not_negative,
        example: "--bench --bench-load 12",
    },
    Opt {
        name: "--bench-load-for",
        short: None,
        takes: Takes::Value("S"),
        group: Group::Bench,
        about: "That load only for the first S seconds.",
        values: none,
        default: "the whole run",
        needs: Some("--bench"),
        check: not_negative,
        example: "--bench --bench-load 12 --bench-load-for 10",
    },
    Opt {
        name: "--bench-gov-up",
        short: None,
        takes: Takes::Value("S"),
        group: Group::Bench,
        about: "The quality governor steps up after S good seconds (at least 1).",
        values: none,
        default: "120",
        needs: Some("--bench"),
        check: positive,
        example: "--bench --bench-gov-up 10",
    },
    Opt {
        name: "--bench-switch",
        short: None,
        takes: Takes::Value("S:Q,..."),
        group: Group::Bench,
        about: "At S seconds choose quality Q (low, medium, high or auto), as the drawer's row does.",
        values: none,
        default: "",
        needs: Some("--bench"),
        check: |v| {
            bench_switch_from(v)
                .map(|_| ())
                .ok_or_else(|| format!("'{v}' is not S:Q,... with Q low, medium, high or auto"))
        },
        example: "--bench 40 --bench-switch 10:low,20:auto",
    },
    Opt {
        name: "--bench-label",
        short: None,
        takes: Takes::Value("TEXT"),
        group: Group::Bench,
        about: "A label for the report line.",
        values: none,
        default: "",
        needs: Some("--bench"),
        check: any,
        example: "--bench --bench-label before",
    },
    Opt {
        name: "--bench-out",
        short: None,
        takes: Takes::Value("FILE"),
        group: Group::Bench,
        about: "Append the report as one tab-separated line to FILE.",
        values: none,
        default: "",
        needs: Some("--bench"),
        check: not_empty,
        example: "--bench --bench-out bench.tsv",
    },
    Opt {
        name: "--bench-trace",
        short: None,
        takes: Takes::Value("FILE"),
        group: Group::Bench,
        about: "Write every frame's row as tab-separated text to FILE.",
        values: none,
        default: "",
        needs: Some("--bench"),
        check: not_empty,
        example: "--bench --bench-trace frames.tsv",
    },
    Opt {
        name: "--bench-vsync",
        short: None,
        takes: Takes::Nothing,
        group: Group::Bench,
        about: "Keep vsync on.",
        values: none,
        default: "vsync off",
        needs: Some("--bench"),
        check: any,
        example: "--bench --bench-vsync",
    },
    Opt {
        name: "--bench-winit-default",
        short: None,
        takes: Takes::Nothing,
        group: Group::Bench,
        about: "Bevy's own unfocused-window throttling instead of the game's full rate.",
        values: none,
        default: "",
        needs: Some("--bench"),
        check: any,
        example: "--bench --bench-winit-default",
    },
    // --- tools
    Opt {
        name: "--export-vehicle",
        short: None,
        takes: Takes::ValueAndFile("KIND[,COLOUR]", "OUT.glb"),
        group: Group::Tools,
        about: "Write a parked vehicle's model to OUT.glb (glTF binary, which Blender opens): its\n\
                body, glass and wheels as nodes, its colours as materials. COLOUR is a palette\n\
                name (pastel_blue, red, ...) or number. No window.",
        values: || vehicle_names().join(", "),
        default: "",
        needs: None,
        check: |v| {
            crate::vehicles::parse_show(v)?;
            match v.split(',').nth(2) {
                None => Ok(()),
                Some(x) => Err(format!("'{x}' after the colour")),
            }
        },
        example: "--export-vehicle paciosa,mustard paciosa.glb",
    },
    Opt {
        name: "--export-car",
        short: None,
        takes: Takes::ValueAndFile("NAME", "OUT.glb"),
        group: Group::Tools,
        about: "Write a car's own file to OUT.glb, as the game has it: every part a node with its\n\
                pivot, the cabin included, and the driver's view as a camera. No window.",
        values: || car_names().join(", "),
        default: "",
        needs: None,
        check: |v| one_of(v, &car_names(), CarKind::parse(v).is_some()),
        example: "--export-car paciosa paciosa.glb",
    },
    Opt {
        name: "--export-models",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Tools,
        about: "Write every model: DIR/parked/KIND.glb for each parked vehicle (the first palette\n\
                colour) and DIR/cars/NAME.glb for each car. Folders are made as needed; files\n\
                of these names are written again, others stay. No window.",
        values: none,
        default: "",
        needs: None,
        check: not_empty,
        example: "--export-models my-models",
    },
    Opt {
        name: "--selftest",
        short: None,
        takes: Takes::Nothing,
        group: Group::Tools,
        about: "Headless physics and input checks; ends with SELFTEST PASSED (exit 0) or fails (exit 1).",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--selftest",
    },
    Opt {
        name: "--replay",
        short: None,
        takes: Takes::Optional("FILE"),
        group: Group::Tools,
        about: "Headless open-loop replay of a recorded drive's inputs; prints how far the tail got out.",
        values: none,
        default: "the last drive's telemetry.csv",
        needs: None,
        check: any,
        example: "--replay telemetry.csv --raw",
    },
    Opt {
        name: "--raw",
        short: None,
        takes: Takes::Nothing,
        group: Group::Tools,
        about: "Replay with the input aids off.",
        values: none,
        default: "",
        needs: Some("--replay"),
        check: any,
        example: "--replay --raw",
    },
    Opt {
        name: "--bake-world",
        short: None,
        takes: Takes::Value("FILE"),
        group: Group::Tools,
        about: "Bake the world scene's files from a baked scene: for format v10 a world area\n\
                (m7-bake --world), its chunks at low and full geometry as S2 picture objects;\n\
                for v11 the scene's own file (m7-bake --scene), cut into bricks, or a bake of\n\
                chosen bricks (m7-bake --scene NAME --bricks), cut into those. No window.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--bake-world world-busa.m7scene --bake-out tiles",
    },
    Opt {
        name: "--bake-lot",
        short: None,
        takes: Takes::Nothing,
        group: Group::Tools,
        about: "Bake the lot's platform at sea: brick 477d1ac of the northern Adriatic, the sea\n\
                round it and the lot on a deck 90 m up, as a region of scene bricks under\n\
                DIR/v11/ (--bake-out): an empty folder makes a pack of its own, a world folder\n\
                takes it beside its areas (area lot), or into the region that already holds\n\
                bricks in its level-5 cell, in that region's frame. No window.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--bake-lot --bake-out world",
    },
    Opt {
        name: "--bake-top",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Tools,
        about: "Bake the globe's map of a baked world folder: a picture from straight above of\n\
                every tile in it, and of the cells above them, written beside them, with a list\n\
                of them beside each directory (a part per area). DIR: a version folder (holding\n\
                5/) or a folder holding one (v10/), or a finished folder of scene bricks or\n\
                one holding it (v11/, taken first): run it again after any brick is baked anew.\n\
                No window.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--bake-top tiles",
    },
    Opt {
        name: "--top-picture",
        short: None,
        takes: Takes::Value("HOW"),
        group: Group::Tools,
        about: "How the pictures of scene bricks are written: lossless, or jpeg:QUALITY (1 to\n\
                100); then ,SIDE for a smaller side (256, 128 or 64 pixels). The list keeps it;\n\
                the game needs no setting.",
        values: none,
        default: "jpeg:75,512",
        needs: Some("--bake-top"),
        check: |v| crate::globe_top::made_of(v).map(|_| ()),
        example: "--bake-top world --top-picture jpeg:75,256",
    },
    Opt {
        name: "--check-world",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Tools,
        about: "Check a baked world folder, of one area or several: every object its directories\n\
                reach is there under the checksum its parent lists, and nothing is there unlisted.\n\
                DIR: a version folder (holding 5/) or a folder holding one (v10/).",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--check-world tiles",
    },
    Opt {
        name: "--bake-out",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Tools,
        about: "Where --bake-world writes the objects: under DIR/v10/, the folder of the map\n\
                format (one area a folder; --merge-world puts areas together); --bake-lot\n\
                its region, under DIR/v11/.",
        values: none,
        default: "world-out",
        needs: Some("--bake-world or --bake-lot"),
        check: any,
        example: "--bake-world world-busa.m7scene --bake-out tiles",
    },
    Opt {
        name: "--world-format",
        short: None,
        takes: Takes::Value("V"),
        group: Group::Tools,
        about: "The format --bake-world writes: v10, the picture objects (DIR/v10/); v11, the\n\
                scene bricks the game builds the pictures from (DIR/v11/: the map's set in osm/,\n\
                the heights in open/, the brick lists, the index), from the area file and its\n\
                ground as measured beside it (FILE.heights, written by m7-bake\n\
                --scene NAME). A v11 folder may hold bricks already: each border with them\n\
                is measured and reported.",
        values: || "v10, v11".into(),
        default: "v10",
        needs: Some("--bake-world"),
        check: |v| one_of(v, &["v10".into(), "v11".into()], v == "v10" || v == "v11"),
        example: "--bake-world tusa-cefalu.m7scene --bake-out world --world-format v11",
    },
    Opt {
        name: "--check-bricks",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Tools,
        about: "Check a folder of scene bricks (--world-format v11): the index, every list and\n\
                every object they name whole and under its own checksum, the places and the\n\
                licences there. With --against, also against the v10 bake of the same area\n\
                file: every felt tile equal to its\n\
                brick read back, the ground node for node, and every level-15 picture built from\n\
                the bricks equal to the stored one, at low and full geometry; with the build\n\
                times. DIR, V10DIR: a version folder or a folder holding one. No window.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--check-bricks world",
    },
    Opt {
        name: "--against",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Tools,
        about: "The v10 folder --check-bricks compares with.",
        values: none,
        default: "",
        needs: Some("--check-bricks"),
        check: any,
        example: "--check-bricks world --against world",
    },
    Opt {
        name: "--sample",
        short: None,
        takes: Takes::Value("N"),
        group: Group::Tools,
        about: "--check-bricks only N tiles, spread over the area (0: every tile).",
        values: none,
        default: "0",
        needs: Some("--against"),
        check: not_negative,
        example: "--check-bricks world --against world --sample 12",
    },
    Opt {
        name: "--payloads",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Tools,
        about: "--check-bricks also writes each brick's payload before compression into DIR (to\n\
                measure other compressors on them).",
        values: none,
        default: "",
        needs: Some("--against"),
        check: any,
        example: "--check-bricks world --against world --payloads /tmp/payloads",
    },
    Opt {
        name: "--zip-bricks",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Tools,
        about: "Write the scene bricks in DIR (--world-format v11; DIR/v11/ or that folder itself)\n\
                as one zip, --zip-out: a scene pack as one file, which --baked-url and M7_WORLD\n\
                read as they read the folder. The same folder gives the same bytes. No window.",
        values: none,
        default: "",
        needs: Some("--zip-out"),
        check: any,
        example: "--zip-bricks world --zip-out coast.zip",
    },
    Opt {
        name: "--zip-out",
        short: None,
        takes: Takes::Value("FILE"),
        group: Group::Tools,
        about: "The zip --zip-bricks writes (one that is there is replaced).",
        values: none,
        default: "",
        needs: Some("--zip-bricks"),
        check: any,
        example: "--zip-bricks world --zip-out coast.zip",
    },
    Opt {
        name: "--merge-world",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Tools,
        about: "Put the area baked in DIR (--bake-world) into the folder --merge-into names, which\n\
                may hold other areas of the map format: the objects copied, then the level-5\n\
                directories and their lists merged (the area's parts replace its own, the other\n\
                areas' stay) and written last; objects no directory reaches any more deleted;\n\
                the folder checked. DIR is only read. No window.",
        values: none,
        default: "",
        needs: Some("--merge-into"),
        check: any,
        example: "--merge-world world-etna --merge-into world-all",
    },
    Opt {
        name: "--merge-into",
        short: None,
        takes: Takes::Value("DIR"),
        group: Group::Tools,
        about: "The folder --merge-world puts an area into (its v10/ is made if not there).",
        values: none,
        default: "",
        needs: Some("--merge-world"),
        check: any,
        example: "--merge-world world-etna --merge-into world-all",
    },
    Opt {
        name: "--directories-only",
        short: None,
        takes: Takes::Nothing,
        group: Group::Tools,
        about: "With --merge-world: merge the level-5 directories and lists only, into a folder\n\
                holding the bucket's (scripts/publish-world.sh stages them so); no object copied.",
        values: none,
        default: "",
        needs: Some("--merge-world"),
        check: any,
        example: "--merge-world world-etna --merge-into stage --directories-only",
    },
    Opt {
        name: "--where",
        short: None,
        takes: Takes::Optional("FILE"),
        group: Group::Tools,
        about: "List where a recorded drive left the asphalt or hit something: road station,\n\
                side, offset, speed, duration.",
        values: none,
        default: "the last drive's telemetry.csv",
        needs: None,
        check: any,
        example: "--where",
    },
    Opt {
        name: "--baked-url",
        short: None,
        takes: Takes::Value("URL"),
        group: Group::Tools,
        about: "Where the world scene's bricks are read from: an http(s) address, a folder\n\
                or a zip of scene bricks (--zip-bricks). An address is asked from the\n\
                start of the run; without one no host is, until online is chosen on the\n\
                globe.\n\
                The bricks of every area are in one folder, v11/: a bucket's address or a\n\
                folder holding v11/ is read in its v11/, an address ending in /v11 or a folder\n\
                holding the bricks' index.m7i itself as given. Older versions are refused. Wins\n\
                over M7_WORLD (read the same way) and over the game's own bricks.",
        values: none,
        default: "assets/world/v11, here or by the program",
        needs: None,
        check: |v| {
            if let Some(e) = crate::world_fetch::wrong_version(v) {
                return Err(e);
            }
            if let Some(z) = crate::world_fetch::zip(std::path::Path::new(v)) {
                return z.map(|_| ());
            }
            let local = crate::world_fetch::version_root(std::path::Path::new(v));
            if v.starts_with("http://") || v.starts_with("https://") || local.join(m7_scene::bricks::INDEX).is_file() {
                Ok(())
            } else {
                Err(format!(
                    "neither an http(s) address nor a folder or a zip of baked bricks ({} holds no {})",
                    local.display(),
                    m7_scene::bricks::INDEX
                ))
            }
        },
        example: "--baked-url https://bricks.gt.rattonero.com",
    },
    Opt {
        name: "--globe",
        short: None,
        takes: Takes::Optional("LAT,LON,KM[,jump]"),
        group: Group::Tools,
        about: "Start with the world scene's globe open over the game (a beta; in the game Cmd-G\n\
                or Ctrl-G opens it): the earth, the grid of the world's objects and the bricks that exist\n\
                (docs/developing.md). LAT,LON,KM puts\n\
                the camera over a place at a height; with ,jump the car is driven to that place\n\
                at once, as a click and Enter do. Esc closes it.",
        values: none,
        default: "the whole earth, Europe in the middle",
        needs: None,
        check: |v| crate::globe::View::parse_option(v).map(|_| ()),
        example: "--globe 45.885,10.842,12",
    },
    Opt {
        name: "--course-map",
        short: None,
        takes: Takes::Optional("KM[,HEIGHT]"),
        group: Group::Tools,
        about: "Open the course map once the scene is up: the scene from a camera that flies\n\
                free, with the timed run's course drawn on the ground; a click pins a note.\n\
                The camera stands HEIGHT metres over the course at KM, as far behind it, and\n\
                looks at it. With --screenshot the picture is of the map.",
        values: none,
        default: "the car's place along the course (off it: the start), from 120 m",
        needs: None,
        check: |v| crate::course_map::parse_option(v).map(|_| ()),
        example: "--course-map 24.1,120",
    },
    Opt {
        name: "--ffb-test",
        short: None,
        takes: Takes::Nothing,
        group: Group::Tools,
        about: "Open the wheel, pull it left then right (1 s each, 20 %), exit.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--ffb-test",
    },
    Opt {
        name: "--invert",
        short: None,
        takes: Takes::Nothing,
        group: Group::Tools,
        about: "The force test's pulses the other way round.",
        values: none,
        default: "",
        needs: Some("--ffb-test"),
        check: any,
        example: "--ffb-test --invert",
    },
    Opt {
        name: "--ffb-record",
        short: None,
        takes: Takes::Value("FILE"),
        group: Group::Tools,
        about: "While driving, write what the force feedback is given each frame (steering torque,\n\
                speed, steering, rear slip) to FILE, a torque trace for --ffb-trace. Works with\n\
                any controller, without a wheel.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--ffb-record lap.csv",
    },
    Opt {
        name: "--ffb-trace",
        short: None,
        takes: Takes::Value("FILE"),
        group: Group::Tools,
        about: "Replay a torque trace through the force-feedback path into a fake G29 (default\n\
                settings), print the force per frame, a summary and a hash of the forces, exit.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--ffb-trace lap.csv",
    },
    Opt {
        name: "--ffb-strength",
        short: None,
        takes: Takes::Value("X"),
        group: Group::Tools,
        about: "The trace replay's strength (1 = the car's torque 1:1 on the wheel).",
        values: none,
        default: "the default, or the wheel's saved one with --ffb-real",
        needs: Some("--ffb-trace"),
        check: |v| match number(v)? {
            x if (0.0..=crate::ffb::STRENGTH_MAX as f64).contains(&x) => Ok(()),
            _ => Err(format!("between 0 and {}", crate::ffb::STRENGTH_MAX)),
        },
        example: "--ffb-trace lap.csv --ffb-strength 0.2",
    },
    Opt {
        name: "--ffb-real",
        short: None,
        takes: Takes::Nothing,
        group: Group::Tools,
        about: "The trace replay goes to the wheel, a 2 ms sleep a step, with its saved settings\n\
                (force feedback confirmed and on in the game; not while the game has the wheel).\n\
                Stop it with Ctrl-C, which stops the force; ended any other way the wheel\n\
                may keep its last force.",
        values: none,
        default: "",
        needs: Some("--ffb-trace"),
        check: any,
        example: "--ffb-trace lap.csv --ffb-real",
    },
    // --- information
    Opt {
        name: "--help",
        short: Some("-h"),
        takes: Takes::Nothing,
        group: Group::Info,
        about: "This list, and exit.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--help",
    },
    Opt {
        name: "--version",
        short: Some("-V"),
        takes: Takes::Nothing,
        group: Group::Info,
        about: "The version, and exit.",
        values: none,
        default: "",
        needs: None,
        check: any,
        example: "--version",
    },
];

/// An option as the command line lists and checks it: one of `OPTIONS`, or an option
/// flag of the cars (`cars::options::Flag`).
pub struct Listed {
    pub name: &'static str,
    pub short: Option<&'static str>,
    pub takes: Takes,
    pub group: Group,
    pub about: String,
    pub default: String,
    pub needs: Option<&'static str>,
    pub example: String,
    /// The table's entry; None: a flag of the cars' options, read from their descriptors.
    fixed: Option<&'static Opt>,
}

/// `values` joined without repeats, in order.
fn joined(values: impl Iterator<Item = &'static str>, with: &str) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for v in values {
        if !seen.contains(&v) {
            seen.push(v);
        }
    }
    seen.join(with)
}

impl Listed {
    fn fixed(o: &'static Opt) -> Listed {
        Listed {
            name: o.name,
            short: o.short,
            takes: o.takes,
            group: o.group,
            about: o.about.to_string(),
            default: o.default.to_string(),
            needs: o.needs,
            example: o.example.to_string(),
            fixed: Some(o),
        }
    }

    /// The cars' option flag `name`: what each car that has it says about it, in the
    /// table's order (one car: its own words as they are).
    fn flag(name: &'static str) -> Listed {
        let owners = options::flag_owners(name);
        let help = || owners.iter().map(|(_, f)| f.help());
        Listed {
            name,
            short: None,
            takes: match owners[0].1 {
                Flag::Value { value, .. } => Takes::Value(value),
                Flag::Switch { .. } => Takes::Nothing,
            },
            group: Group::Car,
            about: joined(help().map(|h| h.about), "\n"),
            default: joined(help().map(|h| h.default), "; "),
            needs: None,
            example: help().next().map_or("", |h| h.example).to_string(),
            fixed: None,
        }
    }

    /// The values a car flag takes: (car, names) for each car that has it.
    fn flag_values(&self) -> Vec<(CarKind, Vec<String>)> {
        options::flag_owners(self.name)
            .into_iter()
            .filter_map(|(k, f)| match f {
                Flag::Value { names, .. } => Some((k, names(k))),
                Flag::Switch { .. } => None,
            })
            .collect()
    }

    /// The values it accepts, as the help lists them (empty: see `about`). A flag two
    /// cars share: one line per car.
    pub fn values(&self) -> String {
        if let Some(o) = self.fixed {
            return (o.values)();
        }
        let per_car = self.flag_values();
        match per_car.as_slice() {
            [(_, names)] => names.join(", "),
            _ => per_car
                .iter()
                .map(|(k, names)| format!("{}: {}", k.key(), names.join(", ")))
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }

    /// Checks a value: `Err` says what is wrong. A car flag's value must be one that a
    /// car with the flag takes (which car it goes to is settled once the run's car is
    /// known, `cars::options::check_args`).
    pub fn check(&self, v: &str) -> Result<(), String> {
        if let Some(o) = self.fixed {
            return (o.check)(v);
        }
        let taken = options::flag_owners(self.name)
            .iter()
            .any(|(_, f)| matches!(f, Flag::Value { parse, .. } if parse(v).is_some()));
        let per_car = self.flag_values();
        match per_car.as_slice() {
            [(_, names)] => one_of(v, names, taken),
            _ if taken => Ok(()),
            _ => Err(format!(
                "'{v}' is not one of: {}",
                per_car
                    .iter()
                    .map(|(k, names)| format!("{}: {}", k.key(), names.join(", ")))
                    .collect::<Vec<_>>()
                    .join("; ")
            )),
        }
    }
}

/// Every option: the table's, then the cars' option flags (each name once; the help
/// lists them under their own heading, in the cars' order).
pub fn all() -> &'static [Listed] {
    static ALL: std::sync::OnceLock<Vec<Listed>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        OPTIONS
            .iter()
            .map(Listed::fixed)
            .chain(options::flag_names().into_iter().map(Listed::flag))
            .collect()
    })
}

/// Options whose values `--help` reads from files (the baked scenes, the setups folder):
/// a missing value's message does not read them.
const LISTED_FROM_FILES: [&str; 3] = ["--at", "--setup", "--scene"];

/// The option called `name` (long or short form).
pub fn find(name: &str) -> Option<&'static Listed> {
    all()
        .iter()
        .find(|o| o.name == name || o.short == Some(name))
}

/// Edit distance, for "did you mean".
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let cur = row[j + 1];
            row[j + 1] = (prev + (ca != b[j]) as usize).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// The nearest option names to a mistyped one.
fn suggest(name: &str) -> String {
    let mut near: Vec<(usize, &str)> = all()
        .iter()
        .map(|o| (distance(name, o.name), o.name))
        .filter(|(d, n)| *d <= 2 || (name.len() > 3 && n.starts_with(name)))
        .collect();
    near.sort();
    match near.first() {
        Some((_, n)) => format!(" (did you mean {n}?)"),
        None => String::new(),
    }
}

/// An option's argument as the help shows it: `--car NAME`, `--bench [S]`.
fn usage_of(o: &Listed) -> String {
    let short = o.short.map(|s| format!("{s}, ")).unwrap_or_default();
    match o.takes {
        Takes::Nothing => format!("{short}{}", o.name),
        Takes::Value(m) => format!("{short}{} {m}", o.name),
        Takes::ValueAndFile(m, f) => format!("{short}{} {m} {f}", o.name),
        Takes::Optional(m) => format!("{short}{} [{m}]", o.name),
    }
}

/// A wrong command line, with the line to print.
#[derive(Debug, PartialEq, Eq)]
pub struct Wrong(pub String);

/// Check the whole command line (the first argument is the program). Every argument must
/// be a known option, each given once, with its value when it takes one, and the value
/// right; options that only work with another need it.
pub fn check(args: &[String]) -> Result<(), Wrong> {
    let mut seen: Vec<&'static str> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        let Some(o) = find(a) else {
            if let Some((name, value)) = a.split_once('=') {
                if let Some(o) = find(name).filter(|o| o.takes != Takes::Nothing) {
                    return Err(Wrong(format!(
                        "'{a}': write the value after a space: {} {value}",
                        o.name
                    )));
                }
            }
            return Err(Wrong(if a.starts_with('-') {
                format!("unknown option '{a}'{}", suggest(a))
            } else {
                format!(
                    "'{a}' is not an option (values follow their option: --car {a}, not {a} alone)"
                )
            }));
        };
        if seen.contains(&o.name) {
            return Err(Wrong(format!("{} is given twice", o.name)));
        }
        seen.push(o.name);
        let value = match o.takes {
            Takes::Nothing => None,
            Takes::Value(m) | Takes::ValueAndFile(m, _) => match args.get(i) {
                // (a value may start with -, as --at -120,40, but not with --: a mistyped
                // option is not taken for the value before it)
                Some(v) if !v.starts_with("--") => {
                    i += 1;
                    Some(v)
                }
                _ => {
                    // (the values only when they are a short fixed list: not the ones read
                    // from the scene files or the setups folder)
                    let values = if LISTED_FROM_FILES.contains(&o.name) {
                        String::new()
                    } else if o.fixed.is_none() {
                        // (a flag two cars share: each car's values, on the one line)
                        o.values().replace('\n', "; ")
                    } else {
                        o.values()
                    };
                    return Err(Wrong(format!(
                        "{} needs a value: {} {m}{}",
                        o.name,
                        o.name,
                        if values.is_empty() || values.contains('\n') {
                            String::new()
                        } else {
                            format!(" ({values})")
                        }
                    )));
                }
            },
            Takes::Optional(_) => match args.get(i) {
                Some(v) if !v.starts_with("--") => {
                    i += 1;
                    Some(v)
                }
                _ => None,
            },
        };
        if let Some(v) = value {
            o.check(v)
                .map_err(|e| Wrong(format!("{} {v}: {e}", o.name)))?;
            if let Takes::ValueAndFile(m, f) = o.takes {
                match args.get(i) {
                    Some(file) if !file.starts_with("--") => {
                        i += 1;
                        output_file(file)
                            .map_err(|e| Wrong(format!("{} {v} {file}: {e}", o.name)))?;
                    }
                    _ => {
                        return Err(Wrong(format!(
                            "{} needs a file after {v}: {} {m} {f}",
                            o.name, o.name
                        )))
                    }
                }
            }
        }
    }
    for name in &seen {
        let o = find(name).expect("seen options are known");
        if let Some(need) = o.needs {
            // (one of several: "--a or --b")
            if !need.split(" or ").any(|n| seen.contains(&n)) {
                return Err(Wrong(format!("{} only works with {need}", o.name)));
            }
        }
    }
    // (The cars are written as their files are: a car's option flag would change nothing, so it
    // is refused rather than ignored.)
    let export = seen.iter().find(|n| n.starts_with("--export-"));
    let flags = options::flag_names();
    if let (Some(export), Some(flag)) = (export, seen.iter().find(|n| flags.contains(n))) {
        return Err(Wrong(format!(
            "{flag} does not work with {export}: cars are written as their files in the \
             game are (--export-vehicle takes a colour: paciosa,mustard)"
        )));
    }
    if let (Some(export), true) = (export, seen.contains(&"--models")) {
        return Err(Wrong(format!(
            "--models does not work with {export}: it writes the game's own models"
        )));
    }
    // (--shots draws one view, straight into the picture, with the HUD's camera off; it is
    // the HUD's cameras that show the pictures of several.)
    let views = value(args, "--views").and_then(|v| views_from_text(&v));
    if seen.contains(&"--shots") && views.is_some_and(|n| n > 1) {
        return Err(Wrong(
            "--shots takes one view: --views 2 or more only works with --screenshot or in the game"
                .into(),
        ));
    }
    Ok(())
}

/// The value of option `name` on a checked command line (`None`: not given, or given
/// without its optional value).
pub fn value(args: &[String], name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    let o = find(name)?;
    let v = args.get(i + 1)?;
    match o.takes {
        Takes::Nothing => None,
        Takes::Value(_) | Takes::ValueAndFile(..) => Some(v.clone()),
        Takes::Optional(_) => (!v.starts_with("--")).then(|| v.clone()),
    }
}

/// The value and the file of option `name` on a checked command line (`Takes::ValueAndFile`).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (no files in the web build)
pub fn value_and_file(args: &[String], name: &str) -> Option<(String, String)> {
    let i = args.iter().position(|a| a == name)?;
    Some((args.get(i + 1)?.clone(), args.get(i + 2)?.clone()))
}

/// `--help`: every option, by group, one block each: its argument, what it does, the values
/// it takes, its default and an example. Plain text, the same layout every time.
pub fn help_text() -> String {
    let mut out = format!(
        "7m {}: a driving simulator\n\
         \n\
         usage: 7m [OPTION [VALUE]]...\n\
         \n\
         With no options 7m opens the game window in the parking lot with the car last\n\
         chosen. Options apply to this run only; the game saves only what is chosen in it.\n\
         Every option is written in full, its value after a space (--car piera).\n\
         An unknown option, a missing value or a wrong value stops 7m with a message on\n\
         standard error and exit status 2.\n",
        env!("CARGO_PKG_VERSION")
    );
    for g in Group::ALL {
        out += &format!("\n{}\n", g.title());
        for o in all().iter().filter(|o| o.group == g) {
            out += &format!("\n  {}\n", usage_of(o));
            for l in o.about.lines() {
                out += &format!("      {}\n", l.trim());
            }
            let values = o.values();
            if !values.is_empty() {
                let mut lines = values.lines();
                out += &format!("      values: {}\n", lines.next().unwrap_or(""));
                for l in lines {
                    out += &format!("        {}\n", l.trim());
                }
            }
            if !o.default.is_empty() {
                out += &format!("      default: {}\n", o.default);
            }
            if let Some(n) = o.needs {
                out += &format!("      needs: {n}\n");
            }
            out += &format!("      example: 7m {}\n", o.example);
        }
    }
    out += &format!(
        "\nFILES\n\n  {}\n  Set M7_HOME to keep everything in one folder of your choice, M7_SCENES to\n  \
         point at a folder of baked road scenes.\n\
         \nMORE\n\n  docs/manual.md (playing), docs/developing.md (tools and options in depth)\n",
        crate::paths::describe().replace('\n', "\n  ")
    );
    out
}

/// A command line that cannot run: say why on standard error and stop with status 2
/// (in the browser: on the page's loading line).
pub fn fail(msg: &str) -> ! {
    // (the web build's panic hook puts it on the page's loading line)
    #[cfg(target_arch = "wasm32")]
    panic!("7m: {msg}");
    #[allow(unreachable_code)]
    {
        eprintln!("7m: {msg}\nrun `7m --help` for every option and the values it takes");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        std::iter::once("7m")
            .chain(a.iter().copied())
            .map(String::from)
            .collect()
    }
    #[test]
    fn shots_take_one_view() {
        let m = wrong(&["--shots", "list.txt", "--views", "2"]);
        assert!(m.contains("--shots takes one view"), "{m}");
        let m = wrong(&["--views", "4", "--shots", "list.txt"]);
        assert!(m.contains("--shots takes one view"), "{m}");
        assert!(check(&args(&["--shots", "list.txt", "--views", "1"])).is_ok());
        assert!(check(&args(&["--screenshot", "a.png", "--views", "4"])).is_ok());
        let m = wrong(&["--views", "5"]);
        assert!(m.contains("is not one of: 1, 2, 3, 4"), "{m}");
    }

    fn wrong(a: &[&str]) -> String {
        match check(&args(a)) {
            Err(Wrong(m)) => m,
            Ok(()) => panic!("{a:?} was accepted"),
        }
    }

    /// Every option, with each of its names, is in the help, with its example; each
    /// example passes the check.
    #[test]
    fn every_option_is_in_the_help_and_its_example_checks() {
        let help = help_text();
        for o in all() {
            assert!(
                help.contains(&format!("\n  {}", usage_of(o))),
                "{} missing from --help",
                o.name
            );
            if let Some(s) = o.short {
                assert!(help.contains(s), "{s} missing from --help");
            }
            assert!(help.contains(&format!("example: 7m {}", o.example)));
            let ex: Vec<&str> = o.example.split_whitespace().collect();
            assert!(ex.contains(&o.name), "{}'s example does not use it", o.name);
            if let Err(Wrong(e)) = check(&args(&ex)) {
                panic!("{}'s example '{}' fails: {e}", o.name, o.example);
            }
        }
        // (names unique)
        for (i, o) in all().iter().enumerate() {
            assert!(
                all()[i + 1..].iter().all(|p| p.name != o.name),
                "{} twice",
                o.name
            );
        }
    }

    /// Every flag of every car's options is in the list, under the cars' heading, with
    /// the words its car gives it; cars that share a flag agree on whether it takes a
    /// value.
    #[test]
    fn the_cars_flags_come_from_their_descriptors() {
        for kind in CarKind::ALL {
            for (_, flag) in options::flags(kind) {
                let o = find(flag.name()).expect("a car's flag is listed");
                assert_eq!(o.group, Group::Car, "{}", flag.name());
                assert!(o.about.contains(flag.help().about), "{}", flag.name());
                assert_eq!(
                    matches!(flag, Flag::Value { .. }),
                    o.takes != Takes::Nothing,
                    "{}: the cars that share it differ on its value",
                    flag.name()
                );
                if let Flag::Value { names, parse, .. } = flag {
                    for n in names(kind) {
                        assert!(parse(&n).is_some(), "{} {n}", flag.name());
                        assert!(o.check(&n).is_ok(), "{} {n}", flag.name());
                    }
                    assert!(o.check("no-such-value").is_err(), "{}", flag.name());
                }
                // (the car's own example passes the whole check)
                let ex: Vec<&str> = flag.help().example.split_whitespace().collect();
                assert!(ex.contains(&flag.name()));
                assert_eq!(check(&args(&ex)), Ok(()), "{}", flag.help().example);
                assert_eq!(
                    options::check_args(&args(&ex), kind),
                    Ok(()),
                    "{}",
                    flag.help().example
                );
            }
        }
        // (none of them is written in the table)
        for name in options::flag_names() {
            assert!(OPTIONS.iter().all(|o| o.name != name), "{name}");
        }
    }

    /// A flag cars share (`--paint`: the city car's, the saloon's and the bus's): the
    /// help has each car's lines and values under the one entry, a value none takes is
    /// refused with every list, and a value only another car takes is refused once the
    /// run's car is known, with that car's list.
    #[test]
    fn a_flag_two_cars_share() {
        let paint = find("--paint").unwrap();
        assert!(paint.about.contains("La Piera") && paint.about.contains("La Paciosa"));
        let values = paint.values();
        assert!(values.contains("piera: pastel-blue") && values.contains("\npaciosa: "));
        assert!(help_text().contains("        paciosa: pastel-blue, ivory"));
        assert!(paint.about.contains("bus") && values.contains("\nbus: pastel-blue"));
        assert_eq!(check(&args(&["--car", "bus", "--paint", "mint"])), Ok(()));
        let e = options::check_args(&args(&["--paint", "bronze"]), CarKind::Bus).unwrap_err();
        assert!(
            e.starts_with("--paint bronze: 'bronze' is not one of il Bus's: pastel-blue"),
            "{e}"
        );
        for ok in [
            &["--car", "paciosa"][..],
            &["--car", "paciosa", "--paint", "bronze"],
            &["--car", "piera", "--paint", "ivory"],
            // (bronze is the saloon's alone: which car it goes to is not known yet)
            &["--paint", "bronze"],
        ] {
            assert_eq!(check(&args(ok)), Ok(()), "{ok:?}");
        }
        let m = wrong(&["--car", "paciosa", "--paint", "tartan"]);
        assert!(
            m.starts_with("--paint tartan: 'tartan' is not one of: piera: pastel-blue")
                && m.contains("; paciosa: pastel-blue")
                && m.contains("burgundy"),
            "{m}"
        );
        let m = wrong(&["--paint"]);
        assert!(
            m.starts_with("--paint needs a value: --paint NAME (piera: ")
                && m.contains("; paciosa: "),
            "{m}"
        );
        // The run's car settles it: the saloon takes every palette colour, the city car
        // its own six, and with another car driven the flag is the city car's (the first
        // in the table that has it).
        let bronze = args(&["--paint", "bronze"]);
        assert_eq!(options::check_args(&bronze, CarKind::Paciosa), Ok(()));
        for other in [CarKind::Piera, CarKind::Scheggia] {
            let e = options::check_args(&bronze, other).unwrap_err();
            assert!(
                e.starts_with("--paint bronze: 'bronze' is not one of la Piera's: pastel-blue")
                    && !e.contains("bronze,"),
                "{e}"
            );
        }
        assert_eq!(
            options::check_args(&args(&["--paint", "ivory"]), CarKind::Piera),
            Ok(())
        );
    }

    /// The names an option accepts are listed in the help.
    #[test]
    fn help_lists_the_names() {
        let help = help_text();
        for n in car_names()
            .into_iter()
            .chain(scene_names())
            .chain(quality_names())
            .chain(drawer_names())
            .chain(vehicle_names())
            .chain(
                all()
                    .iter()
                    .flat_map(|o| o.flag_values())
                    .flat_map(|(_, names)| names),
            )
            .chain(CAMERAS.map(String::from))
            .chain(BODIES.map(String::from))
            .chain(crate::bench::OFF.map(String::from))
        {
            assert!(help.contains(&n), "{n} missing from --help");
        }
        assert!(help.contains("names in lot: "));
        assert!(help.contains("scheggia: ") && help.contains("drift"));
    }

    /// Every option the code reads (a `"--name"` literal anywhere in the game's sources)
    /// is in the list, so in the help and the checks.
    #[test]
    fn every_option_read_in_the_code_is_in_the_table() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![dir.clone()];
        let mut missing: Vec<String> = Vec::new();
        while let Some(d) = files.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    files.push(p);
                    continue;
                }
                // (not this file: the table itself, and its tests' wrong options)
                if p.extension().and_then(|x| x.to_str()) != Some("rs")
                    || p.file_name().and_then(|x| x.to_str()) == Some("cli.rs")
                {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                for (k, _) in text.match_indices("\"--") {
                    let rest = &text[k + 1..];
                    let end = rest[2..]
                        .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
                        .map_or(rest.len(), |e| e + 2);
                    // (only a whole literal: "--car", not "--- name" or a command in a message)
                    if end > 2 && rest[end..].starts_with('"') {
                        let name = &rest[..end];
                        if find(name).is_none()
                            && !missing.iter().any(|m| m.starts_with(&format!("{name} ")))
                        {
                            missing.push(format!("{name} ({})", p.display()));
                        }
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "read in the code, not in cli::all(): {missing:?}"
        );
    }

    #[test]
    fn good_command_lines_pass() {
        for a in [
            &[][..],
            &["--car", "piera", "--scene", "lot", "--at", "-80,0,90"],
            &["--at", "-120.5,40,15,free"],
            &["--scene", "world", "--at", "castel-di-tusa"],
            &["--scene", "world", "--at", "12000"],
            &["--bench"],
            &["--bench", "--scene", "lot"],
            &["--bench", "20", "--bench-off", "msaa,hud"],
            &["--replay"],
            &["--replay", "drive.csv", "--raw"],
            &["--where", "--size", "800x600"],
            &["-h"],
            &["--eye", "-0.2,1.1,-0.35,3,0.9,-0.35"],
            &["--livery", "3"],
            &["--paint", "pastel-blue"],
            &["--quality", "AUTO"],
            &["--orbit", "30, 15, 8"],
            &["--time", "16:46"],
            &["--time", "2026-06-21T12:48"],
        ] {
            assert_eq!(check(&args(a)), Ok(()), "{a:?}");
        }
    }

    #[test]
    fn wrong_command_lines_say_what_is_wrong() {
        let m = wrong(&["--carr", "piera"]);
        assert!(
            m.contains("unknown option '--carr'") && m.contains("did you mean --car?"),
            "{m}"
        );
        let m = wrong(&["--car"]);
        assert!(
            m.contains("--car needs a value") && m.contains("scheggia, camoscio"),
            "{m}"
        );
        let m = wrong(&["--car", "--scene", "lot"]);
        assert!(m.contains("--car needs a value"), "{m}");
        let m = wrong(&["--car", "tram"]);
        assert!(
            m.contains("--car tram: 'tram' is not one of: scheggia"),
            "{m}"
        );
        let m = wrong(&["--scene", "moon"]);
        assert!(m.contains("not one of: lot, world"), "{m}");
        let m = wrong(&["--quality", "ultra"]);
        assert!(m.contains("low, medium, high, auto"), "{m}");
        let m = wrong(&["--frames", "12x"]);
        assert!(m.contains("'12x' is not a whole number"), "{m}");
        let m = wrong(&["--size", "big"]);
        assert!(m.contains("WIDTHxHEIGHT"), "{m}");
        let m = wrong(&["--time", "25:00"]);
        assert!(m.contains("--time") && m.contains("HH:MM"), "{m}");
        let m = wrong(&["--at", "10,abc"]);
        assert!(m.contains("'abc' is not a number"), "{m}");
        let m = wrong(&["--at", "1,2,3,4"]);
        assert!(m.contains("not 2 or 3"), "{m}");
        let m = wrong(&["--orbit", "30,15"]);
        assert!(m.contains("not 3"), "{m}");
        let m = wrong(&["--car=piera"]);
        assert!(
            m.contains("write the value after a space: --car piera"),
            "{m}"
        );
        let m = wrong(&["piera"]);
        assert!(m.contains("'piera' is not an option"), "{m}");
        let m = wrong(&["--car", "scheggia", "--car", "piera"]);
        assert!(m.contains("--car is given twice"), "{m}");
        let m = wrong(&["--raw"]);
        assert!(m.contains("--raw only works with --replay"), "{m}");
        let m = wrong(&["--bench", "x"]);
        assert!(m.contains("--bench x: 'x' is not a number"), "{m}");
        let m = wrong(&["--bench", "--bench-off", "fog"]);
        assert!(m.contains("'fog' is not one of: msaa"), "{m}");
        let m = wrong(&["--control-port", "99999"]);
        assert!(m.contains("not a port number"), "{m}");
        let m = wrong(&["--show-vehicle", "bus"]);
        assert!(m.contains("unknown vehicle 'bus'"), "{m}");
        let m = wrong(&["--export-vehicle", "bus", "bus.glb"]);
        assert!(m.contains("unknown vehicle 'bus'"), "{m}");
        let m = wrong(&["--export-vehicle", "berta,ivory,body", "berta.glb"]);
        assert!(m.contains("'body' after the colour"), "{m}");
        let m = wrong(&["--export-car", "tram", "tram.glb"]);
        assert!(m.contains("'tram' is not one of: scheggia"), "{m}");
        let m = wrong(&["--export-car"]);
        assert!(m.contains("--export-car needs a value"), "{m}");
        for a in [&["--export-car", "bus"][..], &["--export-car", "bus", "--selftest"]] {
            let m = wrong(a);
            assert!(m.contains("--export-car needs a file after bus"), "{m}");
        }
        for flag in [&["--paint", "red"][..], &["--no-shift-assist"], &["--tyres", "road"]] {
            for export in [&["--export-car", "bus", "b.glb"][..], &["--export-models", "d"]] {
                let m = wrong(&[export, flag].concat());
                assert!(m.contains(&format!("{} does not work with {}", flag[0], export[0])), "{m}");
            }
        }
        let m = wrong(&["--models", "m", "--export-models", "d"]);
        assert!(m.contains("--models does not work with --export-models"), "{m}");
        let m = wrong(&["--export-car", "bus", "bus.obj"]);
        assert!(m.contains("must end in .glb"), "{m}");
        let m = wrong(&["--telemetry-window", "45"]);
        assert!(m.contains("10, 30, 60"), "{m}");
        let m = wrong(&["--drawer", "nope"]);
        assert!(m.contains("setups"), "{m}");
        let m = wrong(&["--bench", "--bench-label", "--bench-strss"]);
        assert!(m.contains("--bench-label needs a value"), "{m}");
        let m = wrong(&["--frames", " 600"]);
        assert!(m.contains("not a whole number"), "{m}");
        let m = wrong(&["--paint", "tartan"]);
        assert!(m.contains("pastel-blue, ivory"), "{m}");
    }

    #[test]
    fn results_demo_option() {
        for d in crate::results_demo::NAMES {
            assert_eq!(
                check(&args(&["--results-demo", d, "--screenshot", "x.png"])),
                Ok(()),
                "{d}"
            );
            assert!(crate::results_demo::parse(d).is_some(), "{d}");
        }
        for d in ["yard", "loop", "prompt"] {
            assert!(crate::results_demo::NAMES.contains(&d), "{d}");
        }
        let m = wrong(&["--results-demo", "nope", "--screenshot", "x.png"]);
        assert!(m.contains("'nope' is not one of: yard"), "{m}");
        assert!(m.contains("loop") && m.contains("prompt"), "{m}");
        let m = wrong(&["--results-demo", "yard"]);
        assert!(
            m.contains("--results-demo only works with --screenshot"),
            "{m}"
        );
        let m = wrong(&["--results-demo"]);
        assert!(m.contains("--results-demo needs a value"), "{m}");
        let help = help_text();
        assert!(help.contains("--results-demo"), "in the help");
        assert!(
            help.contains(&crate::results_demo::NAMES.join(", ")),
            "its values"
        );
    }

    #[test]
    fn values_are_read_as_checked() {
        let a = args(&[
            "--bench", "--scene", "lot", "--at", "-5,3", "--replay", "x.csv",
        ]);
        assert_eq!(value(&a, "--bench"), None);
        assert_eq!(value(&a, "--scene").as_deref(), Some("lot"));
        assert_eq!(value(&a, "--at").as_deref(), Some("-5,3"));
        assert_eq!(value(&a, "--replay").as_deref(), Some("x.csv"));
        assert_eq!(value(&a, "--car"), None);
        let e = args(&["--export-car", "bus", "out/bus.glb"]);
        assert_eq!(check(&e), Ok(()));
        assert_eq!(
            value_and_file(&e, "--export-car"),
            Some(("bus".into(), "out/bus.glb".into()))
        );
        assert_eq!(value_and_file(&e, "--export-vehicle"), None);
        assert_eq!(at_coords("1,2"), Some(Ok((1.0, 2.0, 0.0, false))));
        assert_eq!(at_coords("1,2,90,free"), Some(Ok((1.0, 2.0, 90.0, true))));
        assert_eq!(at_coords("cefalu"), None);
        assert_eq!(size_from("800x600"), Some((800, 600)));
        assert_eq!(
            camera_from_name("high"),
            Some((crate::camera::CamMode::TopDown, true))
        );
    }
}

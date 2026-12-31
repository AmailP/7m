//! What the wheel is left with when the program ends, by really ending one: this test program starts
//! itself as the game (`the_game`), which starts it as the helper (`the_helper`); the wheel is a file
//! that both write their commands into. A test here looks at the file alone.

use super::device::{Caps, FfbDevice};
use super::writer::{Command as Cmd, Ffb, LEFT_RANGE_DEG};
use super::{fake::Fake, helper};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const FILE: &str = "M7_TEST_WHEEL_FILE";
const WAY: &str = "M7_TEST_WAY_OUT";

/// This process is the one that plays the game.
static GAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A wheel that is a file: a line for each command.
struct InAFile(PathBuf);

impl InAFile {
    fn say(&self, line: String) -> Result<bool, String> {
        let way = std::env::var(WAY).unwrap_or_default();
        if line.starts_with("force") && line != "force 0.00" {
            match way.as_str() {
                "the force thread panics" => panic!("as the test asks"),
                "the force thread hangs" if hangs_now() => std::thread::sleep(Duration::from_millis(2500)),
                _ => {}
            }
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.0).map_err(|e| e.to_string())?;
        f.write_all(format!("{line}\n").as_bytes()).map_err(|e| e.to_string())?;
        Ok(true)
    }
}

/// The hang comes once, at the hundredth force: 0.2 s after the first.
fn hangs_now() -> bool {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    N.fetch_add(1, Ordering::SeqCst) == 100
}

impl FfbDevice for InAFile {
    fn caps(&self) -> Caps {
        Fake::new(2.3).caps
    }
    fn set_force(&mut self, right: f32) -> Result<bool, String> {
        self.say(format!("force {right:.2}"))
    }
    fn set_range(&mut self, deg: u16) -> Result<bool, String> {
        self.say(format!("range {deg}"))
    }
    fn set_autocentre(&mut self, on: bool) -> Result<bool, String> {
        self.say(format!("spring {on}"))
    }
    fn stop(&mut self) -> Result<bool, String> {
        // (`the_helper` is a process of its own: only the game's own cleaning fails.)
        if std::env::var(WAY).is_ok_and(|w| w == "cannot clean") && GAME.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("as the test asks".into());
        }
        self.say("stop".into())
    }
}

/// This program, running one of the two parts below.
fn part(name: &str) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.arg(format!("ffb::leaving_tests::{name}")).args("--exact --ignored --nocapture --test-threads=1".split(' '));
    c
}

fn wheel() -> Option<InAFile> {
    std::env::var_os(FILE).map(|f| InAFile(f.into()))
}

#[test]
#[ignore = "a part played for the tests below"]
fn the_helper() {
    let Some(w) = wheel() else { return };
    let path = w.0;
    helper::run(std::io::stdin(), move || Ok(InAFile(path.clone())), |line| eprintln!("{line}"));
}

/// Drives with a force in the wheel for 2.5 seconds (longer than the helper's patience), then ends in the way asked for.
#[test]
#[ignore = "a part played for the tests below"]
fn the_game() {
    let Some(w) = wheel() else { return };
    let way = std::env::var(WAY).unwrap();
    let path = w.0;
    GAME.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut ffb = Ffb::start_with(
        Box::new(move || Ok(Box::new(InAFile(path.clone())) as Box<dyn FfbDevice>)),
        || Ok(part("the_helper")),
    );
    let drive = |c: &mut Cmd| {
        (c.ready, c.enabled, c.active, c.target, c.range_deg) = (true, true, true, 0.5, 700);
    };
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(2500) {
        ffb.send(drive);
        std::thread::sleep(Duration::from_millis(10));
    }
    match way.as_str() {
        "quits" | "cannot clean" => ffb.shutdown(),
        "panics" => panic!("as the test asks"),
        "panics with the lock held" => ffb.send(|_| panic!("as the test asks")),
        "crashes" => std::process::abort(),
        // Is killed, or stopped, or its force thread is the one that goes: it drives on.
        "hangs" => std::thread::sleep(Duration::from_secs(20)),
        _ => {
            while t0.elapsed() < Duration::from_secs(20) {
                ffb.send(drive);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

struct Run {
    game: Child,
    file: PathBuf,
}

impl Run {
    fn new(way: &str) -> Run {
        let name = way.replace(' ', "-");
        let file = std::env::temp_dir().join(format!("m7-wheel-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut c = part("the_game");
        c.env(FILE, &file).env(WAY, way).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        Run { game: c.spawn().unwrap(), file }
    }
    fn lines(&self) -> Vec<String> {
        lines(&self.file)
    }
    /// Waits for `ok` of what the wheel was sent.
    fn until(&self, what: &str, ok: impl Fn(&[String]) -> bool) -> Vec<String> {
        let t0 = Instant::now();
        loop {
            let l = self.lines();
            if ok(&l) {
                return l;
            }
            let tail = &l[l.len().saturating_sub(6)..];
            assert!(t0.elapsed() < Duration::from_secs(15), "{what}: the wheel ends with {tail:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    fn driving(&self) {
        self.until("driving", |l| l.last().is_some_and(|x| x == "force 0.50"));
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.game.kill();
        let _ = self.game.wait();
        let _ = std::fs::remove_file(&self.file);
    }
}

fn lines(f: &Path) -> Vec<String> {
    std::fs::read_to_string(f).unwrap_or_default().lines().map(String::from).collect()
}

fn clean() -> [String; 3] {
    ["stop".into(), format!("range {LEFT_RANGE_DEG}"), "spring true".into()]
}

/// The wheel was set up and driven, and cleaned once: at the end.
fn set_up_and_driven(l: &[String]) {
    assert_eq!(l.iter().filter(|x| *x == "spring true").count(), 1, "cleaned while the game was well");
    assert!(l.iter().any(|x| x == "range 700") && l.iter().any(|x| x == "spring false"), "{l:?}");
}

#[test]
fn a_game_that_ends_by_itself_leaves_the_wheel_clean_once() {
    for way in ["quits", "panics", "panics with the lock held"] {
        let mut r = Run::new(way);
        r.game.wait().unwrap();
        let l = r.lines();
        set_up_and_driven(&l);
        assert!(l.ends_with(&clean()), "{way}: {:?}", &l[l.len() - 4..]);
        // The writer did it; the helper has nothing to add.
        std::thread::sleep(Duration::from_millis(1300));
        assert_eq!(r.lines(), l, "{way}");
    }
}

#[test]
fn a_game_that_crashes_leaves_the_wheel_to_the_helper() {
    let mut r = Run::new("crashes");
    let end = r.game.wait().unwrap();
    assert!(!end.success());
    set_up_and_driven(&r.until("crashed", |l| l.ends_with(&clean())));
}

#[test]
fn a_killed_game_leaves_the_wheel_to_the_helper() {
    let mut r = Run::new("is killed");
    r.driving();
    r.game.kill().unwrap();
    r.game.wait().unwrap();
    set_up_and_driven(&r.until("killed", |l| l.ends_with(&clean())));
}

/// The wheel gives errors as the game leaves: the helper tries on, and does it.
#[test]
fn a_wheel_that_the_game_could_not_clean_is_left_to_the_helper() {
    let mut r = Run::new("cannot clean");
    r.game.wait().unwrap();
    let l = r.until("could not clean", |l| l.ends_with(&clean()));
    assert_eq!(l.iter().filter(|x| *x == "stop").count(), 1, "the helper's alone");
}

#[test]
fn a_main_thread_that_hangs_leaves_no_force() {
    let r = Run::new("hangs");
    r.until("hung", |l| l.iter().any(|x| x == "force 0.50") && l.last().is_some_and(|x| x == "force 0.00"));
}

#[test]
fn a_force_thread_that_panics_leaves_the_wheel_to_the_helper() {
    let mut r = Run::new("the force thread panics");
    r.until("panicked", |l| l.ends_with(&clean()));
    assert!(r.game.try_wait().unwrap().is_none(), "the game itself runs on");
}

#[test]
fn a_force_thread_that_hangs_is_helped_and_sets_the_wheel_up_again() {
    let r = Run::new("the force thread hangs");
    let helped = r.until("hung", |l| l.ends_with(&clean()));
    let again = r.until("going on", |l| l.len() > helped.len() && l.last().is_some_and(|x| x == "force 0.50"));
    let after = &again[helped.len()..];
    assert!(after.iter().any(|x| x == "range 700") && after.iter().any(|x| x == "spring false"), "{after:?}");
}

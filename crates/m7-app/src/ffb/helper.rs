//! The wheel's helper: a second process of this program that leaves the wheel clean when the game
//! cannot, because it crashed, was killed, or its force thread hangs or is gone.
//!
//! The writer starts it at a wheel's first set-up and gives it a sign of life down a pipe, from a thread
//! of its own (a pipe that fills up must not stop the force). When the pipe closes, or is
//! silent for `SILENCE`, the helper opens the wheel, sends what the writer sends as it leaves
//! (`writer::leave`), and, the pipe closed, ends. It does not have the wheel open before that.
//! A computer that loses its power, or a helper killed with the game, leaves the wheel as it
//! was: the set-up at the next start puts it right.

use super::device::FfbDevice;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{mpsc, Arc};
use std::time::Duration;

/// The program's first argument that makes it the helper.
pub const OPTION: &str = "--wheel-helper";
/// Without a sign of life for so long the game hangs [s]: ten signs. Assumed; the writer's own
/// watchdog takes the force away 0.25 s after the last frame, so this is for a hung writer alone.
const SILENCE: Duration = Duration::from_millis(1000);
const SIGN: Duration = Duration::from_millis(100);
/// So long the helper tries to open the wheel and to write to it. Assumed.
const TRIES: Duration = Duration::from_secs(3);

/// The pipe's words.
const SET_UP: u8 = b's';
const NOT_SET_UP: u8 = b'n';
const LEFT_CLEAN: u8 = b'q';

#[derive(Default)]
struct Life {
    steps: AtomicU32,
    set_up: AtomicBool,
    /// How it ended: `CLEAN`, `NOT_CLEAN`, 0 not yet.
    end: AtomicU32,
    late: AtomicBool,
}

const CLEAN: u32 = 1;
const NOT_CLEAN: u32 = 2;

/// The game's end of it.
pub struct Helper {
    life: Arc<Life>,
    relay: std::thread::JoinHandle<()>,
}

/// This program as the helper.
pub fn command() -> std::io::Result<Command> {
    let mut c = Command::new(std::env::current_exe()?);
    c.arg(OPTION);
    Ok(c)
}

impl Helper {
    pub fn start(mut command: Command) -> std::io::Result<Helper> {
        command.stdin(Stdio::piped()).stdout(Stdio::null());
        // (Ctrl-C in the terminal is for the game; the helper is to see it end.)
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        #[cfg(windows)]
        {
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            std::os::windows::process::CommandExt::creation_flags(
                &mut command,
                CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW,
            );
        }
        let child = command.spawn()?;
        let life = Arc::new(Life::default());
        let l = life.clone();
        let relay = std::thread::Builder::new()
            .name("wheel helper".into())
            .spawn(move || relay(child, &l))?;
        Ok(Helper { life, relay })
    }

    /// The writer has done a step. `set_up`: there is something to clean on the wheel.
    pub fn alive(&self, set_up: bool) {
        self.life.steps.fetch_add(1, SeqCst);
        if self.life.set_up.swap(set_up, SeqCst) != set_up {
            self.relay.thread().unpark();
        }
    }

    /// Whether the signs stopped for so long that the helper may have cleaned the wheel.
    pub fn may_have_cleaned(&self) -> bool {
        self.life.late.swap(false, SeqCst)
    }

    /// The writer ends. `clean`: it has left the wheel clean itself, and the helper ends without touching
    /// it; otherwise the helper does it now. Waits for the helper, but not for ever.
    pub fn done(self, clean: bool) {
        self.life.end.store(if clean { CLEAN } else { NOT_CLEAN }, SeqCst);
        self.relay.thread().unpark();
        super::writer::join_for(self.relay, TRIES);
    }
}

/// Passes the writer's signs on while they come. (A writer that is gone gives none: the pipe
/// stays open and silent until the program ends.)
fn relay(mut child: Child, life: &Life) {
    let Some(mut pipe) = child.stdin.take() else { return };
    let mut last = None;
    let mut prev = std::time::Instant::now();
    loop {
        if prev.elapsed() > SILENCE / 2 {
            life.late.store(true, SeqCst);
        }
        prev = std::time::Instant::now();
        let end = life.end.load(SeqCst);
        let steps = Some(life.steps.load(SeqCst));
        if end != 0 || steps != last {
            last = steps;
            let word = match (end, life.set_up.load(SeqCst)) {
                (CLEAN, _) => LEFT_CLEAN,
                (_, true) => SET_UP,
                (_, false) => NOT_SET_UP,
            };
            let gone = pipe.write_all(&[word]).and_then(|()| pipe.flush()).is_err();
            if end != 0 || gone {
                break;
            }
        }
        std::thread::park_timeout(SIGN);
    }
    drop(pipe);
    let _ = child.wait();
}

/// The helper's own run: reads `pipe` to its end. `open` opens the wheel. Every line for the
/// terminal goes to `say`.
pub fn run<D: FfbDevice>(
    mut pipe: impl Read + Send + 'static,
    mut open: impl FnMut() -> Result<D, String>,
    say: impl Fn(&str),
) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut b = [0u8; 64];
        while let Ok(n @ 1..) = pipe.read(&mut b) {
            if tx.send(b[n - 1]).is_err() {
                return;
            }
        }
    });
    let mut set_up = false;
    let mut silent = 0;
    loop {
        // (In two halves: a helper that was itself held up finds the signs that came meanwhile.)
        let over = match rx.recv_timeout(SILENCE / 2) {
            Ok(LEFT_CLEAN) => return,
            Ok(word) => {
                (set_up, silent) = (word == SET_UP, 0);
                continue;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => false,
            Err(mpsc::RecvTimeoutError::Disconnected) => true,
        };
        silent += 1;
        if (over || silent >= 2) && std::mem::take(&mut set_up) {
            let why = if over { "the game is gone" } else { "the game does not answer" };
            match clean(&mut open) {
                Ok(()) => say(&format!("wheel helper: {why}; the wheel has no force, its own spring and its whole range")),
                Err(e) => say(&format!("wheel helper: {why}; the wheel could not be cleaned: {e}")),
            }
        }
        if over {
            return;
        }
    }
}

fn clean<D: FfbDevice>(open: &mut impl FnMut() -> Result<D, String>) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    loop {
        match open().and_then(|mut dev| super::writer::leave(&mut dev)) {
            Err(e) if t0.elapsed() >= TRIES => return Err(e),
            Err(_) => std::thread::sleep(SIGN),
            Ok(()) => return Ok(()),
        }
    }
}

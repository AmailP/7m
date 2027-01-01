//! How many instructions the processor takes for a step of a car, against a recorded count. Unlike a time, a count is the same
//! however busy the machine is: within 1 % from run to run beside other jobs, where a time moved by more than half.
//!
//! What it does not see: a step that waits longer for memory, or takes slower instructions. That shows in a time alone, on a
//! machine that does nothing else (`M7_PERF_ASSERT=1`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::process::Command;

/// How far over its recorded count a figure may be. A choice: well over the spread of five runs of the same code, at most 0.85 % in any
/// figure, and under the least of the faults put in on purpose, which added 5 % (a chain of sines and roots that each wait for the one
/// before, 20 µs a step on sand: much time for few instructions).
const OVER: f64 = 1.03;
const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/step-counts.ron");
/// Set in the process that counts: this test again, alone in a process of its own.
const ALONE: &str = "M7_COUNTS_ALONE";

/// The recorded counts, and what they were recorded with: another compiler or processor takes other instructions.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recorded {
    compiler: String,
    processor: String,
    /// Instructions a step, by car and ground.
    counts: BTreeMap<String, u64>,
}

/// The instructions this process has used so far, all its threads together; `None` where nothing counts them. macOS counts them for
/// every process (`rusage_info_v4` of `sys/resource.h`, `ri_instructions`); GitHub's Linux machines do not show theirs.
pub fn instructions() -> Option<u64> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        unsafe extern "C" {
            fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
        }
        // RUSAGE_INFO_V4: 16 bytes of uuid, then 64-bit figures, `ri_instructions` the 30th of them.
        let mut info = [0u64; 64];
        let done = unsafe { proc_pid_rusage(std::process::id() as i32, 4, info.as_mut_ptr()) };
        (done == 0 && info[31] > 0).then_some(info[31])
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    None
}

/// Said past the test runner, which keeps what a passing test prints to itself.
fn say(what: &str) {
    let _ = writeln!(std::io::stderr(), "step counts: {what}");
}

fn output_of(program: &str, args: &[&str]) -> String {
    let out = Command::new(program).args(args).output().unwrap_or_else(|e| panic!("{program}: {e}"));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The compiler and the profile (the folder of `target` this test was built into).
fn compiler() -> String {
    let exe = std::env::current_exe().unwrap();
    let profile = exe.ancestors().nth(2).and_then(|d| d.file_name()).unwrap().to_string_lossy().into_owned();
    format!("{}, {profile}", output_of("rustc", &["--version"]))
}

/// The processor's generation ("Apple M5"): its Pro and Max are taken to run the same instructions (an assumption).
fn processor() -> String {
    output_of("sysctl", &["-n", "machdep.cpu.brand_string"]).split(' ').take(2).collect::<Vec<_>>().join(" ")
}

/// Whether this is the process that counts. If not, `test` is run again alone in a process of its own, as the count is of
/// a whole process and the other tests run beside this one; it fails here if it fails there.
pub fn alone(test: &str) -> bool {
    if std::env::var_os(ALONE).is_some() {
        return true;
    }
    let out = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(ALONE, "1")
        .stderr(std::process::Stdio::inherit())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    print!("{text}");
    // (No test of that name, and the other process passes with nothing run.)
    assert!(out.status.success() && text.contains("test result: ok. 1 passed"), "{test} did not pass in its own process, see above");
    false
}

/// What `M7_RECORD_COUNTS` asks for: `1` to write the counts down instead of comparing them, `setup` to do so also over a record of another
/// compiler or processor.
fn to_record() -> Option<String> {
    std::env::var("M7_RECORD_COUNTS").ok()
}

/// Every count at most 3 % over the recorded one, where the record is of this compiler and this processor; else it says why nothing was
/// compared.
pub fn compare(counts: BTreeMap<String, u64>) {
    let (compiler, processor) = (compiler(), processor());
    let old: Recorded = ron::from_str(&std::fs::read_to_string(FILE).unwrap()).unwrap();
    let same = (&old.compiler, &old.processor) == (&compiler, &processor);
    if let Some(how) = to_record() {
        assert!(same || how == "setup", "the record is of {}, {}, this is {compiler}, {processor}: a maintainer records the counts", old.compiler, old.processor);
        let change = |(name, n): (&String, &u64)| old.counts.get(name).map(|o| 100.0 * (*n as f64 / *o as f64 - 1.0));
        let (least, most) = counts.iter().filter_map(change).fold((0.0f64, 0.0f64), |(a, b), c| (a.min(c), b.max(c)));
        let text = ron::ser::to_string_pretty(&Recorded { compiler, processor, counts }, Default::default()).unwrap();
        let head = "// Instructions a step of each car takes (`step_count`, in the tests of m7-physics). Written by the test, not by hand:\n// docs/submitting-a-pull-request.md says when.\n";
        std::fs::write(FILE, format!("{head}{text}\n")).unwrap();
        return say(&format!("recorded anew, {least:+.1} % to {most:+.1} % against the record before"));
    }
    if !same {
        return say(&format!("recorded for {}, {}; not compared with {compiler}, {processor}", old.compiler, old.processor));
    }
    let names = |c: &BTreeMap<String, u64>| c.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&old.counts), names(&counts), "other cars than those recorded: record the counts anew");
    let cheaper = counts.iter().filter(|(name, n)| **n as f64 * OVER < old.counts[*name] as f64).count();
    if cheaper > 0 {
        say(&format!("{cheaper} of {} are more than 3 % under the record: record them anew, or the next slower step hides in the gap", counts.len()));
    }
    let over: Vec<String> = counts
        .iter()
        .map(|(name, &n)| (name, n, n as f64 / old.counts[name] as f64))
        .filter(|&(_, _, ratio)| ratio > OVER)
        .map(|(name, n, ratio)| format!("{name}: {n} instructions a step, {:+.1} %", 100.0 * (ratio - 1.0)))
        .collect();
    assert!(over.is_empty(), "more work a step than recorded. Make it cheaper, or, if the change is worth it, record anew and name it in the pull request: {over:#?}");
}

pub fn not_counted() {
    assert!(to_record().is_none(), "this machine cannot count, so there is nothing to record: a maintainer does it");
    say("not counted: this machine does not show how many instructions a program takes");
}

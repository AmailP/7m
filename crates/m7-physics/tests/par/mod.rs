//! Independent runs side by side.
//!
//! The same `par_map` is in `crates/m7-app/src/par.rs` (the app's tests have no use for
//! `par_map_with` yet): keep the two alike.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// `f` on every item, spread over as many threads as the machine has cores, results in
/// the items' order. The runs are independent and each deterministic, so the results
/// are the same as one after the other; only the wall-clock time changes. A panic in a
/// run is passed on as it was.
pub fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    par_map_with(items, || (), |_, x| f(x))
}

/// `par_map` with a value of each thread's own, made by `init` for its first run and
/// handed to each of its runs (a car built once, which each run puts back as built
/// before it starts: the results must not depend on which thread ran what).
pub fn par_map_with<T: Sync, S, R: Send>(
    items: &[T],
    init: impl Fn() -> S + Sync,
    f: impl Fn(&mut S, &T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let out: Vec<Mutex<Option<R>>> = items.iter().map(|_| Mutex::new(None)).collect();
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(items.len());
    std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|_| {
                sc.spawn(|| {
                    // (Made on the thread's first item: a thread left with none makes none.)
                    let mut own = None;
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(x) = items.get(i) else { break };
                        *out[i].lock().unwrap() = Some(f(own.get_or_insert_with(&init), x));
                    }
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
        }
    });
    out.into_iter()
        .map(|m| m.into_inner().unwrap().unwrap())
        .collect()
}

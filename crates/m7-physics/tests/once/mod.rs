//! Runs that several tests of one test binary need, made once.

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

type Cell = Arc<OnceLock<Box<dyn Any + Send + Sync>>>;

/// `make()`'s result for `key`, made once in this test binary however many of its tests
/// ask: the first to ask makes it, any other asking meanwhile waits for it. For a
/// deterministic run that several tests read (the same car through the same manoeuvre),
/// so sharing it changes nothing but the time; `key` says what the run is, the car's
/// parameters (`{:?}`) included.
pub fn once<T: Clone + Send + Sync + 'static>(key: &str, make: impl FnOnce() -> T) -> T {
    static RUNS: OnceLock<Mutex<HashMap<String, Cell>>> = OnceLock::new();
    let cell = RUNS
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .entry(key.to_string())
        .or_default()
        .clone();
    cell.get_or_init(|| Box::new(make()))
        .downcast_ref::<T>()
        .expect("one type of result per key")
        .clone()
}

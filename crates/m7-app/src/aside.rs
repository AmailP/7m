//! Work done beside the frame: on threads, or, in a browser, which has none, in its turn on
//! the one there is.

/// Runs `job` beside the game.
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn(job: impl FnOnce() + Send + 'static) {
    std::thread::spawn(job);
}

#[cfg(target_arch = "wasm32")]
pub fn spawn(job: impl FnOnce() + Send + 'static) {
    wasm_bindgen_futures::spawn_local(async move { job() });
}

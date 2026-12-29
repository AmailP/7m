//! The web build's start (wasm32 only; see `web/` and `web/build.sh`).
//!
//! The page's address gives what the command line gives natively: `?scene=lot`
//! (default the parking lot), `?quality=low|medium|high|auto` (default auto, with the
//! governor), and `?car=camoscio`, `?car=piera`, `?car=peperina`, `?car=paciosa` or `?car=bus`, `?setup=NAME`, `?at=...` as `--car` / `--setup` /
//! `--at` (without `?car=` the car last chosen in the game, kept in the browser). The cars are
//! drawn from the model files in the game (`models`). What cannot be done stops the start with
//! the game's own words on the page, as on the command line. User files go to the browser's storage (`store`).

use bevy::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// Options taken from the page's query string (name, then the command-line flag).
const OPTIONS: [(&str, &str); 5] = [
    ("scene", "--scene"),
    ("quality", "--quality"),
    ("car", "--car"),
    ("setup", "--setup"),
    ("at", "--at"),
];

/// Set the page's loading line (element `#m7-status`).
fn status(text: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("m7-status"))
    {
        el.set_text_content(Some(text));
    }
}

/// Hide the loading panel (element `#m7-loading`) once the game draws.
fn hide_loading() {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("m7-loading"))
    {
        let _ = el.set_attribute("hidden", "");
    }
}

/// Minimal decoding of a query value (`+` and `%XX`).
fn decode(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(x) => {
                        out.push(x);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The command line for this page: `7m` and the options from the query string.
pub fn args_from_query(query: &str) -> Vec<String> {
    let mut args = vec!["7m".to_string()];
    for pair in query.trim_start_matches('?').split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if let Some((_, flag)) = OPTIONS.iter().find(|(name, _)| *name == k) {
            let v = decode(v);
            if !v.is_empty() {
                args.push(flag.to_string());
                args.push(v);
            }
        }
    }
    args
}

/// Let the page repaint (the loading line) before the next long synchronous step.
async fn repaint() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 30);
        }
    });
    let _ = JsFuture::from(promise).await;
}

/// The cars' files beside the page (`cars/<key>/car.ron`, put there by `web/build.sh`): each
/// one's name and text, in the cars' order.
async fn fetch_cars() -> Result<Vec<(String, String)>, String> {
    let mut cars = Vec::new();
    for kind in crate::cars::CarKind::ALL {
        let file = format!("cars/{}/{}", kind.key(), m7_physics::car_file::NAME);
        cars.push((file.clone(), fetch_text(&file).await.map_err(|e| format!("{file}: {e}"))?));
    }
    Ok(cars)
}

async fn fetch_text(url: &str) -> Result<String, String> {
    let said = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let window = web_sys::window().ok_or("no page")?;
    let answer = JsFuture::from(window.fetch_with_str(url)).await.map_err(said)?;
    let answer: web_sys::Response = answer.unchecked_into();
    if !answer.ok() {
        return Err(format!("the server answers {}", answer.status()));
    }
    let text = JsFuture::from(answer.text().map_err(said)?).await.map_err(said)?;
    text.as_string().ok_or("no text".into())
}

/// Entry point in the browser: read the options, start the game.
pub fn start() {
    set_panic_hook();
    let query = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    let args = args_from_query(&query);
    wasm_bindgen_futures::spawn_local(async move {
        status("starting...");
        repaint().await;
        match fetch_cars().await.and_then(|cars| crate::car_files::install_texts(&cars)) {
            Ok(()) => crate::run(args),
            Err(why) => failed(&why),
        }
    });
}

/// Panics go to the loading line as well as the browser console (the page would
/// otherwise just stop).
fn set_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        show_panic(info);
        prev(info);
    }));
}

fn show_panic(info: &std::panic::PanicHookInfo) {
    failed(&info.to_string());
}

/// Say on the page, and in the browser's console, why the game does not go on.
pub fn failed(why: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("m7-loading"))
    {
        let _ = el.remove_attribute("hidden");
    }
    status(&format!("the game stopped with an error: {why}"));
    web_sys::console::error_1(&format!("7m: {why}").into());
}

/// Web-only systems: the loading panel, and the panic hook again (Bevy's log plugin installs its own when the app is built).
pub fn install(app: &mut App) {
    app.add_systems(Last, first_frames);
}

fn first_frames(mut n: Local<u32>) {
    *n += 1;
    if *n == 1 {
        set_panic_hook();
    }
    // (a few frames in: the first ones may still be compiling shaders)
    if *n == 3 {
        hide_loading();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_to_args() {
        assert_eq!(
            args_from_query("?scene=lot&quality=low&x=1"),
            ["7m", "--scene", "lot", "--quality", "low"]
        );
        assert_eq!(args_from_query(""), ["7m"]);
        assert_eq!(args_from_query("?at=100%2C20"), ["7m", "--at", "100,20"]);
        // (A browser has no folder of models: the game's are drawn.)
        assert_eq!(args_from_query("?models=a/b"), ["7m"]);
    }
}

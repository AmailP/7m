//! The web build's start (wasm32 only; see `web/` and `web/build.sh`).
//!
//! The page's address gives what the command line gives natively: `?scene=lot`
//! (default the parking lot), `?quality=low|medium|high|auto` (default auto, with the
//! governor), and `?car=NAME`, `?setup=NAME`, `?at=...` as `--car` / `--setup` /
//! `--at` (without `?car=` the car last chosen in the game, kept in the browser). The cars are
//! drawn from the model files in the game (`models`). What cannot be done stops the start with
//! the game's own words on the page, as on the command line. User files go to the browser's storage (`store`).

use crate::car_files::{CarFolder, Folder, ParkedFolder, Read};
use crate::controls::keymap::{cmd_held, is_cmd_key, Platform};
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

/// The cars beside the page (`cars/<key>/`, put there by `web/build.sh`, which lists their
/// folders in `cars/index.txt`: a page cannot look into a folder). A car that does not arrive or
/// has a fault is left out and said, as on the desktop.
async fn fetch_cars() -> Result<(), String> {
    let index = "cars/index.txt";
    let list = fetch_text(index).await.map_err(|e| format!("{index}: {e}"))?;
    let mut read = Read::default();
    for key in list.lines().map(str::trim).filter(|l| !l.is_empty()) {
        read.add(fetch_car(key).await);
    }
    crate::car_files::keep(read)
}

async fn fetch_car(key: &str) -> Result<Folder, String> {
    if !crate::car_files::is_key(key) {
        return Err(format!("cars/index.txt: \"{key}\" is no name of a car's folder"));
    }
    let said = |file: &str, e: String| format!("{file}: {e}");
    let file = format!("cars/{key}/{}", m7_physics::car_file::NAME);
    let text = fetch_text(&file).await.map_err(|e| said(&file, e))?;
    let only_parked = crate::cars::game::is_only_parked(&text);
    let model = format!("cars/{key}/{key}.glb");
    if only_parked {
        let game = crate::cars::game::OnlyParked::read(&file, &text)?;
        let bytes = fetch_bytes(&model).await.map_err(|e| said(&model, e))?;
        return Ok(Folder::Parked(ParkedFolder::new(key, game, (model, bytes))));
    }
    let (car, game) = crate::car_files::parse(&file, &text)?;
    let bytes = fetch_bytes(&model).await.map_err(|e| said(&model, e))?;
    let mut setups = Vec::new();
    for name in game.setups.iter().map(|s| &s.name) {
        crate::setups::valid_setup_name(name).map_err(|e| said(&format!("cars/{key}/{}", m7_physics::car_file::NAME), e))?;
        let file = format!("cars/{key}/setups/{name}.json");
        setups.push((name.clone(), fetch_text(&file).await.map_err(|e| said(&file, e))?));
    }
    Ok(Folder::Car(CarFolder::new(key, car, game, (model, bytes), setups)))
}

fn js_said(e: wasm_bindgen::JsValue) -> String {
    format!("{e:?}")
}

async fn fetch(url: &str) -> Result<web_sys::Response, String> {
    let window = web_sys::window().ok_or("no page")?;
    let answer = JsFuture::from(window.fetch_with_str(url)).await.map_err(js_said)?;
    let answer: web_sys::Response = answer.unchecked_into();
    match answer.ok() {
        true => Ok(answer),
        false => Err(format!("the server answers {}", answer.status())),
    }
}

async fn fetch_text(url: &str) -> Result<String, String> {
    let text = fetch(url).await?.text().map_err(js_said)?;
    let text = JsFuture::from(text).await.map_err(js_said)?;
    text.as_string().ok_or("no text".into())
}

async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    let data = fetch(url).await?.array_buffer().map_err(js_said)?;
    let data = JsFuture::from(data).await.map_err(js_said)?;
    Ok(js_sys::Uint8Array::new(&data).to_vec())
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
        match fetch_cars().await {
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

/// In a browser on an Apple system: a key pressed while Cmd is held is let go when Cmd
/// is. Browsers there often send no key-up for a key released while Cmd is down, so R
/// would stay held after Cmd-R and the next Cmd-R or R would not count as a press. (Runs
/// after Bevy's keyboard input; the native macOS build gets its key-ups from winit.)
pub fn release_cmd_chords(mut input: ResMut<ButtonInput<KeyCode>>, mut held: Local<Vec<KeyCode>>) {
    if Platform::here() != Platform::Apple {
        return;
    }
    if cmd_held(&input) {
        let new: Vec<KeyCode> = input
            .get_just_pressed()
            .copied()
            .filter(|k| !is_cmd_key(*k))
            .collect();
        held.extend(new);
    } else {
        for k in held.drain(..) {
            input.release(k);
        }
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

//! The web build's start (wasm32 only; see `web/` and `web/build.sh`).
//!
//! The page's address gives what the command line gives natively: `?scene=tusa-cefalu`
//! (default the parking lot), `?quality=low|medium|high|auto` (default auto, with the
//! governor), and `?car=hatchback-4x4`, `?car=city-car`, `?car=cup-hatchback`, `?car=saloon` or `?car=bus`, `?setup=NAME`, `?at=...` as `--car` / `--setup` /
//! `--at` (without `?car=` the car last chosen in the game, kept in the browser). A road scene's file is
//! downloaded from `assets/scenes/<name>.m7scene` next to the page first, with its progress
//! on the page's loading line, and handed to `scene` as bytes; then the game starts as
//! natively with those options. User files go to the browser's storage (`store`).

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

fn js_err(v: wasm_bindgen::JsValue) -> String {
    v.as_string()
        .or_else(|| {
            v.dyn_ref::<js_sys::Error>()
                .map(|e| String::from(e.message()))
        })
        .unwrap_or_else(|| format!("{v:?}"))
}

/// Download `url` with the progress on the loading line.
async fn fetch_bytes(url: &str, what: &str) -> Result<Vec<u8>, String> {
    let window = web_sys::window().ok_or("no window")?;
    let resp = JsFuture::from(window.fetch_with_str(url))
        .await
        .map_err(js_err)?;
    let resp: web_sys::Response = resp.dyn_into().map_err(js_err)?;
    if !resp.ok() {
        return Err(format!("HTTP {} for {url}", resp.status()));
    }
    let total = resp
        .headers()
        .get("content-length")
        .ok()
        .flatten()
        .and_then(|v| v.parse::<f64>().ok());
    let body = resp.body().ok_or("empty response")?;
    let reader: web_sys::ReadableStreamDefaultReader =
        body.get_reader().dyn_into().map_err(|e| js_err(e.into()))?;
    let mut buf: Vec<u8> = Vec::with_capacity(total.unwrap_or(0.0) as usize);
    let mut shown = 0usize;
    loop {
        let r = JsFuture::from(reader.read()).await.map_err(js_err)?;
        let done = js_sys::Reflect::get(&r, &"done".into())
            .ok()
            .and_then(|d| d.as_bool())
            .unwrap_or(true);
        if done {
            break;
        }
        let value = js_sys::Reflect::get(&r, &"value".into()).map_err(js_err)?;
        let chunk = js_sys::Uint8Array::new(&value);
        let at = buf.len();
        buf.resize(at + chunk.length() as usize, 0);
        chunk.copy_to(&mut buf[at..]);
        // (every 256 kB)
        if buf.len() - shown >= 1 << 18 {
            shown = buf.len();
            let mb = buf.len() as f64 / 1e6;
            status(&match total {
                Some(t) if t > 0.0 => format!(
                    "loading {what}: {mb:.1} of {:.1} MB ({:.0} %)",
                    t / 1e6,
                    (100.0 * buf.len() as f64 / t).min(100.0)
                ),
                _ => format!("loading {what}: {mb:.1} MB"),
            });
        }
    }
    Ok(buf)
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

/// Entry point in the browser: read the options, download the scene, start the game.
pub fn start() {
    set_panic_hook();
    let query = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    let mut args = args_from_query(&query);
    wasm_bindgen_futures::spawn_local(async move {
        let scene = args
            .iter()
            .position(|a| a == "--scene")
            .and_then(|i| args.get(i + 1))
            .and_then(|n| crate::scene::SceneId::parse(n))
            .filter(|id| *id != crate::scene::SceneId::Lot);
        if let Some(id) = scene {
            let file = id.file().unwrap_or_default();
            let url = format!("assets/scenes/{file}");
            status(&format!("loading {}...", id.label()));
            match fetch_bytes(&url, id.label()).await {
                Ok(bytes) => {
                    crate::scene::web_bytes::provide(id, bytes);
                    status(&format!("building {}...", id.label()));
                }
                Err(e) => {
                    status(&format!(
                        "could not load {} ({e}); starting in the parking lot",
                        id.label()
                    ));
                    // (and `--at`: a place on that road is no place in the lot)
                    for opt in ["--scene", "--at"] {
                        if let Some(i) = args.iter().position(|a| a == opt) {
                            args.drain(i..(i + 2).min(args.len()));
                        }
                    }
                }
            }
        } else {
            status("starting...");
        }
        repaint().await;
        crate::run(args);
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
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("m7-loading"))
    {
        let _ = el.remove_attribute("hidden");
    }
    status(&format!("the game stopped with an error: {info}"));
    web_sys::console::error_1(&format!("7m: {info}").into());
}

/// Web-only systems: the streaming builds on the main thread, the loading panel, and
/// the panic hook again (Bevy's log plugin installs its own when the app is built).
pub fn install(app: &mut App) {
    app.add_plugins(crate::stream::web::PumpPlugin)
        .add_systems(Last, first_frames);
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
            args_from_query("?scene=tusa-cefalu&quality=low&x=1"),
            ["7m", "--scene", "tusa-cefalu", "--quality", "low"]
        );
        assert_eq!(args_from_query(""), ["7m"]);
        assert_eq!(args_from_query("?at=100%2C20"), ["7m", "--at", "100,20"]);
    }
}

//! The tuning page: the control channel's port also answers plain HTTP, serving one page
//! (`control_page.html`, built in) that shows live telemetry and the setup's tabs, for a
//! browser on this computer or, with `--control-lan`, on a phone or tablet on the same
//! network.
//!
//! Every connection's first line decides what it is (`control::serve_client`): a JSON
//! object starts the JSON-lines channel of `m7-mcp` (from this computer only), an HTTP
//! request line comes here, anything else is refused and the connection closed. So a
//! command smuggled in the body of a browser's request never reaches the JSON-lines
//! channel.
//!
//! The page itself holds nothing secret and is served to anyone who can reach the port.
//! What it calls is guarded by the run's key (`Access::key`), which the page's address
//! carries (`/?key=...`) and the game shows (start-up line, toast, setup drawer):
//!
//! - `POST /api` runs one command object, the same as a JSON line. It needs the key in an
//!   `X-M7-Key` header and a JSON content type. Both make a browser ask first
//!   (a CORS preflight, `OPTIONS`) before another site's page may send it, and that
//!   question is refused (405, no CORS headers), so no other site's page gets through
//!   even if it guessed the key.
//! - `GET /events?key=...` streams the car's status (`status`) ten times a second as
//!   server-sent events (an `EventSource` cannot send headers, hence the key in the
//!   query). Another site cannot read the stream (no CORS headers).
//! - A request whose `Origin` names another site than the one it was sent to is refused,
//!   and so is one the browser marks as sent by another site (`Sec-Fetch-Site`), which
//!   covers requests without an `Origin` (an image or a no-cors fetch probing `/events`).
//! - The `Host` must be an IP address or `localhost`, with the game's port: a web site
//!   whose name was re-pointed at this computer (DNS rebinding) names itself there, so its
//!   requests are refused although its page would count them as its own.
//! - A wrong key is answered after a second, so keys cannot be tried quickly.
//!
//! One request per connection (`Connection: close`), plain `std::net`, no new dependency.

use crate::control::Request;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::Duration;

/// The page, built into the binary.
const PAGE: &str = include_str!("control_page.html");
/// Longest request header line, and most header lines [bytes, lines].
const MAX_HEADER_LINE: u64 = 8 << 10;
const MAX_HEADERS: usize = 64;
/// Longest request body [bytes] (a command object is a few hundred bytes).
const MAX_BODY: usize = 64 << 10;
/// Interval of the live status stream [ms]: 10 Hz, enough for the page's dials and plots
/// and cheap for the frame that answers it (one `status` per client per 100 ms).
pub const EVENT_MS: u64 = 100;
/// How long a page request waits for the game's answer [s].
const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// How long a wrong key waits for its answer.
const WRONG_KEY_WAIT: Duration = Duration::from_secs(1);
/// How long a stream write may block before the page is taken as gone (a client that
/// stops reading but keeps the connection open).
const WRITE_WAIT: Duration = Duration::from_secs(10);

/// Who may use the page's calls.
#[derive(Clone, Debug)]
pub struct Access {
    /// The run's key: `--control-key`, or a new random one each run (`new_key`).
    pub key: String,
    /// The port the game listens on (the only one a request's `Host` may name).
    pub port: u16,
}

/// What the first line of a connection is.
#[derive(Debug, PartialEq, Eq)]
pub enum FirstLine {
    /// A JSON object: the JSON-lines channel (`m7-mcp`).
    Json,
    /// An HTTP/1.x request line: this module.
    Http,
    /// Anything else: refused.
    Other,
}

pub fn classify(line: &str) -> FirstLine {
    let t = line.trim();
    if t.starts_with('{') {
        return FirstLine::Json;
    }
    let mut parts = t.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return FirstLine::Other;
    };
    let method_ok = !method.is_empty() && method.len() <= 16 && method.bytes().all(|b| b.is_ascii_uppercase());
    if method_ok && target.starts_with('/') && (version == "HTTP/1.1" || version == "HTTP/1.0") {
        FirstLine::Http
    } else {
        FirstLine::Other
    }
}

/// A new key for this run: 10 characters from an alphabet without look-alikes (no 0/o,
/// 1/l/i), about 49 bits, from the standard library's randomly seeded hasher (seeded from
/// the operating system's random source) over the time and the process id.
pub fn new_key() -> String {
    use std::hash::{BuildHasher, Hash, Hasher};
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    std::process::id().hash(&mut h);
    std::time::SystemTime::now().hash(&mut h);
    let mut x = h.finish();
    (0..10)
        .map(|_| {
            let c = ALPHABET[(x % ALPHABET.len() as u64) as usize] as char;
            x /= ALPHABET.len() as u64;
            c
        })
        .collect()
}

/// `--control-key`'s check: 10 to 64 of lowercase letters, digits and '-' (at least as
/// long as a random key).
pub fn check_key(k: &str) -> Result<(), String> {
    let ok = (10..=64).contains(&k.len())
        && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(format!("'{k}' is not a key: 10 to 64 lowercase letters, digits or '-'"))
    }
}

/// A parsed request (method, path, query, lower-case header names, body).
#[derive(Debug, Default)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub query: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// A query parameter's value (no percent-decoding: keys are plain characters).
    pub fn param(&self, name: &str) -> Option<&str> {
        self.query.split('&').find_map(|kv| {
            let (k, v) = kv.split_once('=')?;
            (k == name).then_some(v)
        })
    }
}

/// Reads the headers and body after the request line `first`.
pub fn read_request<R: BufRead>(first: &str, r: &mut R) -> Result<HttpRequest, String> {
    let mut parts = first.trim().split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut req = HttpRequest {
        method,
        path: path.to_string(),
        query: query.to_string(),
        ..Default::default()
    };
    loop {
        let mut line = String::new();
        let n = r
            .by_ref()
            .take(MAX_HEADER_LINE)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("connection closed in the headers".into());
        }
        if !line.ends_with('\n') {
            return Err("header line too long".into());
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if req.headers.len() >= MAX_HEADERS {
            return Err("too many headers".into());
        }
        let (n, v) = line.split_once(':').ok_or("malformed header")?;
        req.headers.push((n.trim().to_ascii_lowercase(), v.trim().to_string()));
    }
    if req.header("transfer-encoding").is_some() {
        return Err("chunked bodies are not accepted".into());
    }
    let len: usize = match req.header("content-length") {
        Some(v) => v.parse().map_err(|_| "bad content-length")?,
        None => 0,
    };
    if len > MAX_BODY {
        return Err("body too large".into());
    }
    req.body = vec![0; len];
    r.read_exact(&mut req.body).map_err(|e| e.to_string())?;
    Ok(req)
}

/// What to do with a request, decided without the network (tested on its own).
#[derive(Debug, PartialEq)]
pub enum Route {
    Page,
    NoContent,
    /// Run this command object.
    Command(Value),
    /// Stream the status.
    Events,
    /// Answer with this status and message.
    Refuse(u16, &'static str),
}

/// Whether a `Host` header names this game: an IP address or `localhost`, with its port.
pub fn host_ok(host: &str, port: u16) -> bool {
    let (name, p) = match host.rsplit_once(':') {
        Some((n, p)) if !n.is_empty() => (n, p),
        _ => return false,
    };
    if p.parse::<u16>() != Ok(port) {
        return false;
    }
    let name = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')).unwrap_or(name);
    name.eq_ignore_ascii_case("localhost") || name.parse::<std::net::IpAddr>().is_ok()
}

pub fn route(req: &HttpRequest, access: &Access) -> Route {
    // Another site's page: its browser asks first (CORS preflight). The answer is no.
    if req.method == "OPTIONS" {
        return Route::Refuse(405, "cross-site requests are not accepted");
    }
    // A name re-pointed at this computer (DNS rebinding), or no Host at all.
    let Some(host) = req.header("host") else {
        return Route::Refuse(400, "no Host");
    };
    if !host_ok(host, access.port) {
        return Route::Refuse(403, "open the page by this computer's address, not a name");
    }
    // A request whose Origin is another site than the one it was sent to.
    if let Some(origin) = req.header("origin") {
        if origin != format!("http://{host}") {
            return Route::Refuse(403, "request from another site");
        }
    }
    // The browser's own word on who sent it (sent on every request by current browsers;
    // "none" is an address typed or bookmarked).
    if let Some(site) = req.header("sec-fetch-site") {
        if site != "same-origin" && site != "none" {
            return Route::Refuse(403, "request from another site");
        }
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => Route::Page,
        ("GET", "/favicon.ico") => Route::NoContent,
        ("POST", "/api") => {
            if req.header("x-m7-key") != Some(access.key.as_str()) {
                return Route::Refuse(401, "wrong or missing key");
            }
            let json_type = req
                .header("content-type")
                .is_some_and(|t| t.split(';').next().unwrap_or("").trim() == "application/json");
            if !json_type {
                return Route::Refuse(415, "the body must be application/json");
            }
            match serde_json::from_slice::<Value>(&req.body) {
                Ok(v) if v.is_object() => Route::Command(v),
                _ => Route::Refuse(400, "the body must be one JSON object"),
            }
        }
        ("GET", "/events") => {
            if req.param("key") != Some(access.key.as_str()) {
                return Route::Refuse(401, "wrong or missing key");
            }
            Route::Events
        }
        ("GET", _) | ("POST", _) => Route::Refuse(404, "not found"),
        _ => Route::Refuse(405, "method not allowed"),
    }
}

fn respond(out: &mut TcpStream, code: u16, ctype: &str, body: &[u8]) {
    let reason = match code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        415 => "Unsupported Media Type",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = out.write_all(head.as_bytes());
    let _ = out.write_all(body);
    let _ = out.flush();
}

/// Hands one command line to the game and waits for its answer.
fn ask(tx: &Sender<Request>, line: String) -> Option<String> {
    let (rtx, rrx) = mpsc::channel();
    tx.send(Request { line, reply: rtx }).ok()?;
    rrx.recv_timeout(ANSWER_WAIT).ok()
}

/// Serves one HTTP request whose request line `first` has been read.
pub fn serve(
    first: &str,
    mut reader: BufReader<TcpStream>,
    mut out: TcpStream,
    tx: &Sender<Request>,
    access: &Access,
    web_clients: &Arc<AtomicUsize>,
) {
    let req = match read_request(first, &mut reader) {
        Ok(r) => r,
        Err(e) => {
            respond(&mut out, 400, "text/plain; charset=utf-8", e.as_bytes());
            return;
        }
    };
    match route(&req, access) {
        Route::Page => respond(&mut out, 200, "text/html; charset=utf-8", PAGE.as_bytes()),
        Route::NoContent => respond(&mut out, 204, "text/plain", b""),
        Route::Refuse(code, why) => {
            if code == 401 {
                // A wrong key: slowly, so keys cannot be tried quickly.
                std::thread::sleep(WRONG_KEY_WAIT);
            }
            let body = json!({"ok": false, "error": why}).to_string();
            respond(&mut out, code, "application/json", body.as_bytes());
        }
        Route::Command(v) => {
            let reply = ask(tx, v.to_string())
                .unwrap_or_else(|| json!({"ok": false, "error": "the simulator did not answer in time"}).to_string());
            respond(&mut out, 200, "application/json", reply.as_bytes());
        }
        Route::Events => {
            let _ = out.set_write_timeout(Some(WRITE_WAIT));
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n";
            if out.write_all(head.as_bytes()).is_err() {
                return;
            }
            web_clients.fetch_add(1, Ordering::SeqCst);
            let _guard = Count(web_clients.clone());
            let status = json!({"cmd": "status"}).to_string();
            loop {
                let Some(reply) = ask(tx, status.clone()) else { return };
                if write!(out, "data: {reply}\n\n").and_then(|_| out.flush()).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(EVENT_MS));
            }
        }
    }
}

struct Count(Arc<AtomicUsize>);
impl Drop for Count {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// This computer's address on the local network, as a phone would reach it: the source
/// address of the route to an outside address. Connecting a UDP socket sends nothing.
pub fn lan_address() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    // (TEST-NET-1, RFC 5737: never answered, only routed.)
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access() -> Access {
        Access {
            key: "abcdefgh23".into(),
            port: 47777,
        }
    }

    fn req(text: &str) -> HttpRequest {
        let (first, rest) = text.split_once("\r\n").unwrap();
        read_request(first, &mut rest.as_bytes()).unwrap()
    }

    #[test]
    fn first_lines_are_told_apart() {
        assert_eq!(classify("{\"cmd\":\"status\"}\n"), FirstLine::Json);
        assert_eq!(classify("  {\"cmd\":\"status\"}\r\n"), FirstLine::Json);
        assert_eq!(classify("GET / HTTP/1.1\r\n"), FirstLine::Http);
        assert_eq!(classify("POST /api?x=1 HTTP/1.0\n"), FirstLine::Http);
        assert_eq!(classify("hello\n"), FirstLine::Other);
        assert_eq!(classify("GET / HTTP/2\r\n"), FirstLine::Other);
        assert_eq!(classify("get / HTTP/1.1\r\n"), FirstLine::Other);
        assert_eq!(classify("GET relative HTTP/1.1\r\n"), FirstLine::Other);
        assert_eq!(classify("[1, 2]\n"), FirstLine::Other);
    }

    #[test]
    fn keys_are_new_each_time_and_typeable() {
        let (a, b) = (new_key(), new_key());
        assert_ne!(a, b);
        for k in [&a, &b] {
            assert_eq!(k.len(), 10);
            assert!(check_key(k).is_ok(), "{k}");
            assert!(!k.contains(['0', 'o', '1', 'l', 'i']), "{k}");
        }
        assert!(check_key("short-key").is_err());
        assert!(check_key("Has-Upper-Case").is_err());
        assert!(check_key("my-garage-7").is_ok());
    }

    #[test]
    fn hosts_must_name_this_computer_by_address() {
        for h in ["127.0.0.1:47777", "localhost:47777", "LOCALHOST:47777", "[::1]:47777", "192.168.1.5:47777", "[fe80::1]:47777"] {
            assert!(host_ok(h, 47777), "{h}");
        }
        for h in ["127.0.0.1:80", "127.0.0.1", "evil.example:47777", "mac.local:47777", ":47777", "localhost:x", "127.0.0.1.evil.example:47777"] {
            assert!(!host_ok(h, 47777), "{h}");
        }
    }

    #[test]
    fn requests_are_read() {
        let r = req("POST /api?a=1&key=k HTTP/1.1\r\nHost: 127.0.0.1:47777\r\nContent-Type: application/json\r\nContent-Length: 17\r\n\r\n{\"cmd\":\"status\"}\n");
        assert_eq!(r.method, "POST");
        assert_eq!(r.path, "/api");
        assert_eq!(r.param("key"), Some("k"));
        assert_eq!(r.param("b"), None);
        assert_eq!(r.header("host"), Some("127.0.0.1:47777"));
        assert_eq!(r.body, b"{\"cmd\":\"status\"}\n");
        let (first, rest) = ("POST /api HTTP/1.1", "Content-Length: 999999\r\n\r\n");
        assert!(read_request(first, &mut rest.as_bytes()).is_err());
        let rest = "Transfer-Encoding: chunked\r\n\r\n";
        assert!(read_request(first, &mut rest.as_bytes()).is_err());
    }

    #[test]
    fn the_page_is_open_and_its_calls_need_the_key() {
        let a = access();
        assert_eq!(route(&req("GET / HTTP/1.1\r\nHost: 192.168.1.5:47777\r\n\r\n"), &a), Route::Page);
        assert_eq!(route(&req("GET / HTTP/1.1\r\nHost: localhost:47777\r\nSec-Fetch-Site: none\r\n\r\n"), &a), Route::Page);
        let api = |headers: &str, body: &str| {
            route(
                &req(&format!(
                    "POST /api HTTP/1.1\r\nHost: 127.0.0.1:47777\r\n{headers}Content-Length: {}\r\n\r\n{body}",
                    body.len()
                )),
                &a,
            )
        };
        let cmd = "{\"cmd\":\"reset_car\"}";
        assert_eq!(
            api("X-M7-Key: abcdefgh23\r\nContent-Type: application/json\r\n", cmd),
            Route::Command(json!({"cmd": "reset_car"}))
        );
        assert_eq!(api("Content-Type: application/json\r\n", cmd), Route::Refuse(401, "wrong or missing key"));
        assert_eq!(
            api("X-M7-Key: wrong\r\nContent-Type: application/json\r\n", cmd),
            Route::Refuse(401, "wrong or missing key")
        );
        // A body another site's page could send without asking first (text/plain).
        assert_eq!(
            api("X-M7-Key: abcdefgh23\r\nContent-Type: text/plain\r\n", cmd),
            Route::Refuse(415, "the body must be application/json")
        );
        assert_eq!(
            api("X-M7-Key: abcdefgh23\r\nContent-Type: application/json\r\n", "[1]"),
            Route::Refuse(400, "the body must be one JSON object")
        );
        let events = |q: &str| route(&req(&format!("GET /events{q} HTTP/1.1\r\nHost: [::1]:47777\r\n\r\n")), &a);
        assert_eq!(events("?key=abcdefgh23"), Route::Events);
        assert_eq!(events(""), Route::Refuse(401, "wrong or missing key"));
        assert_eq!(events("?key=nope"), Route::Refuse(401, "wrong or missing key"));
    }

    #[test]
    fn other_sites_are_refused() {
        let a = access();
        // The browser's question before a cross-site call: refused, no CORS headers.
        let pre = req("OPTIONS /api HTTP/1.1\r\nHost: 127.0.0.1:47777\r\nOrigin: https://example.com\r\n\r\n");
        assert_eq!(route(&pre, &a), Route::Refuse(405, "cross-site requests are not accepted"));
        // A call that names another site as its origin, even with the key.
        let x = req("POST /api HTTP/1.1\r\nHost: 127.0.0.1:47777\r\nOrigin: https://example.com\r\nX-M7-Key: abcdefgh23\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}");
        assert_eq!(route(&x, &a), Route::Refuse(403, "request from another site"));
        // The page's own calls carry its own origin.
        let own = req("POST /api HTTP/1.1\r\nHost: 192.168.1.5:47777\r\nOrigin: http://192.168.1.5:47777\r\nX-M7-Key: abcdefgh23\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}");
        assert_eq!(route(&own, &a), Route::Command(json!({})));
        // DNS rebinding: another site's name re-pointed here names itself in Host, and
        // its page's Origin agrees with it. Refused, key or not.
        let rebound = req("POST /api HTTP/1.1\r\nHost: evil.example:47777\r\nOrigin: http://evil.example:47777\r\nX-M7-Key: abcdefgh23\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}");
        assert_eq!(route(&rebound, &a), Route::Refuse(403, "open the page by this computer's address, not a name"));
        assert_eq!(route(&req("GET / HTTP/1.1\r\n\r\n"), &a), Route::Refuse(400, "no Host"));
        // Another site probing /events with an image (no Origin): the browser says so.
        let probe = req("GET /events?key=abcdefgh23 HTTP/1.1\r\nHost: 127.0.0.1:47777\r\nSec-Fetch-Site: cross-site\r\n\r\n");
        assert_eq!(route(&probe, &a), Route::Refuse(403, "request from another site"));
        let own = req("GET /events?key=abcdefgh23 HTTP/1.1\r\nHost: 127.0.0.1:47777\r\nSec-Fetch-Site: same-origin\r\n\r\n");
        assert_eq!(route(&own, &a), Route::Events);
        assert_eq!(
            route(&req("DELETE /api HTTP/1.1\r\nHost: 127.0.0.1:47777\r\n\r\n"), &a),
            Route::Refuse(405, "method not allowed")
        );
        assert_eq!(
            route(&req("GET /secret HTTP/1.1\r\nHost: 127.0.0.1:47777\r\n\r\n"), &a),
            Route::Refuse(404, "not found")
        );
    }
}

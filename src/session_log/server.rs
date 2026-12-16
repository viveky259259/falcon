//! A read-only, loopback-only HTTP server for session data, so the Falcon
//! DevTools extension (and a browser) can show sessions, live while an agent
//! works.
//!
//! Routes:
//! - `GET /api/info` — identifies the server (the extension scans for it).
//! - `GET /api/sessions` — every session, newest first.
//! - `GET /api/sessions/<id>` — one session's page data (see [`super::report`]).
//! - `GET /sessions/<id>/` — the session page; it polls for new calls.
//! - `GET /sessions/<id>/images/<n>.png` — a screenshot.
//!
//! Hardening: binds 127.0.0.1 only; refuses requests whose `Host` is not a
//! loopback name (DNS rebinding) or listed in `FALCON_SESSION_HOSTS` (see
//! [`super::trusted_hosts`]); sends CORS headers only to loopback origins
//! (DevTools runs on localhost), so other web pages cannot read the data;
//! never joins request text into a path (ids are matched against folder
//! names, image names against a fixed pattern).

use super::trusted_hosts::{is_loopback_host, is_trusted_host};
use super::{list_session_dirs, read_meta, report, Session, IMAGES_DIR};
use anyhow::{Context, Result};
use serde_json::json;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const DEFAULT_PORT: u16 = 9187;
/// Ports tried after the default, so several servers can run at once.
pub const PORT_SPAN: u16 = 10;
pub const SERVER_ID: &str = "falcon-session";
const MAX_REQUEST_BYTES: usize = 16 * 1024;
/// Whole-request read deadline (not per read), as in `falcon x api`.
const CLIENT_TIMEOUT: Duration = Duration::from_secs(2);
/// Connections handled at once; more are closed straight away.
const MAX_CONNECTIONS: usize = 32;

/// What a server serves: session folders, and the session its own process is
/// recording (live, as are CLI sessions still in their idle window).
struct Served {
    dirs: Vec<PathBuf>,
    live: Option<String>,
}

/// Bind `port`, or the first free port in the default range when `None`.
pub fn bind(port: Option<u16>) -> Result<TcpListener> {
    let ports: Vec<u16> = match port {
        Some(p) => vec![p],
        None => (DEFAULT_PORT..DEFAULT_PORT + PORT_SPAN).collect(),
    };
    ports
        .iter()
        .find_map(|p| TcpListener::bind(("127.0.0.1", *p)).ok())
        .with_context(|| format!("no free port in {ports:?} on 127.0.0.1"))
}

/// Serve the sessions in `dirs` from a background thread; `live` is the id
/// being recorded by this process. Returns the base URL.
pub fn spawn(dirs: Vec<PathBuf>, live: Option<String>) -> Result<String> {
    let listener = bind(None)?;
    let url = base_url(&listener)?;
    std::thread::Builder::new()
        .name("falcon-session-server".into())
        .spawn(move || serve(listener, dirs, live))?;
    Ok(url)
}

pub fn base_url(listener: &TcpListener) -> Result<String> {
    Ok(format!(
        "http://127.0.0.1:{}",
        listener.local_addr()?.port()
    ))
}

/// Answer requests until the process exits.
pub fn serve(listener: TcpListener, dirs: Vec<PathBuf>, live: Option<String>) {
    static ACTIVE: AtomicUsize = AtomicUsize::new(0);
    let served = Arc::new(Served { dirs, live });
    for stream in listener.incoming().flatten() {
        if ACTIVE.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            ACTIVE.fetch_sub(1, Ordering::SeqCst);
            continue; // Dropping the stream closes it.
        }
        let served = Arc::clone(&served);
        // One short-lived thread per request: everything here is local and read-only.
        let spawned = std::thread::Builder::new().spawn(move || {
            handle(stream, &served);
            ACTIVE.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            ACTIVE.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

struct Response {
    status: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
    location: Option<String>,
}

impl Response {
    fn ok(content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: "200 OK",
            content_type,
            body: body.into(),
            location: None,
        }
    }
    fn json(value: &serde_json::Value) -> Self {
        Self::ok("application/json", value.to_string())
    }
    fn error(status: &'static str, message: &str) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8",
            body: message.as_bytes().to_vec(),
            location: None,
        }
    }
    fn redirect(to: String) -> Self {
        Self {
            status: "302 Found",
            content_type: "text/plain; charset=utf-8",
            body: Vec::new(),
            location: Some(to),
        }
    }
}

fn handle(mut stream: TcpStream, served: &Served) {
    let _ = stream.set_write_timeout(Some(CLIENT_TIMEOUT));
    let Some(head) = read_head(&mut stream) else {
        return;
    };
    let (response, origin) = respond(&head, served);
    let head_only = head.starts_with("HEAD ");
    let _ = stream.write_all(response_head(&response, origin.as_deref()).as_bytes());
    if !head_only {
        let _ = stream.write_all(&response.body);
    }
    let _ = stream.flush();
}

fn read_head(stream: &mut TcpStream) -> Option<String> {
    let deadline = Instant::now() + CLIENT_TIMEOUT;
    let mut bytes = Vec::new();
    let mut buf = [0u8; 2048];
    while !bytes.windows(4).any(|w| w == b"\r\n\r\n") {
        if bytes.len() > MAX_REQUEST_BYTES {
            return None;
        }
        let left = deadline.checked_duration_since(Instant::now())?;
        stream
            .set_read_timeout(Some(left.max(Duration::from_millis(1))))
            .ok()?;
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        bytes.extend_from_slice(&buf[..n]);
    }
    String::from_utf8(bytes).ok()
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.split("\r\n").skip(1).find_map(|line| {
        let (k, v) = line.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

/// `Host: 127.0.0.1:9187` → `127.0.0.1`; `[::1]:9187` → `[::1]`.
fn host_name(authority: &str) -> &str {
    if let Some(end) = authority.find(']') {
        return &authority[..=end];
    }
    authority.split(':').next().unwrap_or(authority)
}

/// The origin to allow, when it is a loopback http(s) origin.
fn allowed_origin(head: &str) -> Option<String> {
    let origin = header(head, "origin")?;
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))?;
    is_loopback_host(host_name(rest)).then(|| origin.to_string())
}

fn respond(head: &str, served: &Served) -> (Response, Option<String>) {
    let mut parts = head.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let host_ok = header(head, "host").is_some_and(|h| is_trusted_host(host_name(h)));
    if !host_ok {
        return (
            Response::error("403 Forbidden", "loopback Host required"),
            None,
        );
    }
    let origin = allowed_origin(head);
    if method != "GET" && method != "HEAD" {
        return (
            Response::error("405 Method Not Allowed", "read-only"),
            origin,
        );
    }
    let path = target.split(['?', '#']).next().unwrap_or("");
    (route(path, served), origin)
}

/// Session folders, newest first; reads only each `session.json`.
fn sessions(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut all: Vec<(u128, PathBuf)> = dirs
        .iter()
        .flat_map(|d| list_session_dirs(d))
        .map(|dir| (read_meta(&dir).map_or(0, |m| m.started_unix_ms), dir))
        .collect();
    all.sort_by_key(|(started, _)| std::cmp::Reverse(*started));
    all.into_iter().map(|(_, dir)| dir).collect()
}

/// Load one session, matching `id` against folder names (never joined as a path).
fn find_session(dirs: &[PathBuf], id: &str) -> Option<Session> {
    dirs.iter()
        .flat_map(|d| list_session_dirs(d))
        .find(|dir| dir.file_name().and_then(|n| n.to_str()) == Some(id))
        .and_then(|dir| Session::load(&dir).ok())
}

fn route(path: &str, served: &Served) -> Response {
    let dirs = served.dirs.as_slice();
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match segments.as_slice() {
        ["api", "info"] => Response::json(&json!({
            "server": SERVER_ID,
            "falcon_version": env!("CARGO_PKG_VERSION"),
            "sessions_dirs": dirs,
        })),
        ["api", "sessions"] => Response::json(&session_list(served)),
        ["api", "sessions", id] => match find_session(dirs, id) {
            Some(s) => match report::report_data(
                &s,
                &report::ReportOptions {
                    session_live: is_live(served, &s),
                    ..Default::default()
                },
            ) {
                Ok(data) => Response::json(&data),
                Err(e) => Response::error("500 Internal Server Error", &e.to_string()),
            },
            None => Response::error("404 Not Found", "no such session"),
        },
        ["sessions", id] if !path.ends_with('/') => Response::redirect(format!("/sessions/{id}/")),
        ["sessions", id] => match find_session(dirs, id) {
            Some(s) => page(&s, is_live(served, &s)),
            None => Response::error("404 Not Found", "no such session"),
        },
        ["sessions", id, dir, name] if *dir == IMAGES_DIR && is_image_name(name) => {
            match find_session(dirs, id)
                .and_then(|s| std::fs::read(s.dir.join(IMAGES_DIR).join(name)).ok())
            {
                Some(bytes) => Response::ok("image/png", bytes),
                None => Response::error("404 Not Found", "no such image"),
            }
        }
        [] => match sessions(dirs)
            .first()
            .and_then(|d| d.file_name()?.to_str().map(String::from))
        {
            Some(id) => Response::redirect(format!("/sessions/{id}/")),
            None => Response::error("404 Not Found", "no Falcon sessions recorded yet"),
        },
        _ => Response::error("404 Not Found", "not found"),
    }
}

/// Recorded by this process, or a CLI session used in the last 30 minutes.
fn is_live(served: &Served, session: &Session) -> bool {
    served.live.as_deref() == Some(session.meta.id.as_str()) || super::cli::is_active(session)
}

fn page(session: &Session, session_live: bool) -> Response {
    let options = report::ReportOptions {
        embed_images: false,
        live: true,
        session_live,
    };
    match report::render_html(session, &options) {
        Ok(html) => Response::ok("text/html; charset=utf-8", html),
        Err(e) => Response::error("500 Internal Server Error", &e.to_string()),
    }
}

fn session_list(served: &Served) -> serde_json::Value {
    let rows: Vec<_> = sessions(&served.dirs)
        .iter()
        .filter_map(|dir| Session::load(dir).ok())
        .map(|s| {
            json!({
                "live": is_live(served, &s),
                "id": s.meta.id,
                "project": s.meta.project,
                "started_unix_ms": s.meta.started_unix_ms,
                "ended_unix_ms": s.meta.ended_unix_ms,
                "client": s.meta.client,
                "calls": s.events.len(),
                "failed": s.events.iter().filter(|e| !e.ok).count(),
                "page": format!("/sessions/{}/", s.meta.id),
            })
        })
        .collect();
    json!(rows)
}

/// `0012-0.png`: the names the recorder writes.
fn is_image_name(name: &str) -> bool {
    name.strip_suffix(".png").is_some_and(|stem| {
        let (seq, idx) = stem.split_once('-').unwrap_or(("", ""));
        !seq.is_empty()
            && !idx.is_empty()
            && seq.bytes().chain(idx.bytes()).all(|b| b.is_ascii_digit())
    })
}

fn response_head(r: &Response, origin: Option<&str>) -> String {
    let mut head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        r.status,
        r.content_type,
        r.body.len()
    );
    if let Some(to) = &r.location {
        head.push_str(&format!("Location: {to}\r\n"));
    }
    if r.content_type.starts_with("text/html") {
        // DevTools (Wasm build) is cross-origin isolated: a framed page must
        // opt in with COEP + CORP. frame-ancestors keeps it to local pages.
        head.push_str(
            "Cross-Origin-Embedder-Policy: require-corp\r\n\
             Cross-Origin-Resource-Policy: cross-origin\r\n\
             Content-Security-Policy: frame-ancestors 'self' http://localhost:* http://127.0.0.1:* http://[::1]:*\r\n",
        );
    }
    if let Some(origin) = origin {
        head.push_str(&format!(
            "Access-Control-Allow-Origin: {origin}\r\nVary: Origin\r\n"
        ));
    }
    head.push_str("\r\n");
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Served {
        Served {
            dirs: Vec::new(),
            live: None,
        }
    }

    fn served(dirs: &[PathBuf], live: Option<&str>) -> Served {
        Served {
            dirs: dirs.to_vec(),
            live: live.map(String::from),
        }
    }

    fn req(path: &str, host: &str, origin: Option<&str>) -> String {
        let mut s = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n");
        if let Some(o) = origin {
            s.push_str(&format!("Origin: {o}\r\n"));
        }
        s + "\r\n"
    }

    #[test]
    fn non_loopback_host_is_refused() {
        let (r, _) = respond(&req("/api/info", "evil.example:9187", None), &none());
        assert_eq!(r.status, "403 Forbidden");
        let (r, _) = respond(&req("/api/info", "127.0.0.1:9187", None), &none());
        assert_eq!(r.status, "200 OK");
        let (r, _) = respond(&req("/api/info", "[::1]:9187", None), &none());
        assert_eq!(r.status, "200 OK");
    }

    #[test]
    fn cors_is_only_granted_to_loopback_origins() {
        let (_, o) = respond(
            &req("/api/info", "localhost:9187", Some("http://localhost:9100")),
            &none(),
        );
        assert_eq!(o.as_deref(), Some("http://localhost:9100"));
        let (_, o) = respond(
            &req("/api/info", "localhost:9187", Some("https://evil.example")),
            &none(),
        );
        assert_eq!(o, None);
        let (_, o) = respond(
            &req(
                "/api/info",
                "localhost:9187",
                Some("http://localhost.evil.example"),
            ),
            &none(),
        );
        assert_eq!(o, None);
    }

    #[test]
    fn pages_can_only_be_framed_by_local_pages() {
        let page = response_head(&Response::ok("text/html; charset=utf-8", "x"), None);
        assert!(page.contains("Cross-Origin-Embedder-Policy: require-corp"));
        assert!(page.contains("frame-ancestors 'self' http://localhost:*"));
        let json = response_head(&Response::json(&json!({})), Some("http://localhost:9100"));
        assert!(!json.contains("frame-ancestors"));
        assert!(json.contains("Access-Control-Allow-Origin: http://localhost:9100"));
    }

    #[test]
    fn writes_are_refused_and_paths_cannot_escape() {
        let post = "POST /api/sessions HTTP/1.1\r\nHost: localhost\r\n\r\n";
        assert_eq!(respond(post, &none()).0.status, "405 Method Not Allowed");
        assert!(!is_image_name("../../etc/passwd"));
        assert!(!is_image_name("0001-0.png.exe"));
        assert!(is_image_name("0012-0.png"));
        let tmp = tempfile::tempdir().unwrap();
        let r = route(
            "/sessions/../../x/images/0001-0.png",
            &served(&[tmp.path().to_path_buf()], None),
        );
        assert_eq!(r.status, "404 Not Found");
    }

    #[test]
    fn serves_a_recorded_session() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".falcon-data/sessions/9-9");
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(
            dir.join("session.json"),
            r#"{"schema_version":1,"id":"9-9","started_unix_ms":5,"falcon_version":"0","project":"/p"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("events.jsonl"),
            r#"{"seq":1,"tool":"score","args":{},"ok":true,"started_unix_ms":6,"duration_ms":1,"result":{"overall":90},"images":["images/0001-0.png"]}"#,
        )
        .unwrap();
        std::fs::write(dir.join("images/0001-0.png"), b"png").unwrap();
        let dirs = served(&[tmp.path().join(".falcon-data/sessions")], None);

        let list: serde_json::Value =
            serde_json::from_slice(&route("/api/sessions", &dirs).body).unwrap();
        assert_eq!(list[0]["id"], "9-9");
        assert_eq!(list[0]["calls"], 1);
        assert_eq!(list[0]["live"], false);
        let data: serde_json::Value =
            serde_json::from_slice(&route("/api/sessions/9-9", &dirs).body).unwrap();
        assert_eq!(data["events"][0]["result"]["overall"], 90);
        assert_eq!(route("/sessions/9-9/images/0001-0.png", &dirs).body, b"png");
        let page = route("/sessions/9-9/", &dirs);
        assert!(String::from_utf8(page.body)
            .unwrap()
            .contains("const LIVE = true"));
        assert_eq!(
            route("/", &dirs).location.as_deref(),
            Some("/sessions/9-9/")
        );

        // Only the session this process is recording is live, whatever
        // session.json says (a crashed recorder never writes its end time).
        let recording = served(&[tmp.path().join(".falcon-data/sessions")], Some("9-9"));
        let list: serde_json::Value =
            serde_json::from_slice(&route("/api/sessions", &recording).body).unwrap();
        assert_eq!(list[0]["live"], true);
        let data: serde_json::Value =
            serde_json::from_slice(&route("/api/sessions/9-9", &recording).body).unwrap();
        assert_eq!(data["live"], true);
        assert!(!data_live(&dirs));
    }

    fn data_live(s: &Served) -> bool {
        let body = route("/api/sessions/9-9", s).body;
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["live"] == true
    }
}

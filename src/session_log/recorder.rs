//! Records MCP tool calls to a session folder as they happen.
//!
//! The folder is opened lazily: the project is only known once a call carries
//! a `path` argument (or the server's working directory is a Flutter project).
//! Calls made before that are buffered and written when the folder opens.

use super::{
    project_root_for, SessionEvent, SessionMeta, EVENTS_FILE, IMAGES_DIR, MAX_RESULT_BYTES,
    META_FILE, SESSIONS_DIR,
};
use base64::Engine;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const IMAGES_KEY: &str = crate::mcp::runtime_tools::MCP_IMAGES_KEY;
/// Result field naming a file a tool wrote (e.g. `screenshot` with `out`).
const OUTPUT_PATH_KEY: &str = "output_path";
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Calls kept in memory while the project is unknown; older ones are dropped.
const MAX_PENDING: usize = 200;
/// Argument names that carry a project or file path.
const PATH_KEYS: [&str; 2] = ["path", "file_path"];

struct Pending {
    event: SessionEvent,
    images: Vec<Vec<u8>>,
}

struct State {
    enabled: bool,
    id: String,
    started_unix_ms: u128,
    client: Option<Value>,
    dir: Option<PathBuf>,
    project: String,
    server_url: Option<String>,
    app_theme: Option<super::app_theme::AppTheme>,
    pending: Vec<Pending>,
    seq: u32,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        let started = unix_ms(SystemTime::now());
        Mutex::new(State {
            enabled: enabled_from_env(),
            id: format!("{}-{}", started / 1000, std::process::id()),
            started_unix_ms: started,
            client: None,
            dir: None,
            project: String::new(),
            server_url: None,
            app_theme: None,
            pending: Vec::new(),
            seq: 0,
        })
    })
}

pub(super) fn enabled_from_env() -> bool {
    !matches!(
        std::env::var("FALCON_SESSION_LOG").ok().as_deref(),
        Some("0" | "false" | "off" | "no")
    )
}

pub(super) fn unix_ms(t: SystemTime) -> u128 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// Remember the MCP client's `clientInfo` from `initialize`.
pub fn set_client(info: Option<&Value>) {
    if let Ok(mut s) = state().lock() {
        s.client = info.cloned();
    }
}

/// Record one tool call. Never fails the call: problems are logged.
pub fn record(
    tool: &str,
    args: &Value,
    outcome: &Result<Value, String>,
    started: SystemTime,
    duration: Duration,
) {
    let Ok(mut s) = state().lock() else { return };
    if !s.enabled {
        return;
    }
    s.seq += 1;
    let (event, images) = build_event(s.seq, tool, args, outcome, started, duration);
    s.pending.push(Pending { event, images });
    if s.pending.len() > MAX_PENDING {
        s.pending.remove(0);
    }
    if s.dir.is_none() {
        if let Some((parent, project)) = sessions_parent(args) {
            s.dir = Some(parent.join(&s.id));
            s.project = project.display().to_string();
            s.app_theme = super::app_theme::detect(&project);
            s.server_url = start_server(&parent, &s.id);
        }
    }
    if let Some(dir) = s.dir.clone() {
        if let Err(e) = flush(&mut s, &dir) {
            log::warn!("session log: could not write {}: {e}", dir.display());
            s.enabled = false;
        }
    }
}

/// The folder this process is recording into, once the project is known.
pub fn current_dir() -> Option<PathBuf> {
    state().lock().ok().and_then(|s| s.dir.clone())
}

/// Mark the session as ended (called when the server shuts down).
pub fn finish() {
    let Ok(s) = state().lock() else { return };
    if let Some(dir) = s.dir.as_ref() {
        let mut meta = meta_for(&s);
        meta.ended_unix_ms = Some(unix_ms(SystemTime::now()));
        let _ = write_meta(dir, &meta);
    }
}

/// Where sessions go and which project they belong to.
fn sessions_parent(args: &Value) -> Option<(PathBuf, PathBuf)> {
    let from_args = PATH_KEYS
        .iter()
        .filter_map(|k| args.get(*k).and_then(Value::as_str))
        .find_map(|p| project_root_for(Path::new(p)));
    let from_cwd = || {
        std::env::current_dir()
            .ok()
            .filter(|d| d.join("pubspec.yaml").is_file())
    };
    let custom = std::env::var("FALCON_SESSION_DIR").ok().map(PathBuf::from);
    match (custom, from_args.or_else(from_cwd)) {
        (Some(dir), project) => Some((dir.clone(), project.unwrap_or(dir))),
        (None, Some(project)) => Some((project.join(SESSIONS_DIR), project)),
        (None, None) => None,
    }
}

/// Start the live session server for the DevTools extension, unless turned off.
fn start_server(sessions_dir: &Path, id: &str) -> Option<String> {
    if matches!(
        std::env::var("FALCON_SESSION_SERVER").ok().as_deref(),
        Some("0" | "false" | "off" | "no")
    ) {
        return None;
    }
    match super::server::spawn(vec![sessions_dir.to_path_buf()], Some(id.to_string())) {
        Ok(url) => {
            log::info!("Falcon session view: {url}/sessions/{id}/");
            Some(url)
        }
        Err(e) => {
            log::warn!("session server not started: {e}");
            None
        }
    }
}

fn build_event(
    seq: u32,
    tool: &str,
    args: &Value,
    outcome: &Result<Value, String>,
    started: SystemTime,
    duration: Duration,
) -> (SessionEvent, Vec<Vec<u8>>) {
    let (ok, mut result) = match outcome {
        Ok(v) => (true, v.clone()),
        Err(e) => (false, Value::String(e.clone())),
    };
    let mut images = take_images(&mut result);
    if images.is_empty() {
        // `screenshot` with `include_image: false` writes the PNG to disk
        // only: record that file so the session still shows the screenshot.
        images.extend(png_on_disk(&result));
    }
    let (args, withheld) = super::redact::redact_args(tool, args);
    let result = super::redact::scrub_value(result, &withheld);
    let (result, result_truncated) = cap_result(result);
    let event = SessionEvent {
        seq,
        tool: tool.to_string(),
        args,
        ok,
        started_unix_ms: unix_ms(started),
        duration_ms: duration.as_millis(),
        result,
        result_truncated,
        images: Vec::new(),
    };
    (event, images)
}

fn take_images(result: &mut Value) -> Vec<Vec<u8>> {
    let Some(list) = result.as_object_mut().and_then(|o| o.remove(IMAGES_KEY)) else {
        return Vec::new();
    };
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|img| img.get("data").and_then(Value::as_str))
        .filter_map(|b64| base64::engine::general_purpose::STANDARD.decode(b64).ok())
        .collect()
}

/// The PNG a tool reports as its `output_path`, if it is a readable PNG of a
/// sane size.
fn png_on_disk(result: &Value) -> Option<Vec<u8>> {
    read_png(Path::new(result.get(OUTPUT_PATH_KEY)?.as_str()?))
}

/// A file's bytes, when it is a readable PNG of a sane size.
pub(super) fn read_png(path: &Path) -> Option<Vec<u8>> {
    const MAX_PNG_BYTES: u64 = 20 * 1024 * 1024;
    if std::fs::metadata(path).ok()?.len() > MAX_PNG_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    bytes.starts_with(PNG_MAGIC).then_some(bytes)
}

fn cap_result(result: Value) -> (Value, bool) {
    let text = serde_json::to_string(&result).unwrap_or_default();
    if text.len() <= MAX_RESULT_BYTES {
        return (result, false);
    }
    let mut cut = MAX_RESULT_BYTES;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    (Value::String(text[..cut].to_string()), true)
}

fn meta_for(s: &State) -> SessionMeta {
    SessionMeta {
        schema_version: 1,
        id: s.id.clone(),
        started_unix_ms: s.started_unix_ms,
        ended_unix_ms: None,
        falcon_version: env!("CARGO_PKG_VERSION").to_string(),
        client: s.client.clone(),
        project: s.project.clone(),
        server_url: s.server_url.clone(),
        app_theme: s.app_theme.clone(),
        theme_checked: true,
    }
}

fn write_meta(dir: &Path, meta: &SessionMeta) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(meta).unwrap_or_default();
    std::fs::write(dir.join(META_FILE), json)
}

fn flush(s: &mut State, dir: &Path) -> std::io::Result<()> {
    if !dir.join(META_FILE).is_file() {
        // <project>/.falcon-data/sessions/<id>: give the data folder its
        // README and .gitignore the first time anything is written.
        if dir.parent().is_some_and(|p| p.ends_with(SESSIONS_DIR)) {
            if let Some(project) = dir.ancestors().nth(3) {
                let _ = crate::project_data::ensure(project, "sessions");
            }
        }
        std::fs::create_dir_all(dir.join(IMAGES_DIR))?;
        ignore_in_git(dir)?;
        write_meta(dir, &meta_for(s))?;
    }
    let mut events = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(EVENTS_FILE))?;
    for Pending { mut event, images } in s.pending.drain(..) {
        for (i, bytes) in images.iter().enumerate() {
            let rel = format!("{IMAGES_DIR}/{:04}-{i}.png", event.seq);
            std::fs::write(dir.join(&rel), bytes)?;
            event.images.push(rel);
        }
        let line = serde_json::to_string(&event).unwrap_or_default();
        writeln!(events, "{line}")?;
    }
    Ok(())
}

/// Recordings hold screenshots, logs and paths: keep them out of commits
/// (an agent's `git add -A` would otherwise pick them up).
pub(super) fn ignore_in_git(session_dir: &Path) -> std::io::Result<()> {
    let Some(sessions) = session_dir.parent() else {
        return Ok(());
    };
    let ignore = sessions.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(
            ignore,
            "# Falcon session recordings (falcon-mcp, falcon CLI)\n*\n",
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn images_are_split_out_of_the_result() {
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG");
        let outcome = Ok(
            json!({"method": "inspector", IMAGES_KEY: [{"data": png, "mimeType": "image/png"}]}),
        );
        let (event, images) = build_event(
            3,
            "screenshot",
            &json!({}),
            &outcome,
            SystemTime::now(),
            Duration::from_millis(5),
        );
        assert_eq!(images, vec![b"\x89PNG".to_vec()]);
        assert!(event.result.get(IMAGES_KEY).is_none());
        assert_eq!(event.result["method"], "inspector");
        assert_eq!(event.duration_ms, 5);
    }

    #[test]
    fn screenshot_written_to_disk_is_recorded() {
        let tmp = tempfile::tempdir().unwrap();
        let shot = tmp.path().join("shot.png");
        let png = [PNG_MAGIC, b"rest"].concat();
        std::fs::write(&shot, &png).unwrap();
        let not_png = tmp.path().join("notes.txt");
        std::fs::write(&not_png, "hello").unwrap();

        let run = |path: &Path| {
            build_event(
                2,
                "screenshot",
                &json!({"include_image": false}),
                &Ok(json!({"method": "inspector", OUTPUT_PATH_KEY: path})),
                SystemTime::now(),
                Duration::ZERO,
            )
            .1
        };
        assert_eq!(run(&shot), vec![png]);
        assert!(run(&not_png).is_empty());
        assert!(run(&tmp.path().join("missing.png")).is_empty());
    }

    #[test]
    fn errors_and_huge_results_are_stored_as_text() {
        let (event, _) = build_event(
            1,
            "lint_diff",
            &json!({}),
            &Err("git diff failed".into()),
            SystemTime::now(),
            Duration::ZERO,
        );
        assert!(!event.ok);
        assert_eq!(event.result, json!("git diff failed"));

        let big = json!({"lines": "x".repeat(MAX_RESULT_BYTES + 10)});
        let (capped, truncated) = cap_result(big);
        assert!(truncated);
        assert!(capped.as_str().unwrap().len() <= MAX_RESULT_BYTES);
    }

    #[test]
    fn flush_writes_meta_events_and_images() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".falcon-data/sessions/1-1");
        let (event, _) = build_event(
            1,
            "screenshot",
            &json!({}),
            &Ok(json!({})),
            SystemTime::now(),
            Duration::ZERO,
        );
        let mut s = State {
            enabled: true,
            id: "1-1".into(),
            started_unix_ms: 1,
            client: Some(json!({"name": "test"})),
            dir: None,
            project: tmp.path().display().to_string(),
            server_url: None,
            app_theme: None,
            pending: vec![Pending {
                event,
                images: vec![b"png".to_vec()],
            }],
            seq: 1,
        };
        flush(&mut s, &dir).unwrap();
        let session = super::super::Session::load(&dir).unwrap();
        assert_eq!(session.meta.project, tmp.path().display().to_string());
        assert_eq!(session.events.len(), 1);
        assert_eq!(session.events[0].images, vec!["images/0001-0.png"]);
        assert!(dir.join("images/0001-0.png").is_file());
        let ignore = std::fs::read_to_string(dir.parent().unwrap().join(".gitignore")).unwrap();
        assert!(ignore.lines().any(|l| l == "*"));
    }

    #[test]
    fn project_is_found_from_file_path_too() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("pubspec.yaml"), "name: x\n").unwrap();
        std::fs::create_dir_all(tmp.path().join("lib")).unwrap();
        let file = tmp.path().join("lib/main.dart");
        std::fs::write(&file, "").unwrap();
        let (_, project) = sessions_parent(&json!({"file_path": file})).unwrap();
        assert_eq!(
            project,
            crate::session_log::without_verbatim_prefix(tmp.path().canonicalize().unwrap())
        );
    }
}

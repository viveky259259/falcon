//! Session log: a record of every step an agent took through Falcon — MCP
//! tool calls and `falcon` CLI commands — with arguments, timing, results and
//! screenshots, so a run can be reviewed afterwards.
//!
//! Sessions live under `<project>/.falcon-data/sessions/<id>/`:
//!
//! - `session.json` — [`SessionMeta`]: when it started, which client, Falcon version.
//! - `events.jsonl` — one [`SessionEvent`] per tool call or CLI command, in order.
//! - `images/` — PNGs returned or written (screenshot, journey), named by call number.
//!
//! `falcon-mcp` writes one folder per server process. The `falcon` CLI
//! (see [`cli`]) records each command as one event, grouping consecutive runs
//! for a project into one `falcon-cli` session (`FALCON_SESSION_ID`, or the
//! newest such session idle for under 30 minutes).
//!
//! `falcon session report` renders a folder as a self-contained HTML page
//! (see [`report`]).
//!
//! Secrets are kept out of the recording (see [`redact`]): text typed into
//! password-like fields, secret-looking keys and `--dart-define` values, and
//! token-like strings are replaced before an event is written.
//!
//! Set `FALCON_SESSION_LOG=0` to turn recording off, or `FALCON_SESSION_DIR`
//! to choose the folder sessions are written under. While recording,
//! falcon-mcp runs a read-only server on 127.0.0.1 (see [`server`]) that
//! serves the session to the Falcon DevTools extension;
//! `FALCON_SESSION_SERVER=0` turns it off. CLI processes are short-lived and
//! start no server: `falcon x session serve` shows their sessions.

pub mod app_theme;
pub mod cli;
mod cli_store;
mod recorder;
pub mod redact;
pub mod report;
pub mod server;
pub mod trusted_hosts;

pub use recorder::{current_dir, finish, record, set_client};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const SESSIONS_DIR: &str = ".falcon-data/sessions";
pub const META_FILE: &str = "session.json";
pub const EVENTS_FILE: &str = "events.jsonl";
pub const IMAGES_DIR: &str = "images";

/// Results larger than this (serialized) are stored as truncated text.
pub const MAX_RESULT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionMeta {
    pub schema_version: u32,
    pub id: String,
    pub started_unix_ms: u128,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_unix_ms: Option<u128>,
    pub falcon_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<Value>,
    pub project: String,
    /// Where the live session server is serving this session, if it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_url: Option<String>,
    /// The app's theme colour, read from its source when the session started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_theme: Option<app_theme::AppTheme>,
    /// The recorder looked for a theme (so `None` means the app has none).
    #[serde(default)]
    pub theme_checked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionEvent {
    pub seq: u32,
    pub tool: String,
    pub args: Value,
    pub ok: bool,
    pub started_unix_ms: u128,
    pub duration_ms: u128,
    /// The tool's result (or error text when `ok` is false).
    pub result: Value,
    #[serde(default)]
    pub result_truncated: bool,
    /// Image paths relative to the session folder.
    #[serde(default)]
    pub images: Vec<String>,
}

/// A loaded session folder.
#[derive(Debug, Clone)]
pub struct Session {
    pub dir: PathBuf,
    pub meta: SessionMeta,
    pub events: Vec<SessionEvent>,
}

impl Session {
    pub fn load(dir: &Path) -> Result<Self> {
        let meta_path = dir.join(META_FILE);
        let meta: SessionMeta = serde_json::from_str(
            &std::fs::read_to_string(&meta_path)
                .with_context(|| format!("no session at {}", meta_path.display()))?,
        )
        .with_context(|| format!("invalid {}", meta_path.display()))?;
        let events_text = std::fs::read_to_string(dir.join(EVENTS_FILE)).unwrap_or_default();
        let events = events_text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .enumerate()
            .map(|(i, line)| {
                serde_json::from_str(line)
                    .with_context(|| format!("invalid event on line {} of {}", i + 1, EVENTS_FILE))
            })
            .collect::<Result<Vec<SessionEvent>>>()?;
        Ok(Self {
            dir: dir.to_path_buf(),
            meta,
            events,
        })
    }
}

/// A session folder's `session.json`, without its events.
pub fn read_meta(dir: &Path) -> Option<SessionMeta> {
    serde_json::from_str(&std::fs::read_to_string(dir.join(META_FILE)).ok()?).ok()
}

/// Session folders under `project`, newest first.
pub fn list_sessions(project: &Path) -> Vec<PathBuf> {
    list_session_dirs(&project.join(SESSIONS_DIR))
}

/// Session folders inside a sessions folder, newest first.
pub fn list_session_dirs(sessions_dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<(u128, PathBuf)> = std::fs::read_dir(sessions_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(META_FILE).is_file())
        .map(|p| (read_meta(&p).map_or(0, |m| m.started_unix_ms), p))
        .collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.0));
    dirs.into_iter().map(|(_, p)| p).collect()
}

/// Resolve a CLI target: a session folder itself, or a project whose newest
/// session is used.
pub fn resolve_session_dir(target: &Path) -> Result<PathBuf> {
    if target.join(META_FILE).is_file() {
        return Ok(target.to_path_buf());
    }
    list_sessions(target).into_iter().next().with_context(|| {
        format!(
            "no Falcon sessions in {} (falcon-mcp and the falcon CLI record them under {})",
            target.display(),
            SESSIONS_DIR
        )
    })
}

/// The Flutter project a path belongs to: the nearest ancestor with a
/// `pubspec.yaml`, else the path's own directory when it exists.
pub fn project_root_for(path: &Path) -> Option<PathBuf> {
    let start = if path.is_file() {
        path.parent()?.to_path_buf()
    } else {
        path.to_path_buf()
    };
    let found = start
        .ancestors()
        .find(|dir| dir.join("pubspec.yaml").is_file())
        .map(Path::to_path_buf);
    // Absolute, so sessions match the app's project however the path was given.
    found
        .or_else(|| start.is_dir().then_some(start))
        .map(|p| without_verbatim_prefix(p.canonicalize().unwrap_or(p)))
}

/// Windows `canonicalize` returns `\\?\C:\...`; keep the ordinary `C:\...` form
/// so the project matches paths the app and DevTools report.
pub(crate) fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_root_walks_up_to_pubspec() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("pubspec.yaml"), "name: x\n").unwrap();
        let lib = tmp.path().join("lib");
        std::fs::create_dir_all(&lib).unwrap();
        let file = lib.join("main.dart");
        std::fs::write(&file, "void main() {}\n").unwrap();
        let root = without_verbatim_prefix(tmp.path().canonicalize().unwrap());
        assert_eq!(project_root_for(&file).unwrap(), root);
        assert_eq!(project_root_for(&lib).unwrap(), root);
    }

    #[test]
    fn verbatim_windows_prefix_is_dropped() {
        assert_eq!(
            without_verbatim_prefix(PathBuf::from(r"\\?\C:\work\app")),
            PathBuf::from(r"C:\work\app")
        );
        let unc = PathBuf::from(r"\\?\UNC\server\share");
        assert_eq!(without_verbatim_prefix(unc.clone()), unc);
        assert_eq!(
            without_verbatim_prefix(PathBuf::from("/work/app")),
            PathBuf::from("/work/app")
        );
    }

    #[test]
    fn missing_session_has_a_clear_error() {
        let tmp = tempfile::tempdir().unwrap();
        let err = resolve_session_dir(tmp.path()).unwrap_err().to_string();
        assert!(err.contains("no Falcon sessions"), "{err}");
    }
}

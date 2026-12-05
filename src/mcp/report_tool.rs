//! The `generate_report` MCP tool: render the session `falcon-mcp` is
//! recording (see [`crate::session_log`]) as the same self-contained page
//! `falcon x session report` writes, so an agent can hand a human reviewer
//! one file to attach to a pull request.

use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::runtime_tools::refuse_remote;
use super::schema::JSON_SCHEMA_DRAFT_07;
use super::tools::ToolDefinition;
use crate::doctor::Trust;
use crate::session_log::{self, report, Session};

pub const NAME: &str = "generate_report";
/// Failed calls listed in the summary.
const MAX_FAILED_LISTED: usize = 10;
/// Longest error text kept per failed call in the summary.
const MAX_ERROR_CHARS: usize = 200;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    out: Option<String>,
}

pub fn definition() -> ToolDefinition {
    ToolDefinition {
        name: NAME.to_string(),
        description: "Write the session recording as one self-contained HTML page for a human reviewer: every tool call in order with its arguments, result, timing and screenshots, tools used, failures, and numbers pulled from the results (score, lint counts, metrics). Text typed into password-like fields and other secrets are never recorded. Call it when the change is done and attach the file to the pull request. Returns a short JSON summary and the report path; the same session is also live in the Falcon tab of Flutter DevTools.".to_string(),
        input_schema: json!({
            "$schema": JSON_SCHEMA_DRAFT_07,
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "path": { "type": "string", "description": "Flutter project directory. Defaults to the session being recorded; with a path and no recording yet, that project's newest session." },
                "out": { "type": "string", "description": "Where to write the page (must end in .html); screenshots are embedded. Defaults to report.html inside the session folder." }
            }
        }),
    }
}

/// The `generate_report` MCP tool.
pub fn execute(args: &Value, trust: Trust) -> Result<Value, String> {
    refuse_remote(trust, NAME)?;
    let a: Args = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid {NAME} arguments: {e}"))?;
    let out = a.out.map(PathBuf::from);
    if let Some(p) = &out {
        if p.extension().and_then(|e| e.to_str()) != Some("html") {
            return Err(format!("`out` must be an .html file: {}", p.display()));
        }
    }
    let dir = session_dir(a.path.as_deref().map(Path::new))?;
    let session = Session::load(&dir).map_err(|e| format!("{NAME} failed: {e:#}"))?;
    let report_path = report::write_report(&session, out.as_deref(), out.is_some())
        .map_err(|e| format!("{NAME} failed: {e:#}"))?;
    let mut summary = summarize(&session);
    summary["report_path"] = json!(report_path);
    summary["session_dir"] = json!(session.dir);
    if let Some(url) = &session.meta.server_url {
        summary["live_url"] = json!(format!("{url}/sessions/{}/", session.meta.id));
    }
    summary["note"] = json!(
        "Open report_path in a browser or attach it to the pull request. Calls made after this one are recorded too; call generate_report again for a fresh page."
    );
    Ok(summary)
}

/// The session being recorded, else the newest one under `path`'s project.
fn session_dir(path: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(dir) = session_log::current_dir().filter(|d| d.is_dir()) {
        return Ok(dir);
    }
    let project = path
        .and_then(session_log::project_root_for)
        .or_else(super::app_session::current_project)
        .ok_or_else(|| {
            "No session is being recorded yet (it starts with the first call that names a project) and no `path` was given.".to_string()
        })?;
    session_log::resolve_session_dir(&project).map_err(|e| format!("{e:#}"))
}

/// Counts and failures for the tool result.
fn summarize(session: &Session) -> Value {
    let events = &session.events;
    let failed: Vec<Value> = events
        .iter()
        .filter(|e| !e.ok)
        .take(MAX_FAILED_LISTED)
        .map(|e| {
            let error = e.result.as_str().map_or_else(
                || e.result.to_string(),
                |s| s.chars().take(MAX_ERROR_CHARS).collect(),
            );
            json!({ "seq": e.seq, "tool": e.tool, "error": error })
        })
        .collect();
    let tools: BTreeSet<&str> = events.iter().map(|e| e.tool.as_str()).collect();
    let duration_ms = match (events.first(), events.last()) {
        (Some(first), Some(last)) => {
            (last.started_unix_ms + last.duration_ms).saturating_sub(first.started_unix_ms)
        }
        _ => 0,
    };
    json!({
        "calls": events.len(),
        "failed": events.iter().filter(|e| !e.ok).count(),
        "tools_used": tools,
        "screenshots": events.iter().map(|e| e.images.len()).sum::<usize>(),
        "duration_ms": duration_ms,
        "failed_calls": failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::{SessionEvent, SessionMeta};

    fn event(seq: u32, tool: &str, ok: bool, result: Value) -> SessionEvent {
        SessionEvent {
            seq,
            tool: tool.into(),
            args: json!({}),
            ok,
            started_unix_ms: 1_000 + u128::from(seq) * 100,
            duration_ms: 50,
            result,
            result_truncated: false,
            images: if tool == "screenshot" {
                vec![format!("images/{seq:04}-0.png")]
            } else {
                Vec::new()
            },
        }
    }

    fn session(dir: &Path) -> Session {
        Session {
            dir: dir.to_path_buf(),
            meta: SessionMeta {
                schema_version: 1,
                id: "1-1".into(),
                started_unix_ms: 1_000,
                ended_unix_ms: None,
                falcon_version: "0.0.0".into(),
                client: None,
                project: dir.display().to_string(),
                server_url: None,
                app_theme: None,
                theme_checked: true,
            },
            events: vec![
                event(1, "run_app", true, json!({"device": "macos"})),
                event(2, "screenshot", true, json!({"method": "inspector"})),
                event(3, "interact", false, json!("2 widgets match")),
            ],
        }
    }

    #[test]
    fn refused_remotely_before_anything_is_written() {
        let err = execute(&json!({"out": "/tmp/never.html"}), Trust::Remote).unwrap_err();
        assert!(err.contains("not permitted"), "{err}");
    }

    #[test]
    fn rejects_unknown_args_and_non_html_out() {
        let err = execute(&json!({"bogus": 1}), Trust::Local).unwrap_err();
        assert!(err.contains("unknown field"), "{err}");
        let err = execute(&json!({"out": "lib/main.dart"}), Trust::Local).unwrap_err();
        assert!(err.contains(".html"), "{err}");
    }

    #[test]
    fn summary_counts_calls_failures_tools_and_screenshots() {
        let tmp = tempfile::tempdir().unwrap();
        let s = summarize(&session(tmp.path()));
        assert_eq!(s["calls"], 3);
        assert_eq!(s["failed"], 1);
        assert_eq!(s["screenshots"], 1);
        assert_eq!(s["duration_ms"], 250);
        assert_eq!(s["failed_calls"][0]["tool"], "interact");
        assert_eq!(s["failed_calls"][0]["error"], "2 widgets match");
        assert_eq!(
            s["tools_used"],
            json!(["interact", "run_app", "screenshot"])
        );
    }

    #[test]
    fn a_project_without_sessions_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("pubspec.yaml"), "name: app\n").unwrap();
        if session_log::current_dir().is_none() {
            let err = session_dir(Some(tmp.path())).unwrap_err();
            assert!(err.contains("no Falcon sessions"), "{err}");
        }
    }
}

//! The `generate_report` MCP tool and the `falcon report session` command:
//! turn the session log into one HTML evidence report a human can attach to
//! a pull request.

use anyhow::Context;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use super::runtime_tools::refuse_remote;
use super::schema::JSON_SCHEMA_DRAFT_07;
use super::session_log::{self, SessionSnapshot};
use super::session_report::{self, ReportInput, ScoreSummary};
use super::tools::ToolDefinition;
use crate::doctor::Trust;

pub const NAME: &str = "generate_report";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    out: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default = "yes")]
    include_score: bool,
}

fn yes() -> bool {
    true
}

pub fn definition() -> ToolDefinition {
    ToolDefinition {
        name: NAME.to_string(),
        description: "Write one self-contained HTML report of this session for a human reviewer: every tool call in order with pass/fail and timings, the screenshots taken (embedded), reloads and whether they compiled, verify results, app metrics and error lines from the logs, with the project's AI Code Quality Score at the top. Typed text in password-like fields is never recorded. Call it when the change is done and attach the file to the pull request. Returns a short JSON summary and the report path.".to_string(),
        input_schema: json!({
            "$schema": JSON_SCHEMA_DRAFT_07,
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "path": { "type": "string", "description": "Flutter project directory. Defaults to the run_app project. The report goes to <path>/.falcon-data/reports/ unless `out` is given." },
                "out": { "type": "string", "description": "Where to write the report (must end in .html)." },
                "title": { "type": "string", "description": "Heading for the report, e.g. what the change was meant to do." },
                "include_score": { "type": "boolean", "default": true, "description": "Compute the AI Code Quality Score of the project for the top of the report (default true)." }
            }
        }),
    }
}

/// The `generate_report` MCP tool.
pub fn execute(args: &Value, trust: Trust) -> Result<Value, String> {
    refuse_remote(trust, NAME)?;
    let a: Args = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid {NAME} arguments: {e}"))?;
    let project = a
        .path
        .map(PathBuf::from)
        .or_else(super::app_session::current_project);
    let session = session_log::snapshot();
    let app_errors = super::app_session::session_logs(0, true, 200)
        .and_then(|v| {
            v["lines"].as_array().map(|lines| {
                lines
                    .iter()
                    .filter_map(|l| l["text"].as_str().map(str::to_string))
                    .collect()
            })
        })
        .unwrap_or_default();
    let out = a.out.map(PathBuf::from);
    let mut summary = build(
        session,
        project.as_deref(),
        out,
        a.include_score,
        a.title,
        app_errors,
    )
    .map_err(|e| format!("{NAME} failed: {e:#}"))?;
    summary["note"] = json!("Open report_path in a browser, or attach it to the pull request.");
    Ok(summary)
}

/// Render a report from a persisted session log (`falcon report session`).
/// `log` defaults to the newest log under `<project>/.falcon-data/sessions/`.
pub fn generate_from_log(
    project: &Path,
    log: Option<&Path>,
    out: Option<PathBuf>,
    include_score: bool,
    title: Option<String>,
) -> anyhow::Result<Value> {
    let log_path = match log {
        Some(p) => p.to_path_buf(),
        None => session_log::latest_log(project)?,
    };
    let session = session_log::load(&log_path)?;
    build(
        session,
        Some(project),
        out,
        include_score,
        title,
        Vec::new(),
    )
}

fn build(
    session: SessionSnapshot,
    project: Option<&Path>,
    out: Option<PathBuf>,
    include_score: bool,
    title: Option<String>,
    app_errors: Vec<String>,
) -> anyhow::Result<Value> {
    let out = match out {
        Some(p) => {
            if p.extension().and_then(|e| e.to_str()) != Some("html") {
                anyhow::bail!("`out` must be an .html file: {}", p.display());
            }
            p
        }
        None => default_out(project, &session.id),
    };
    let score = project
        .filter(|p| include_score && p.join("pubspec.yaml").is_file())
        .and_then(|p| match crate::ai_score::score::calculate_ai_score(p) {
            Ok(s) => Some(ScoreSummary::from_score(&s)),
            Err(e) => {
                log::warn!("AI Code Score left out of the report: {e:#}");
                None
            }
        });
    let log_path = session.log_path.clone();
    let mut session = session;
    if session.project.is_none() {
        session.project = project.map(|p| p.display().to_string());
    }
    let input = ReportInput {
        session,
        score,
        app_errors,
        title,
    };
    let mut summary = session_report::write(&input, &out)
        .with_context(|| format!("writing the report to {}", out.display()))?;
    summary["session_log"] = json!(log_path);
    Ok(summary)
}

/// `<project>/.falcon-data/reports/session-<id>.html`, or the temp directory
/// when no project is known.
fn default_out(project: Option<&Path>, id: &str) -> PathBuf {
    let name = format!("session-{id}.html");
    match project {
        Some(p) => p.join(".falcon-data").join("reports").join(name),
        None => std::env::temp_dir().join("falcon-mcp-reports").join(name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn default_output_stays_in_falcon_data() {
        let p = default_out(Some(Path::new("/app")), "1-2");
        assert_eq!(
            p,
            PathBuf::from("/app/.falcon-data/reports/session-1-2.html")
        );
        assert!(default_out(None, "1-2").starts_with(std::env::temp_dir()));
    }

    #[test]
    fn report_from_a_persisted_log() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path();
        std::fs::write(project.join("pubspec.yaml"), "name: app\n").unwrap();
        let mut log = session_log::SessionLog::new(10);
        log.persist_to(project);
        log.record(
            "reload",
            &json!({}),
            &Ok(json!({"mode": "reload", "via": "flutter run", "success": true})),
            1_000,
            std::time::Duration::from_millis(5),
        );
        let summary = generate_from_log(project, None, None, false, None).unwrap();
        assert_eq!(summary["steps"], 1);
        assert_eq!(summary["reloads"]["compiled"], 1);
        let path = PathBuf::from(summary["report_path"].as_str().unwrap());
        assert!(path.starts_with(project.join(".falcon-data/reports")));
        assert!(path.is_file());
    }
}

//! Render a session folder as a self-contained, DevTools-style HTML page:
//! summary, tool coverage, a timeline of every call, and per-call details
//! (arguments, result, screenshots).

use super::Session;
use anyhow::{Context, Result};
use base64::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const TEMPLATE: &str = include_str!("report.html");
const DATA_MARKER: &str = "__FALCON_SESSION_DATA__";
const LIVE_MARKER: &str = "__FALCON_LIVE__";
pub const REPORT_FILE: &str = "report.html";

#[derive(Default)]
pub struct ReportOptions {
    /// Inline images as data URIs so the page works on its own.
    pub embed_images: bool,
    /// The page is served by the session server and polls it for new calls.
    pub live: bool,
    /// This session is being recorded right now by the serving process.
    pub session_live: bool,
}

/// Every tool the MCP server offers, so the page can show which were never used.
fn known_tools() -> Vec<Value> {
    crate::mcp::tools::list_tools()
        .into_iter()
        .map(|t| json!({ "name": t.name, "description": t.description }))
        .collect()
}

/// The data the page renders, as JSON.
pub fn report_data(session: &Session, options: &ReportOptions) -> Result<Value> {
    let mut events = serde_json::to_value(&session.events)?;
    if options.embed_images {
        for event in events.as_array_mut().into_iter().flatten() {
            if let Some(images) = event.get_mut("images").and_then(Value::as_array_mut) {
                for image in images.iter_mut() {
                    if let Some(rel) = image.as_str() {
                        *image = Value::String(data_uri(&session.dir.join(rel))?);
                    }
                }
            }
        }
    }
    // Sessions recorded before themes were stored: read the project now.
    let app_theme = if session.meta.theme_checked {
        session.meta.app_theme.clone()
    } else {
        let project = Path::new(&session.meta.project);
        project
            .is_dir()
            .then(|| super::app_theme::detect(project))
            .flatten()
    };
    Ok(json!({
        "meta": session.meta,
        "events": events,
        "tools": known_tools(),
        "app_theme": app_theme,
        "live": options.session_live,
    }))
}

fn data_uri(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("missing {}", path.display()))?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Build the page's HTML.
pub fn render_html(session: &Session, options: &ReportOptions) -> Result<String> {
    let data = report_data(session, options)?;
    // Keep the JSON inert inside <script>: no "</script>" or "<!--" can form.
    let json = serde_json::to_string(&data)?
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    Ok(TEMPLATE
        .replace(LIVE_MARKER, if options.live { "true" } else { "false" })
        .replace(DATA_MARKER, &json))
}

/// Write the page; defaults to `report.html` inside the session folder, where
/// relative image paths resolve. Images are embedded when writing elsewhere.
pub fn write_report(session: &Session, out: Option<&Path>, embed: bool) -> Result<PathBuf> {
    let out = out.map_or_else(|| session.dir.join(REPORT_FILE), Path::to_path_buf);
    let outside = out
        .parent()
        .is_none_or(|p| p.canonicalize().ok() != session.dir.canonicalize().ok());
    let options = ReportOptions {
        embed_images: embed || outside,
        ..Default::default()
    };
    std::fs::write(&out, render_html(session, &options)?)
        .with_context(|| format!("could not write {}", out.display()))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::{SessionEvent, SessionMeta};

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
                project: "/p".into(),
                server_url: None,
                app_theme: None,
                theme_checked: false,
            },
            events: vec![SessionEvent {
                seq: 1,
                tool: "screenshot".into(),
                args: json!({"note": "</script><script>alert(1)</script>"}),
                ok: true,
                started_unix_ms: 1_100,
                duration_ms: 110,
                result: json!({"method": "inspector"}),
                result_truncated: false,
                images: vec!["images/0001-0.png".into()],
            }],
        }
    }

    #[test]
    fn page_embeds_data_without_breaking_out_of_the_script_tag() {
        let tmp = tempfile::tempdir().unwrap();
        let html = render_html(&session(tmp.path()), &ReportOptions::default()).unwrap();
        assert!(!html.contains(DATA_MARKER));
        assert!(!html.contains("</script><script>alert"));
        assert!(html.contains("\\u003c/script\\u003e"));
        assert!(html.contains("images/0001-0.png"));
    }

    #[test]
    fn data_lists_every_known_tool() {
        let tmp = tempfile::tempdir().unwrap();
        let data = report_data(&session(tmp.path()), &ReportOptions::default()).unwrap();
        let names: Vec<&str> = data["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        for tool in ["review", "run_app", "verify", "app_metrics"] {
            assert!(names.contains(&tool), "{tool} missing");
        }
    }

    #[test]
    fn writing_outside_the_session_folder_embeds_images() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("s");
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("images/0001-0.png"), b"png").unwrap();
        let out = tmp.path().join("elsewhere.html");
        write_report(&session(&dir), Some(&out), false).unwrap();
        let html = std::fs::read_to_string(out).unwrap();
        assert!(html.contains("data:image/png;base64,"));
    }
}

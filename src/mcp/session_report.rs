//! One self-contained HTML evidence report of an agent's app session, plus a
//! compact JSON summary.
//!
//! Screenshots are embedded as `data:` URIs (PNG only, capped per image and
//! in total) so the report is a single file that can be attached to a pull
//! request and still shows the screens after the temp files are gone. The
//! page loads nothing from the network, runs no script (a CSP forbids both)
//! and escapes every string that came from the app, its logs or the agent.

use anyhow::Context;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

use super::session_log::{SessionSnapshot, StepRecord};
use super::session_report_html as page;

/// Largest single screenshot embedded in the report.
pub const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024;
/// Most screenshot bytes embedded in one report; later images are listed by path.
pub const MAX_TOTAL_IMAGE_BYTES: u64 = 24 * 1024 * 1024;
/// Most error lines shown.
const MAX_ERRORS: usize = 200;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The AI Code Quality Score, as shown at the top of the report.
#[derive(Debug, Clone)]
pub struct ScoreSummary {
    pub overall: u32,
    pub grade: String,
    pub production_ready: bool,
    pub dimensions: Vec<(&'static str, u32)>,
}

impl ScoreSummary {
    pub fn from_score(s: &crate::ai_score::score::AiCodeScore) -> Self {
        use crate::ai_score::score::Readiness;
        Self {
            overall: s.overall,
            grade: s.grade.to_string(),
            production_ready: s.readiness() == Readiness::ProductionReady,
            dimensions: vec![
                ("Resource safety", s.resource_safety.score),
                ("Error handling", s.error_handling.score),
                ("Type safety", s.type_safety.score),
                ("Security", s.security.score),
                ("Convention match", s.convention_match.score),
                ("Complexity", s.complexity.score),
            ],
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "overall": self.overall,
            "grade": self.grade,
            "production_ready": self.production_ready,
            "dimensions": self.dimensions.iter().map(|(n, s)| json!({"name": n, "score": s})).collect::<Vec<_>>(),
        })
    }
}

/// Everything a report is built from.
#[derive(Debug, Clone, Default)]
pub struct ReportInput {
    pub session: SessionSnapshot,
    pub score: Option<ScoreSummary>,
    /// Error lines read from the running app when the report was made.
    pub app_errors: Vec<String>,
    pub title: Option<String>,
}

/// A screenshot as placed in the report.
#[derive(Debug, Clone)]
pub struct Shot {
    pub seq: u64,
    pub tool: String,
    pub started_unix_ms: u64,
    pub path: String,
    pub data_uri: Option<String>,
    pub note: Option<String>,
}

/// Facts derived from the steps, shared by the HTML and the JSON summary.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub passed: usize,
    pub failed: usize,
    pub duration_ms: u64,
    pub tools: BTreeMap<String, usize>,
    pub reloads: Vec<StepRecord>,
    pub verifies: Vec<StepRecord>,
    pub metrics: Vec<StepRecord>,
    pub errors: Vec<String>,
    pub shots: Vec<Shot>,
}

impl Facts {
    pub fn embedded(&self) -> usize {
        self.shots.iter().filter(|s| s.data_uri.is_some()).count()
    }

    pub fn reloads_compiled(&self) -> usize {
        self.reloads
            .iter()
            .filter(|r| r.details["compiled"].as_bool().unwrap_or(false))
            .count()
    }
}

pub fn collect(input: &ReportInput) -> Facts {
    let steps = &input.session.steps;
    let mut f = Facts {
        passed: steps.iter().filter(|s| s.ok).count(),
        failed: steps.iter().filter(|s| !s.ok).count(),
        duration_ms: match (steps.first(), steps.last()) {
            (Some(a), Some(b)) => {
                (b.started_unix_ms + b.duration_ms).saturating_sub(a.started_unix_ms)
            }
            _ => 0,
        },
        ..Facts::default()
    };
    for s in steps {
        *f.tools.entry(s.tool.clone()).or_default() += 1;
        match s.tool.as_str() {
            "reload" => f.reloads.push(s.clone()),
            "verify" => f.verifies.push(s.clone()),
            "app_metrics" if s.ok => f.metrics.push(s.clone()),
            _ => {}
        }
        for key in ["error_lines", "errors"] {
            for line in s.details[key].as_array().into_iter().flatten() {
                if let Some(t) = line.as_str() {
                    push_error(&mut f.errors, t);
                }
            }
        }
    }
    for line in &input.app_errors {
        push_error(&mut f.errors, line);
    }
    f.shots = embed_shots(steps);
    f
}

fn push_error(errors: &mut Vec<String>, line: &str) {
    if errors.len() < MAX_ERRORS && !errors.iter().any(|e| e == line) {
        errors.push(line.to_string());
    }
}

fn embed_shots(steps: &[StepRecord]) -> Vec<Shot> {
    let mut budget = MAX_TOTAL_IMAGE_BYTES;
    let mut shots = Vec::new();
    for s in steps {
        for path in &s.screenshots {
            let (data_uri, note) = match read_png(Path::new(path), budget) {
                Ok(bytes) => {
                    budget -= bytes.len() as u64;
                    (
                        Some(format!("data:image/png;base64,{}", STANDARD.encode(&bytes))),
                        None,
                    )
                }
                Err(why) => (None, Some(why)),
            };
            shots.push(Shot {
                seq: s.seq,
                tool: s.tool.clone(),
                started_unix_ms: s.started_unix_ms,
                path: path.clone(),
                data_uri,
                note,
            });
        }
    }
    shots
}

/// Read a PNG if it is one and fits the caps; otherwise say why not.
fn read_png(path: &Path, budget: u64) -> Result<Vec<u8>, String> {
    let len = std::fs::metadata(path)
        .map_err(|_| "file no longer exists".to_string())?
        .len();
    if len > MAX_IMAGE_BYTES {
        return Err(format!(
            "not embedded: {} KB is over the per-image cap",
            len / 1024
        ));
    }
    if len > budget {
        return Err("not embedded: the report's image budget is used up".to_string());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("could not read: {e}"))?;
    if !bytes.starts_with(PNG_MAGIC) {
        return Err("not embedded: not a PNG".to_string());
    }
    Ok(bytes)
}

/// The compact JSON summary returned to the agent and printed by the CLI.
pub fn summary_json(input: &ReportInput, f: &Facts) -> Value {
    let failed_steps: Vec<Value> = input
        .session
        .steps
        .iter()
        .filter(|s| !s.ok)
        .take(10)
        .map(|s| json!({"seq": s.seq, "tool": s.tool, "error": s.summary}))
        .collect();
    json!({
        "session_id": input.session.id,
        "steps": input.session.steps.len(),
        "passed": f.passed,
        "failed": f.failed,
        "dropped_steps": input.session.dropped,
        "duration_ms": f.duration_ms,
        "tools": f.tools,
        "reloads": {
            "total": f.reloads.len(),
            "compiled": f.reloads_compiled(),
            "failed": f.reloads.len() - f.reloads_compiled(),
        },
        "verify": f.verifies.iter().map(|v| json!({
            "status": v.details["status"],
            "exit_code": v.details["exit_code"],
        })).collect::<Vec<_>>(),
        "metrics_collected": f.metrics.len(),
        "screenshots": { "total": f.shots.len(), "embedded": f.embedded() },
        "error_lines": f.errors.len(),
        "failed_steps": failed_steps,
        "score": input.score.as_ref().map(ScoreSummary::to_json),
    })
}

/// Build the HTML and the summary.
pub fn render(input: &ReportInput) -> (String, Value) {
    let facts = collect(input);
    (page::html(input, &facts), summary_json(input, &facts))
}

/// Write the report to `out` (creating its directory) and return the
/// summary with `report_path` filled in.
pub fn write(input: &ReportInput, out: &Path) -> anyhow::Result<Value> {
    let (html, mut summary) = render(input);
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(out, html).with_context(|| format!("writing {}", out.display()))?;
    summary["report_path"] = json!(out.display().to_string());
    summary["report_bytes"] = json!(std::fs::metadata(out).map(|m| m.len()).unwrap_or(0));
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid 1x1 PNG.
    pub(crate) const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    fn step(seq: u64, tool: &str, ok: bool, summary: &str, details: Value) -> StepRecord {
        StepRecord {
            seq,
            tool: tool.into(),
            started_unix_ms: 1_764_900_000_000 + seq * 1_500,
            duration_ms: 300,
            ok,
            args: "{}".into(),
            summary: summary.into(),
            screenshots: vec![],
            details,
        }
    }

    /// A fabricated session: run, a failed and a good reload, a screenshot,
    /// a log with an injected `<script>`, metrics and a verify run.
    pub(crate) fn fixture(png: &Path) -> ReportInput {
        let mut shot = step(
            4,
            "screenshot",
            true,
            "PNG via rasterizer, 70 bytes",
            Value::Null,
        );
        shot.screenshots = vec![png.display().to_string()];
        let mut missing = step(5, "screenshot", true, "PNG", Value::Null);
        missing.screenshots = vec!["/nonexistent/falcon-shot.png".into()];
        let steps = vec![
            step(1, "run_app", true, "running=true, app_id=a1", Value::Null),
            step(
                2,
                "reload",
                false,
                "Hot reload failed: lib/main.dart:3: Expected ';'",
                json!({"mode": "reload", "compiled": false, "message": "Expected ';'"}),
            ),
            step(
                3,
                "reload",
                true,
                "reload via flutter run: compiled",
                json!({"mode": "reload", "via": "flutter run", "compiled": true, "elapsed_ms": 412, "errors": []}),
            ),
            shot,
            missing,
            step(
                6,
                "logs",
                true,
                "2 line(s), 1 error line(s)",
                json!({"error_lines": ["Bad state: <script>alert('x')</script> & more"]}),
            ),
            step(
                7,
                "app_metrics",
                true,
                "heap_mb=41.5",
                json!({"kind": "memory", "metrics": {"heap_mb": 41.5, "external_mb": 3.2}}),
            ),
            step(
                8,
                "verify",
                true,
                "status passed, exit code 0",
                json!({"status": "passed", "exit_code": 0, "tests": {"passed": 3, "failed": 0, "skipped": 0}}),
            ),
        ];
        ReportInput {
            session: SessionSnapshot {
                id: "1764900000000-42".into(),
                started_unix_ms: 1_764_900_000_000,
                project: Some("/work/<app>".into()),
                steps,
                ..SessionSnapshot::default()
            },
            score: Some(ScoreSummary {
                overall: 87,
                grade: "B+".into(),
                production_ready: true,
                dimensions: vec![("Security", 95), ("Complexity", 70)],
            }),
            app_errors: vec!["RenderFlex overflowed by 12 pixels".into()],
            title: Some("Add <b>logout</b> button".into()),
        }
    }

    #[test]
    fn report_from_a_fabricated_session() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("shot.png");
        std::fs::write(&png, TINY_PNG).unwrap();
        let out = dir.path().join("reports/session.html");
        let summary = write(&fixture(&png), &out).unwrap();
        assert_eq!(summary["steps"], 8);
        assert_eq!(summary["failed"], 1);
        assert_eq!(
            summary["reloads"],
            json!({"total": 2, "compiled": 1, "failed": 1})
        );
        assert_eq!(summary["screenshots"], json!({"total": 2, "embedded": 1}));
        assert_eq!(summary["verify"][0]["status"], "passed");
        assert_eq!(summary["error_lines"], 2);
        assert_eq!(summary["score"]["overall"], 87);
        let html = std::fs::read_to_string(&out).unwrap();
        assert!(html.contains("data:image/png;base64,iVBORw0KGgo"));
        assert!(html.contains("file no longer exists"));
        assert!(html.contains("heap_mb") && html.contains("41.5"));
        assert!(html.contains("Expected &#39;;&#39;"));
        if let Ok(keep) = std::env::var("FALCON_KEEP_REPORT") {
            std::fs::copy(&out, keep).unwrap();
        }
    }

    #[test]
    fn untrusted_text_is_escaped_and_nothing_is_fetched() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("shot.png");
        std::fs::write(&png, TINY_PNG).unwrap();
        let (html, _) = render(&fixture(&png));
        assert!(
            !html.contains("<script"),
            "a log line must not become a script"
        );
        assert!(html.contains("&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt; &amp; more"));
        assert!(html.contains("Add &lt;b&gt;logout&lt;/b&gt; button"));
        assert!(html.contains("/work/&lt;app&gt;"));
        assert!(!html.contains("http://") && !html.contains("https://"));
        assert!(html.contains("Content-Security-Policy"));
    }

    #[test]
    fn non_png_and_oversized_files_are_not_embedded() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("fake.png");
        std::fs::write(&fake, b"<svg onload=alert(1)>").unwrap();
        assert!(read_png(&fake, MAX_TOTAL_IMAGE_BYTES)
            .unwrap_err()
            .contains("not a PNG"));
        let png = dir.path().join("ok.png");
        std::fs::write(&png, TINY_PNG).unwrap();
        assert!(read_png(&png, 10).unwrap_err().contains("budget"));
        assert!(read_png(&png, MAX_TOTAL_IMAGE_BYTES).is_ok());
    }

    #[test]
    fn empty_session_renders() {
        let (html, summary) = render(&ReportInput::default());
        assert_eq!(summary["steps"], 0);
        assert!(html.contains("No tool calls were recorded"));
    }
}

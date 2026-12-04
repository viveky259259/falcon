//! The HTML page of the session report. Every string that reaches the page
//! goes through [`esc`]; the only unescaped values are numbers, fixed labels
//! and `data:image/png;base64,` URIs built from bytes checked to be a PNG.

use serde_json::Value;
use std::fmt::Write as _;

use super::session_report::{Facts, ReportInput, ScoreSummary};

/// Escape text for an HTML element body or a quoted attribute.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// `2026-12-05 14:03:07 UTC`
fn utc(ms: u64) -> String {
    let secs = ms / 1000;
    let (y, m, d) = crate::check_platform_deps::generated::days_to_ymd((secs / 86_400) as i64);
    let s = secs % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
        s / 3600,
        (s / 60) % 60,
        s % 60
    )
}

/// `+01:02.3` from the start of the session.
fn offset(ms: u64, start: u64) -> String {
    let d = ms.saturating_sub(start);
    format!("+{:02}:{:04.1}", d / 60_000, (d % 60_000) as f64 / 1000.0)
}

fn duration(ms: u64) -> String {
    if ms >= 60_000 {
        format!("{}m {:02}s", ms / 60_000, (ms % 60_000) / 1000)
    } else if ms >= 1000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else {
        format!("{ms}ms")
    }
}

fn val(v: &Value) -> String {
    match v {
        Value::Null => "—".to_string(),
        Value::String(s) => esc(s),
        other => esc(&other.to_string()),
    }
}

fn score_class(score: u32) -> &'static str {
    match score {
        90..=100 => "good",
        70..=89 => "warn",
        _ => "bad",
    }
}

pub fn html(input: &ReportInput, f: &Facts) -> String {
    let s = &input.session;
    let start = s
        .steps
        .first()
        .map_or(s.started_unix_ms, |x| x.started_unix_ms);
    let title = input.title.as_deref().unwrap_or("Falcon session report");
    let mut body = String::new();
    let _ = write!(
        body,
        "<header><h1>{}</h1><div class=\"sub\">Session {} &middot; started {} &middot; {}{}</div></header>",
        esc(title),
        esc(&s.id),
        esc(&utc(start)),
        esc(&duration(f.duration_ms)),
        s.project
            .as_deref()
            .map(|p| format!(" &middot; project <code>{}</code>", esc(p)))
            .unwrap_or_default(),
    );
    body.push_str(&verdict(input, f));
    if let Some(score) = &input.score {
        body.push_str(&score_section(score));
    }
    body.push_str(&timeline(input, start));
    body.push_str(&shots(f, start));
    body.push_str(&reloads(f, start));
    body.push_str(&verifies(f));
    body.push_str(&metrics(f));
    body.push_str(&errors(f));
    let _ = write!(
        body,
        "<footer>Generated {} by Falcon {} from {} recorded tool call(s){}. This page loads nothing from the network and runs no scripts.</footer>",
        esc(&utc(super::session_log::unix_ms())),
        env!("CARGO_PKG_VERSION"),
        s.steps.len(),
        if s.dropped > 0 {
            format!("; {} earlier call(s) fell out of the log", s.dropped)
        } else {
            String::new()
        }
    );
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{CSS}</style></head>\
<body>{body}</body></html>\n",
        esc(title)
    )
}

fn verdict(input: &ReportInput, f: &Facts) -> String {
    let (verify_class, verify_text) = match f.verifies.last() {
        None => ("muted", "not run".to_string()),
        Some(v) => {
            let status = v.details["status"].as_str().unwrap_or("error");
            (if status == "passed" { "good" } else { "bad" }, esc(status))
        }
    };
    let all_compiled = f.reloads_compiled() == f.reloads.len();
    let card = |class: &str, label: &str, value: String| {
        format!("<div class=\"card {class}\"><div class=\"label\">{label}</div><div class=\"val\">{value}</div></div>")
    };
    let steps = if input.session.steps.is_empty() {
        card("muted", "Steps", "No tool calls were recorded".into())
    } else {
        card(
            if f.failed == 0 { "good" } else { "bad" },
            "Steps",
            format!("{} passed / {} failed", f.passed, f.failed),
        )
    };
    [
        steps,
        card(
            if all_compiled { "good" } else { "warn" },
            "Reloads compiled",
            format!("{} of {}", f.reloads_compiled(), f.reloads.len()),
        ),
        card(verify_class, "Verify", verify_text),
        card(
            "muted",
            "Screenshots",
            format!("{} ({} embedded)", f.shots.len(), f.embedded()),
        ),
        card(
            if f.errors.is_empty() { "good" } else { "bad" },
            "Error lines",
            f.errors.len().to_string(),
        ),
    ]
    .iter()
    .fold(String::from("<section class=\"grid\">"), |acc, c| acc + c)
        + "</section>"
}

fn score_section(score: &ScoreSummary) -> String {
    let mut dims = String::new();
    for (name, value) in &score.dimensions {
        let _ = write!(
            dims,
            "<div class=\"dim\"><span>{}</span><div class=\"bar\"><div class=\"fill {}\" style=\"width:{}%\"></div></div><b>{}</b></div>",
            esc(name),
            score_class(*value),
            (*value).min(100),
            value
        );
    }
    format!(
        "<section><h2>AI Code Quality Score</h2><div class=\"score\"><div class=\"big {}\">{}</div><div>Grade {} &middot; {}</div></div>{dims}</section>",
        score_class(score.overall),
        score.overall,
        esc(&score.grade),
        if score.production_ready { "production ready" } else { "not production ready" }
    )
}

fn timeline(input: &ReportInput, start: u64) -> String {
    if input.session.steps.is_empty() {
        return String::new();
    }
    let mut rows = String::new();
    for s in &input.session.steps {
        let shots = if s.screenshots.is_empty() {
            String::new()
        } else {
            format!(" <a href=\"#shot-{}\">screenshot</a>", s.seq)
        };
        let _ = write!(
            rows,
            "<tr class=\"{}\"><td>{}</td><td title=\"{}\">{}</td><td><code>{}</code></td><td><span class=\"pill {}\">{}</span></td><td>{}</td><td class=\"args\"><code>{}</code></td><td>{}{shots}</td></tr>",
            if s.ok { "" } else { "failrow" },
            s.seq,
            esc(&utc(s.started_unix_ms)),
            offset(s.started_unix_ms, start),
            esc(&s.tool),
            if s.ok { "good" } else { "bad" },
            if s.ok { "ok" } else { "error" },
            duration(s.duration_ms),
            esc(&s.args),
            esc(&s.summary),
        );
    }
    format!(
        "<section><h2>Timeline</h2><table><thead><tr><th>#</th><th>Time</th><th>Tool</th><th>Result</th><th>Took</th><th>Arguments</th><th>Outcome</th></tr></thead><tbody>{rows}</tbody></table></section>"
    )
}

fn shots(f: &Facts, start: u64) -> String {
    if f.shots.is_empty() {
        return String::new();
    }
    let mut out = String::from("<section><h2>Screenshots</h2><div class=\"shots\">");
    for shot in &f.shots {
        let img = match &shot.data_uri {
            Some(uri) => format!(
                "<img src=\"{uri}\" alt=\"Screenshot from step {}\">",
                shot.seq
            ),
            None => format!(
                "<div class=\"noimg\">{}</div>",
                esc(shot.note.as_deref().unwrap_or("not embedded"))
            ),
        };
        let _ = write!(
            out,
            "<figure id=\"shot-{}\">{img}<figcaption>Step {} &middot; {} &middot; {}<br><code>{}</code></figcaption></figure>",
            shot.seq,
            shot.seq,
            esc(&shot.tool),
            offset(shot.started_unix_ms, start),
            esc(&shot.path)
        );
    }
    out.push_str("</div></section>");
    out
}

fn reloads(f: &Facts, start: u64) -> String {
    if f.reloads.is_empty() {
        return String::new();
    }
    let mut rows = String::new();
    for r in &f.reloads {
        let d = &r.details;
        let compiled = d["compiled"].as_bool().unwrap_or(false);
        let errs = d["errors"].as_array().map_or(0, Vec::len);
        let _ = write!(
            rows,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td><span class=\"pill {}\">{}</span></td><td>{}</td><td>{}</td></tr>",
            r.seq,
            offset(r.started_unix_ms, start),
            val(&d["mode"]),
            val(&d["via"]),
            if compiled { "good" } else { "bad" },
            if compiled { "compiled" } else { "failed" },
            errs,
            val(&d["message"]),
        );
    }
    format!(
        "<section><h2>Reloads</h2><table><thead><tr><th>#</th><th>Time</th><th>Mode</th><th>Via</th><th>Compiled</th><th>Error lines after</th><th>Message</th></tr></thead><tbody>{rows}</tbody></table></section>"
    )
}

fn verifies(f: &Facts) -> String {
    if f.verifies.is_empty() {
        return String::new();
    }
    let mut out = String::from("<section><h2>Verify</h2>");
    for v in &f.verifies {
        let d = &v.details;
        let status = d["status"].as_str().unwrap_or("error");
        let t = &d["tests"];
        let _ = write!(
            out,
            "<div class=\"block\"><span class=\"pill {}\">{}</span> step {} &middot; exit code {} &middot; target <code>{}</code> &middot; tests passed {}, failed {}, skipped {}",
            if status == "passed" { "good" } else { "bad" },
            esc(status),
            v.seq,
            val(&d["exit_code"]),
            val(&d["target"]),
            val(&t["passed"]),
            val(&t["failed"]),
            val(&t["skipped"]),
        );
        let problems: Vec<&Value> = ["problems", "message"]
            .iter()
            .flat_map(|k| match &d[*k] {
                Value::Array(a) => a.iter().collect::<Vec<_>>(),
                Value::String(_) => vec![&d[*k]],
                _ => vec![],
            })
            .chain(t["errors"].as_array().into_iter().flatten())
            .collect();
        if !problems.is_empty() {
            out.push_str("<ul>");
            for p in problems {
                let _ = write!(out, "<li>{}</li>", val(p));
            }
            out.push_str("</ul>");
        }
        out.push_str("</div>");
    }
    out.push_str("</section>");
    out
}

fn metrics(f: &Facts) -> String {
    if f.metrics.is_empty() {
        return String::new();
    }
    let mut out = String::from("<section><h2>App metrics</h2>");
    for m in &f.metrics {
        let _ = write!(
            out,
            "<div class=\"block\"><b>{}</b> (step {})<table class=\"kv\">",
            val(&m.details["kind"]),
            m.seq
        );
        for (k, v) in m.details["metrics"].as_object().into_iter().flatten() {
            let _ = write!(out, "<tr><td>{}</td><td>{}</td></tr>", esc(k), val(v));
        }
        out.push_str("</table></div>");
    }
    out.push_str("</section>");
    out
}

fn errors(f: &Facts) -> String {
    if f.errors.is_empty() {
        return "<section><h2>Errors from logs</h2><p class=\"muted\">No error lines were seen in the logs read during the session.</p></section>".to_string();
    }
    let lines: Vec<String> = f.errors.iter().map(|e| esc(e)).collect();
    format!(
        "<section><h2>Errors from logs ({})</h2><pre>{}</pre></section>",
        f.errors.len(),
        lines.join("\n")
    )
}

const CSS: &str = ":root{--bg:#0f172a;--surface:#1e293b;--border:#334155;--text:#e2e8f0;--muted:#94a3b8;--green:#22c55e;--yellow:#eab308;--red:#ef4444;--cyan:#06b6d4}\
*{box-sizing:border-box}body{margin:0;padding:2rem;background:var(--bg);color:var(--text);font:14px/1.5 system-ui,-apple-system,'Segoe UI',Roboto,sans-serif}\
h1{font-size:1.5rem;margin:0 0 .25rem}h2{font-size:1.05rem;color:var(--cyan);margin:2rem 0 .75rem}\
.sub,.muted,footer{color:var(--muted)}code{font:12px ui-monospace,SFMono-Regular,Menlo,monospace;word-break:break-all}\
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(170px,1fr));gap:1rem;margin-top:1.5rem}\
.card,.block{background:var(--surface);border:1px solid var(--border);border-radius:.75rem;padding:1rem}.block{margin-bottom:.75rem}\
.card .label{color:var(--muted);font-size:.75rem;text-transform:uppercase;letter-spacing:.05em}.card .val{font-size:1.1rem;font-weight:600;margin-top:.25rem}\
.card.good{border-left:4px solid var(--green)}.card.bad{border-left:4px solid var(--red)}.card.warn{border-left:4px solid var(--yellow)}.card.muted{border-left:4px solid var(--border)}\
.score{display:flex;align-items:center;gap:1rem;margin-bottom:.75rem}.big{font-size:2.4rem;font-weight:700}\
.good.big{color:var(--green)}.warn.big{color:var(--yellow)}.bad.big{color:var(--red)}\
.dim{display:grid;grid-template-columns:160px 1fr 40px;gap:.75rem;align-items:center;margin:.25rem 0}\
.bar{height:6px;border-radius:3px;background:var(--border);overflow:hidden}.fill{height:100%}.fill.good{background:var(--green)}.fill.warn{background:var(--yellow)}.fill.bad{background:var(--red)}\
table{width:100%;border-collapse:collapse;background:var(--surface);border-radius:.5rem}th,td{text-align:left;vertical-align:top;padding:.4rem .6rem;border-bottom:1px solid var(--border)}\
th{color:var(--muted);font-weight:500}td.args{max-width:28rem}tr.failrow td{background:rgba(239,68,68,.08)}table.kv{margin-top:.5rem}\
.pill{display:inline-block;padding:0 .5rem;border-radius:999px;font-size:.75rem;font-weight:600}.pill.good{background:rgba(34,197,94,.15);color:var(--green)}.pill.bad{background:rgba(239,68,68,.15);color:var(--red)}\
a{color:var(--cyan)}pre{background:var(--surface);border:1px solid var(--border);border-radius:.5rem;padding:1rem;overflow-x:auto;white-space:pre-wrap;color:#fca5a5;font-size:12px}\
.shots{display:grid;grid-template-columns:repeat(auto-fill,minmax(220px,1fr));gap:1rem}figure{margin:0;background:var(--surface);border:1px solid var(--border);border-radius:.75rem;padding:.5rem}\
figure img{width:100%;border-radius:.4rem;background:#000;image-rendering:auto}figcaption{font-size:.8rem;color:var(--muted);margin-top:.4rem}\
.noimg{padding:2rem 1rem;text-align:center;color:var(--muted);border:1px dashed var(--border);border-radius:.4rem}footer{margin-top:2.5rem;font-size:.75rem;text-align:center}\
@media(max-width:700px){body{padding:1rem}td.args{display:none}th:nth-child(6){display:none}}";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_markup_and_quotes() {
        assert_eq!(
            esc(r#"<script>"a" & 'b'</script>"#),
            "&lt;script&gt;&quot;a&quot; &amp; &#39;b&#39;&lt;/script&gt;"
        );
    }

    #[test]
    fn formats_times() {
        assert_eq!(utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(offset(62_300, 0), "+01:02.3");
        assert_eq!(duration(1_500), "1.5s");
        assert_eq!(duration(61_000), "1m 01s");
    }
}

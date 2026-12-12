//! HTML report rendering of a snapshot comparison.

use super::{is_negligible, ComparisonResult};
use std::path::Path;

pub fn generate_html_comparison(result: &ComparisonResult, output: &Path) -> anyhow::Result<()> {
    let html = build_comparison_html(result);
    std::fs::write(output, &html)
        .map_err(|e| anyhow::anyhow!("Cannot write {}: {}", output.display(), e))?;
    println!("Comparison report written to: {}", output.display());
    Ok(())
}

fn delta_badge_html(diff: f64, higher_is_better: bool) -> String {
    if is_negligible(diff) {
        return r#"<span class="delta delta-neutral">0</span>"#.to_string();
    }
    let (class, sign) = if diff > 0.0 {
        if higher_is_better {
            ("delta-good", "+")
        } else {
            ("delta-bad", "+")
        }
    } else {
        if higher_is_better {
            ("delta-bad", "")
        } else {
            ("delta-good", "")
        }
    };
    format!(
        r#"<span class="delta {}">{}{:.0}</span>"#,
        class, sign, diff
    )
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn build_comparison_html(result: &ComparisonResult) -> String {
    let r1 = &result.run1;
    let r2 = &result.run2;
    let d = &result.deltas;

    let health_diff = d.health.diff();
    let health_effectively_same = is_negligible(health_diff);
    let health_color = if health_effectively_same {
        "#6366f1"
    } else if health_diff > 0.0 {
        "#10b981"
    } else {
        "#ef4444"
    };
    let health_direction = if health_effectively_same {
        "Unchanged"
    } else if health_diff > 0.0 {
        "Improved"
    } else {
        "Declined"
    };

    let mut html = String::with_capacity(32 * 1024);
    html.push_str(&format!(r##"<!DOCTYPE html>
<html lang="en" data-theme="dark">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Falcon — Report Comparison</title>
<style>
@import url('https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700;800&family=JetBrains+Mono:wght@400;500&display=swap');
:root {{ --font-sans:'Inter',-apple-system,sans-serif; --font-mono:'JetBrains Mono',monospace; --radius:12px; --radius-sm:8px; --accent:#6366f1; --accent-light:#818cf8; --accent-bg:rgba(99,102,241,.08); }}
[data-theme="dark"] {{ --bg:#0f0f14; --card:#1a1a24; --surface:#1e1e2a; --border:#2a2a3a; --text:#e4e4ef; --text2:#8888a0; --text3:#5c5c72; --ring:#2a2a3a; --good:#10b981; --bad:#ef4444; --warn:#f59e0b; --hover:rgba(99,102,241,.06); }}
[data-theme="light"] {{ --bg:#f5f5f7; --card:#fff; --surface:#f0f0f5; --border:#e2e2ea; --text:#1a1a2e; --text2:#6b6b80; --text3:#9999aa; --ring:#e2e2ea; --good:#059669; --bad:#dc2626; --warn:#d97706; --hover:rgba(99,102,241,.04); }}
*{{margin:0;padding:0;box-sizing:border-box}} html{{font-size:15px}} body{{font-family:var(--font-sans);background:var(--bg);color:var(--text);padding:32px;max-width:960px;margin:0 auto;-webkit-font-smoothing:antialiased}}
h1{{font-size:1.5rem;font-weight:800;margin-bottom:4px;letter-spacing:-.02em}}
.sub{{font-size:.8rem;color:var(--text3);margin-bottom:28px}}
.brand{{display:inline;background:linear-gradient(135deg,#6366f1,#a78bfa);-webkit-background-clip:text;-webkit-text-fill-color:transparent}}

.runs-row{{display:grid;grid-template-columns:1fr auto 1fr;gap:16px;margin-bottom:28px;align-items:stretch}}
.run-card{{background:var(--card);border:1px solid var(--border);border-radius:var(--radius);padding:18px 20px}}
.run-label{{font-size:.68rem;font-weight:600;text-transform:uppercase;letter-spacing:.06em;color:var(--text3);margin-bottom:6px}}
.run-time{{font-size:.95rem;font-weight:600}}
.run-meta{{font-size:.78rem;color:var(--text2);margin-top:4px;font-family:var(--font-mono)}}
.vs-badge{{align-self:center;background:var(--accent-bg);color:var(--accent-light);width:40px;height:40px;border-radius:50%;display:flex;align-items:center;justify-content:center;font-weight:800;font-size:.85rem}}

.section{{background:var(--card);border:1px solid var(--border);border-radius:var(--radius);padding:20px 24px;margin-bottom:20px}}
.section h2{{font-size:.9rem;font-weight:600;margin-bottom:14px;color:var(--text2)}}

.compare-table{{width:100%;border-collapse:collapse}}
.compare-table th{{text-align:left;padding:8px 12px;font-size:.7rem;font-weight:600;text-transform:uppercase;letter-spacing:.06em;color:var(--text3);border-bottom:1px solid var(--border)}}
.compare-table td{{padding:10px 12px;border-bottom:1px solid rgba(42,42,58,.5);font-size:.85rem}}
.compare-table tr:hover td{{background:var(--hover)}}
.compare-table .metric-name{{font-weight:500}}
.compare-table .val{{font-family:var(--font-mono);font-weight:600;text-align:right;min-width:70px}}
.compare-table .arrow-cell{{text-align:center;width:40px;font-size:1rem}}

.delta{{padding:2px 8px;border-radius:10px;font-size:.72rem;font-weight:700;font-family:var(--font-mono)}}
.delta-good{{background:rgba(16,185,129,.12);color:var(--good)}}
.delta-bad{{background:rgba(239,68,68,.1);color:var(--bad)}}
.delta-neutral{{background:rgba(99,102,241,.08);color:var(--text3)}}

.health-hero{{display:flex;align-items:center;gap:24px;margin-bottom:28px;background:var(--card);border:1px solid var(--border);border-radius:var(--radius);padding:24px;border-left:4px solid {hc}}}
.health-delta{{font-size:2.4rem;font-weight:800;color:{hc};letter-spacing:-.03em}}
.health-dir{{font-size:.9rem;font-weight:600;color:{hc}}}
.health-detail{{font-size:.78rem;color:var(--text2);margin-top:2px}}

.rule-row{{display:flex;align-items:center;gap:10px;padding:6px 0;font-size:.82rem}}
.rule-name{{font-family:var(--font-mono);font-size:.75rem;color:var(--text2);flex:1}}
.rule-delta{{font-family:var(--font-mono);font-weight:600;min-width:50px;text-align:right}}
.rule-delta.pos{{color:var(--bad)}} .rule-delta.neg{{color:var(--good)}}
.rule-chip{{padding:2px 8px;border-radius:6px;font-size:.68rem;font-weight:600}}
.rule-chip-new{{background:rgba(245,158,11,.1);color:var(--warn)}}
.rule-chip-gone{{background:rgba(16,185,129,.1);color:var(--good)}}

.footer{{margin-top:32px;padding-top:12px;border-top:1px solid var(--border);font-size:.75rem;color:var(--text3)}}
</style>
</head>
<body>
<h1><span class="brand">Falcon</span> Report Comparison</h1>
<p class="sub">Side-by-side analysis delta between two runs</p>
"##, hc = health_color));

    // Runs header
    html.push_str(&format!(r#"<div class="runs-row">
  <div class="run-card"><div class="run-label">Run 1 (Baseline)</div><div class="run-time">{t1}</div><div class="run-meta">{b1} &bull; {f1} files</div></div>
  <div class="vs-badge">vs</div>
  <div class="run-card"><div class="run-label">Run 2 (Latest)</div><div class="run-time">{t2}</div><div class="run-meta">{b2} &bull; {f2} files</div></div>
</div>"#,
        t1 = esc(&r1.timestamp), b1 = esc(r1.branch.as_deref().unwrap_or("—")), f1 = r1.file_count,
        t2 = esc(&r2.timestamp), b2 = esc(r2.branch.as_deref().unwrap_or("—")), f2 = r2.file_count,
    ));

    // Health hero
    let health_display = if health_effectively_same {
        "0".to_string()
    } else {
        let sign = if health_diff > 0.0 { "+" } else { "" };
        format!("{}{:.0}", sign, health_diff)
    };
    let health_icon = if health_effectively_same {
        "═"
    } else if health_diff > 0.0 {
        "▲"
    } else {
        "▼"
    };
    html.push_str(&format!(r#"<div class="health-hero">
  <div class="health-delta">{icon} {display}</div>
  <div><div class="health-dir">{dir}</div><div class="health-detail">{b:.0} → {a:.0} health score</div></div>
</div>"#,
        icon = health_icon, display = health_display, dir = health_direction,
        b = d.health.before, a = d.health.after,
    ));

    // Overview table
    html.push_str(r#"<div class="section"><h2>Overview</h2><table class="compare-table"><thead><tr><th>Metric</th><th class="val">Run 1</th><th class="arrow-cell"></th><th class="val">Run 2</th><th>Delta</th></tr></thead><tbody>"#);
    compare_row(
        &mut html,
        "Files",
        &d.files.before.to_string(),
        &d.files.after.to_string(),
        d.files.diff() as f64,
        false,
    );
    compare_row(
        &mut html,
        "Lines of Code",
        &d.lines.before.to_string(),
        &d.lines.after.to_string(),
        d.lines.diff() as f64,
        false,
    );
    compare_row(
        &mut html,
        "Health Score",
        &format!("{:.0}", d.health.before),
        &format!("{:.0}", d.health.after),
        d.health.diff(),
        true,
    );
    compare_row(
        &mut html,
        "Total Issues",
        &d.total_issues.before.to_string(),
        &d.total_issues.after.to_string(),
        d.total_issues.diff() as f64,
        false,
    );
    html.push_str("</tbody></table></div>");

    // Issues table
    html.push_str(r#"<div class="section"><h2>Issues Breakdown</h2><table class="compare-table"><thead><tr><th>Severity</th><th class="val">Run 1</th><th class="arrow-cell"></th><th class="val">Run 2</th><th>Delta</th></tr></thead><tbody>"#);
    compare_row(
        &mut html,
        "Errors",
        &d.errors.before.to_string(),
        &d.errors.after.to_string(),
        d.errors.diff() as f64,
        false,
    );
    compare_row(
        &mut html,
        "Warnings",
        &d.warnings.before.to_string(),
        &d.warnings.after.to_string(),
        d.warnings.diff() as f64,
        false,
    );
    compare_row(
        &mut html,
        "Info",
        &d.info.before.to_string(),
        &d.info.after.to_string(),
        d.info.diff() as f64,
        false,
    );
    html.push_str("</tbody></table></div>");

    // Metrics table
    html.push_str(r#"<div class="section"><h2>Metrics</h2><table class="compare-table"><thead><tr><th>Metric</th><th class="val">Run 1</th><th class="arrow-cell"></th><th class="val">Run 2</th><th>Delta</th></tr></thead><tbody>"#);
    compare_row(
        &mut html,
        "Avg Cyclomatic Complexity",
        &format!("{:.1}", d.avg_cc.before),
        &format!("{:.1}", d.avg_cc.after),
        d.avg_cc.diff(),
        false,
    );
    compare_row(
        &mut html,
        "Max Cyclomatic Complexity",
        &d.max_cc.before.to_string(),
        &d.max_cc.after.to_string(),
        d.max_cc.diff() as f64,
        false,
    );
    compare_row(
        &mut html,
        "Avg Maintainability Index",
        &format!("{:.1}", d.avg_mi.before),
        &format!("{:.1}", d.avg_mi.after),
        d.avg_mi.diff(),
        true,
    );
    compare_row(
        &mut html,
        "God Files (>500 LOC)",
        &d.god_files.before.to_string(),
        &d.god_files.after.to_string(),
        d.god_files.diff() as f64,
        false,
    );
    html.push_str("</tbody></table></div>");

    // Rule changes
    if !d.rules_changed.is_empty() || !d.rules_added.is_empty() || !d.rules_removed.is_empty() {
        html.push_str(r#"<div class="section"><h2>Rule Changes</h2>"#);

        if !d.rules_changed.is_empty() {
            for (rule, delta) in d.rules_changed.iter().take(15) {
                let cls = if *delta > 0 { "pos" } else { "neg" };
                let sign = if *delta > 0 { "+" } else { "" };
                html.push_str(&format!(
                    r#"<div class="rule-row"><span class="rule-name">{rule}</span><span class="rule-delta {cls}">{sign}{delta}</span></div>"#,
                    rule = esc(rule), cls = cls, sign = sign, delta = delta
                ));
            }
        }

        if !d.rules_added.is_empty() {
            for (rule, count) in d.rules_added.iter().take(10) {
                html.push_str(&format!(
                    r#"<div class="rule-row"><span class="rule-chip rule-chip-new">NEW</span><span class="rule-name">{rule}</span><span class="rule-delta pos">+{count}</span></div>"#,
                    rule = esc(rule), count = count
                ));
            }
        }

        if !d.rules_removed.is_empty() {
            for (rule, count) in d.rules_removed.iter().take(10) {
                html.push_str(&format!(
                    r#"<div class="rule-row"><span class="rule-chip rule-chip-gone">RESOLVED</span><span class="rule-name">{rule}</span><span class="rule-delta neg">-{count}</span></div>"#,
                    rule = esc(rule), count = count
                ));
            }
        }

        html.push_str("</div>");
    }

    html.push_str(&format!(
        r#"<div class="footer">Generated by Falcon v{} &mdash; Rust-powered static analysis for Flutter &amp; Dart</div>"#,
        env!("CARGO_PKG_VERSION")
    ));
    html.push_str("</body></html>");
    html
}

fn compare_row(
    html: &mut String,
    label: &str,
    before: &str,
    after: &str,
    diff: f64,
    higher_is_better: bool,
) {
    let arrow = if is_negligible(diff) { "─" } else { "→" };
    let badge = delta_badge_html(diff, higher_is_better);
    html.push_str(&format!(
        r#"<tr><td class="metric-name">{label}</td><td class="val">{before}</td><td class="arrow-cell">{arrow}</td><td class="val">{after}</td><td>{badge}</td></tr>"#,
        label = label, before = before, after = after, arrow = arrow, badge = badge
    ));
}

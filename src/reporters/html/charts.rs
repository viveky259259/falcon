//! Severity donut, top-rules bar chart and complexity hotspots table.

use super::*;

pub(super) fn severity_donut(errors: usize, warnings: usize, infos: usize) -> String {
    let total = (errors + warnings + infos) as f64;
    if total == 0.0 {
        return String::from(
            r#"<div class="chart-card"><h3>Severity Distribution</h3><div class="empty-state">No issues</div></div>"#,
        );
    }

    let r = 80.0;
    let circumference = 2.0 * std::f64::consts::PI * r;

    let e_pct = errors as f64 / total;
    let w_pct = warnings as f64 / total;
    let i_pct = infos as f64 / total;

    let e_dash = circumference * e_pct;
    let w_dash = circumference * w_pct;
    let i_dash = circumference * i_pct;

    let e_offset = 0.0;
    let w_offset = circumference - e_dash;
    let i_offset = circumference - e_dash - w_dash;

    format!(
        r##"<div class="chart-card">
  <h3>Severity Distribution</h3>
  <div class="donut-container">
    <svg viewBox="0 0 200 200" class="donut-svg">
      <circle cx="100" cy="100" r="{r}" fill="none" stroke="var(--error)" stroke-width="24"
        stroke-dasharray="{e_dash} {e_gap}" stroke-dashoffset="{e_off}" transform="rotate(-90 100 100)"/>
      <circle cx="100" cy="100" r="{r}" fill="none" stroke="var(--warning)" stroke-width="24"
        stroke-dasharray="{w_dash} {w_gap}" stroke-dashoffset="{w_off}" transform="rotate(-90 100 100)"/>
      <circle cx="100" cy="100" r="{r}" fill="none" stroke="var(--info)" stroke-width="24"
        stroke-dasharray="{i_dash} {i_gap}" stroke-dashoffset="{i_off}" transform="rotate(-90 100 100)"/>
      <text x="100" y="95" text-anchor="middle" class="donut-total">{total}</text>
      <text x="100" y="115" text-anchor="middle" class="donut-sub">total issues</text>
    </svg>
    <div class="donut-legend">
      <div class="legend-item"><span class="legend-dot" style="background:var(--error)"></span>Errors<span class="legend-val">{errors} ({e_pct_d}%)</span></div>
      <div class="legend-item"><span class="legend-dot" style="background:var(--warning)"></span>Warnings<span class="legend-val">{warnings} ({w_pct_d}%)</span></div>
      <div class="legend-item"><span class="legend-dot" style="background:var(--info)"></span>Info<span class="legend-val">{infos} ({i_pct_d}%)</span></div>
    </div>
  </div>
</div>"##,
        r = r,
        e_dash = e_dash,
        e_gap = circumference - e_dash,
        e_off = e_offset,
        w_dash = w_dash,
        w_gap = circumference - w_dash,
        w_off = w_offset,
        i_dash = i_dash,
        i_gap = circumference - i_dash,
        i_off = i_offset,
        total = total as usize,
        errors = errors,
        warnings = warnings,
        infos = infos,
        e_pct_d = (e_pct * 100.0) as u32,
        w_pct_d = (w_pct * 100.0) as u32,
        i_pct_d = (i_pct * 100.0) as u32
    )
}

pub(super) fn top_rules_chart(issues: &[Issue]) -> String {
    let mut rule_counts: HashMap<&str, usize> = HashMap::new();
    for issue in issues {
        *rule_counts.entry(&issue.rule).or_insert(0) += 1;
    }

    let mut sorted: Vec<(&&str, &usize)> = rule_counts.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(a.1));
    let top_n = sorted.iter().take(10);

    let max_val = sorted.first().map(|(_, v)| **v).unwrap_or(1);

    let mut html = String::from(
        r#"<div class="chart-card">
  <h3>Top Rules by Frequency</h3>
  <div class="bar-chart">"#,
    );

    for (rule, count) in top_n {
        let pct = (**count as f64 / max_val as f64 * 100.0) as u32;
        html.push_str(&format!(
            r#"<div class="bar-row">
      <span class="bar-label" title="{rule}">{rule_short}</span>
      <div class="bar-track"><div class="bar-fill" style="width:{pct}%"></div></div>
      <span class="bar-value">{count}</span>
    </div>"#,
            rule = html_escape(rule),
            rule_short = html_escape(if rule.len() > 32 { &rule[..32] } else { rule }),
            pct = pct,
            count = count
        ));
    }

    html.push_str("</div></div>");
    html
}

pub(super) fn hotspots_section(metrics: &[(PathBuf, MetricsResults)]) -> String {
    let mut file_scores: Vec<(&PathBuf, u32, u32, f64)> = Vec::new();

    for (path, result) in metrics {
        let max_cc = result
            .functions
            .iter()
            .map(|f| f.cyclomatic_complexity)
            .max()
            .unwrap_or(0);
        let total_loc = result.file_lines_of_code;
        let min_mi = result
            .functions
            .iter()
            .map(|f| f.maintainability_index)
            .fold(f64::MAX, f64::min);
        let min_mi = if min_mi == f64::MAX { 100.0 } else { min_mi };
        if max_cc > 5 || total_loc > 200 {
            file_scores.push((path, max_cc, total_loc, min_mi));
        }
    }

    file_scores.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)));
    let top = file_scores.iter().take(10);

    let mut html = String::from(
        r#"<div class="section-card">
  <h3>Complexity Hotspots</h3>
  <p class="section-sub">Files with highest cyclomatic complexity — prioritize for refactoring</p>
  <table class="data-table"><thead><tr>
    <th>File</th><th>Max CC</th><th>LOC</th><th>Min MI</th><th>Risk</th>
  </tr></thead><tbody>"#,
    );

    for (path, cc, loc, mi) in top {
        let risk = if *cc > 20 || *mi < 20.0 {
            r#"<span class="risk-badge risk-high">High</span>"#
        } else if *cc > 10 || *mi < 40.0 {
            r#"<span class="risk-badge risk-med">Medium</span>"#
        } else {
            r#"<span class="risk-badge risk-low">Low</span>"#
        };
        let file_name = path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("unknown");
        let cc_class = metric_class(*cc, 10, 20, 30);
        let mi_class = metric_class_inverted(*mi, 20.0, 40.0, 60.0);

        html.push_str(&format!(
            r#"<tr><td class="file-cell" title="{full}">{name}</td><td class="{cc_cls}">{cc}</td><td>{loc}</td><td class="{mi_cls}">{mi:.1}</td><td>{risk}</td></tr>"#,
            full = html_escape(&path.display().to_string()),
            name = html_escape(file_name),
            cc_cls = cc_class, cc = cc,
            loc = loc,
            mi_cls = mi_class, mi = mi,
            risk = risk
        ));
    }

    html.push_str("</tbody></table></div>");
    html
}

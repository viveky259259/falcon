//! Issues table and metrics tables, plus metric threshold classification.

use super::*;

pub(super) fn issues_section(issues: &[Issue], total: usize) -> String {
    let mut by_file: HashMap<String, Vec<&Issue>> = HashMap::new();
    for issue in issues {
        let file_name = issue
            .file
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("unknown")
            .to_string();
        by_file.entry(file_name).or_default().push(issue);
    }

    let mut file_groups: Vec<(String, Vec<&Issue>)> = by_file.into_iter().collect();
    file_groups.sort_by(|a, b| {
        let a_err = a.1.iter().filter(|i| i.severity == Severity::Error).count();
        let b_err = b.1.iter().filter(|i| i.severity == Severity::Error).count();
        b_err.cmp(&a_err).then(b.1.len().cmp(&a.1.len()))
    });

    let mut html = format!(
        r#"<div class="issues-header">
  <div class="issues-count">{total} issues across {files} files</div>
  <div class="issues-controls">
    <input type="text" class="search-input" placeholder="Search files or rules..." oninput="filterIssues(this.value)"/>
    <div class="filter-pills">
      <button class="pill active" onclick="filterSeverity(this,'all')">All</button>
      <button class="pill" onclick="filterSeverity(this,'error')">Errors</button>
      <button class="pill" onclick="filterSeverity(this,'warning')">Warnings</button>
      <button class="pill" onclick="filterSeverity(this,'info')">Info</button>
    </div>
  </div>
</div>
<div id="issues-list">"#,
        total = total,
        files = file_groups.len()
    );

    for (idx, (file_name, file_issues)) in file_groups.iter().enumerate() {
        let errs = file_issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .count();
        let warns = file_issues
            .iter()
            .filter(|i| i.severity == Severity::Warning)
            .count();
        let infs = file_issues
            .iter()
            .filter(|i| i.severity == Severity::Info)
            .count();

        let open = if idx < 3 { "open" } else { "" };

        html.push_str(&format!(
            r#"<details class="file-group" data-file="{file_lower}" {open}>
  <summary class="file-summary">
    <span class="file-name">{file}</span>
    <span class="file-badges">"#,
            file_lower = html_escape(&file_name.to_lowercase()),
            file = html_escape(file_name),
            open = open
        ));

        if errs > 0 {
            html.push_str(&format!(
                r#"<span class="badge badge-error">{errs} error{}</span>"#,
                if errs != 1 { "s" } else { "" }
            ));
        }
        if warns > 0 {
            html.push_str(&format!(
                r#"<span class="badge badge-warning">{warns} warning{}</span>"#,
                if warns != 1 { "s" } else { "" }
            ));
        }
        if infs > 0 {
            html.push_str(&format!(
                r#"<span class="badge badge-info">{infs} info</span>"#
            ));
        }

        html.push_str("</span></summary>");
        html.push_str(r#"<table class="issue-table"><thead><tr><th style="width:80px">Sev</th><th style="width:70px">Line</th><th style="width:200px">Rule</th><th>Message</th></tr></thead><tbody>"#);

        let mut sorted_issues = file_issues.clone();
        sorted_issues.sort_by_key(|i| i.line);

        for issue in &sorted_issues {
            let (sev_class, sev_label) = match issue.severity {
                Severity::Error => ("sev-error", "ERROR"),
                Severity::Warning => ("sev-warn", "WARN"),
                Severity::Info => ("sev-info", "INFO"),
            };
            html.push_str(&format!(
                r#"<tr class="issue-row" data-severity="{sev_data}" data-rule="{rule_lower}">
  <td><span class="{sev_class}">{sev_label}</span></td>
  <td class="line-num">{line}:{col}</td>
  <td><code class="rule-code">{rule}</code></td>
  <td class="msg-cell">{msg}</td>
</tr>"#,
                sev_data = match issue.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                    Severity::Info => "info",
                },
                rule_lower = html_escape(&issue.rule.to_lowercase()),
                sev_class = sev_class,
                sev_label = sev_label,
                line = issue.line,
                col = issue.column,
                rule = html_escape(&issue.rule),
                msg = html_escape(&issue.message)
            ));
        }

        html.push_str("</tbody></table></details>");
    }

    html.push_str("</div>");
    html
}

pub(super) fn metrics_section(metrics: &[(PathBuf, MetricsResults)]) -> String {
    let mut html = String::new();

    // Functions table
    html.push_str(r#"<div class="section-card">
  <h3>Function Metrics</h3>
  <p class="section-sub">Cyclomatic complexity, maintainability index, and size metrics per function</p>
  <div class="table-scroll">
  <table class="data-table"><thead><tr>
    <th>File</th><th>Function</th><th>CC</th><th>LOC</th><th>MI</th><th>Halstead</th><th>Params</th><th>Nesting</th><th>Widgets</th>
  </tr></thead><tbody>"#);

    for (file, result) in metrics {
        let file_name = file
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("unknown");
        for func in &result.functions {
            let cc_class = metric_class(func.cyclomatic_complexity, 10, 20, 30);
            let mi_class = metric_class_inverted(func.maintainability_index, 20.0, 40.0, 60.0);
            let nest_class = metric_class(func.max_nesting_level, 3, 5, 8);

            html.push_str(&format!(
                r#"<tr><td class="file-cell">{file}</td><td><code>{name}</code></td><td class="{cc_cls}">{cc}</td><td>{loc}</td><td class="{mi_cls}">{mi:.1}</td><td>{hv:.0}</td><td>{params}</td><td class="{nest_cls}">{nest}</td><td>{widgets}</td></tr>"#,
                file = html_escape(file_name),
                name = html_escape(&func.name),
                cc_cls = cc_class, cc = func.cyclomatic_complexity,
                loc = func.lines_of_code,
                mi_cls = mi_class, mi = func.maintainability_index,
                hv = func.halstead_volume,
                params = func.number_of_parameters,
                nest_cls = nest_class, nest = func.max_nesting_level,
                widgets = func.number_of_used_widgets,
            ));
        }
    }
    html.push_str("</tbody></table></div></div>");

    // Classes table
    html.push_str(r#"<div class="section-card">
  <h3>Class Metrics</h3>
  <p class="section-sub">Object-oriented complexity metrics per class</p>
  <div class="table-scroll">
  <table class="data-table"><thead><tr>
    <th>File</th><th>Class</th><th>Methods</th><th>WMC</th><th>CBO</th><th>DIT</th><th>RFC</th><th>LCOM</th><th>TCC</th><th>WOC</th>
  </tr></thead><tbody>"#);

    for (file, result) in metrics {
        let file_name = file
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("unknown");
        for class in &result.classes {
            let cbo_class = metric_class(class.coupling_between_objects, 5, 10, 15);
            let wmc_class = metric_class(class.weighted_methods_per_class, 10, 20, 30);

            html.push_str(&format!(
                r#"<tr><td class="file-cell">{file}</td><td><code>{name}</code></td><td>{methods}</td><td class="{wmc_cls}">{wmc}</td><td class="{cbo_cls}">{cbo}</td><td>{dit}</td><td>{rfc}</td><td>{lcom}</td><td>{tcc:.2}</td><td>{woc:.2}</td></tr>"#,
                file = html_escape(file_name),
                name = html_escape(&class.name),
                methods = class.number_of_methods,
                wmc_cls = wmc_class, wmc = class.weighted_methods_per_class,
                cbo_cls = cbo_class, cbo = class.coupling_between_objects,
                dit = class.depth_of_inheritance,
                rfc = class.response_for_class,
                lcom = class.lack_of_cohesion,
                tcc = class.tight_class_cohesion,
                woc = class.weight_of_class,
            ));
        }
    }
    html.push_str("</tbody></table></div></div>");

    html
}

pub(super) fn metric_class(value: u32, noted: u32, warning: u32, alarm: u32) -> &'static str {
    if value >= alarm {
        "metric-alarm"
    } else if value >= warning {
        "metric-warning"
    } else if value >= noted {
        "metric-noted"
    } else {
        "metric-ok"
    }
}

pub(super) fn metric_class_inverted(
    value: f64,
    alarm: f64,
    warning: f64,
    noted: f64,
) -> &'static str {
    if value <= alarm {
        "metric-alarm"
    } else if value <= warning {
        "metric-warning"
    } else if value <= noted {
        "metric-noted"
    } else {
        "metric-ok"
    }
}

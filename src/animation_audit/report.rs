use super::*;

pub fn print_animation_report(report: &AnimationAuditReport) {
    println!("\n{}", "=== Animation Audit Report ===".bold().cyan());
    println!("Files scanned: {}", report.files_scanned.to_string().bold());
    println!(
        "Animation Controllers found: {}",
        report.total_animation_controllers.to_string().bold()
    );
    println!(
        "Issues detected: {}",
        report.issues.len().to_string().bold()
    );
    println!("Score: {} / 100", report.score.to_string().bold());

    if !report.issues.is_empty() {
        println!("\n{}", "Issues:".bold().underline());
        for issue in &report.issues {
            println!(
                "\n[{}] {} (line {})",
                issue.severity.colored_str(),
                issue.category.bold(),
                issue.line
            );
            println!("  File: {}", issue.file.display());
            println!("  Code: {}", issue.snippet.italic());
            println!("  Detail: {}", issue.detail);
            println!("  Suggestion: {}", issue.suggestion.green());
        }
    } else {
        println!(
            "\n{}",
            "No animation issues found! Great job.".green().bold()
        );
    }
}

pub fn write_animation_html_report(report: &AnimationAuditReport, path: &Path) -> Result<()> {
    let html = generate_html_report(report);
    std::fs::write(path, html)?;
    Ok(())
}

pub(super) fn generate_html_report(report: &AnimationAuditReport) -> String {
    let mut html = String::from(
        r#"<!DOCTYPE html>
<html>
<head>
    <title>Animation Audit Report</title>
    <style>
        body { font-family: Arial, sans-serif; margin: 20px; background: #f5f5f5; }
        .header { background: #2c3e50; color: white; padding: 20px; border-radius: 8px; }
        .stats { display: flex; gap: 20px; margin: 20px 0; }
        .stat-box { background: white; padding: 15px; border-radius: 8px; box-shadow: 0 2px 4px rgba(0,0,0,0.1); }
        .stat-label { color: #7f8c8d; font-size: 12px; text-transform: uppercase; }
        .stat-value { font-size: 24px; font-weight: bold; color: #2c3e50; }
        .score { color: #27ae60; }
        .score.low { color: #e74c3c; }
        .issues { margin-top: 30px; }
        .issue { background: white; padding: 15px; margin: 10px 0; border-left: 4px solid #e74c3c; border-radius: 4px; }
        .issue.warning { border-left-color: #f39c12; }
        .issue.info { border-left-color: #3498db; }
        .severity { display: inline-block; padding: 4px 8px; border-radius: 4px; font-size: 12px; font-weight: bold; }
        .severity.error { background: #e74c3c; color: white; }
        .severity.warning { background: #f39c12; color: white; }
        .severity.info { background: #3498db; color: white; }
        .category { font-weight: bold; margin: 10px 0 5px 0; }
        .code { background: #ecf0f1; padding: 8px; border-radius: 4px; font-family: monospace; font-size: 12px; margin: 5px 0; }
        .suggestion { color: #27ae60; margin-top: 5px; }
        .no-issues { background: white; padding: 20px; border-radius: 8px; color: #27ae60; text-align: center; }
    </style>
</head>
<body>
    <div class="header">
        <h1>Animation Audit Report</h1>
        <p>Static analysis of Dart animation code for performance anti-patterns</p>
    </div>
"#,
    );

    let score_class = if report.score >= 80 {
        "score"
    } else {
        "score low"
    };

    html.push_str(&format!(
        r#"    <div class="stats">
        <div class="stat-box">
            <div class="stat-label">Files Scanned</div>
            <div class="stat-value">{}</div>
        </div>
        <div class="stat-box">
            <div class="stat-label">Animation Controllers</div>
            <div class="stat-value">{}</div>
        </div>
        <div class="stat-box">
            <div class="stat-label">Issues Found</div>
            <div class="stat-value">{}</div>
        </div>
        <div class="stat-box">
            <div class="stat-label">Overall Score</div>
            <div class="stat-value {}">{}/100</div>
        </div>
    </div>
"#,
        report.files_scanned,
        report.total_animation_controllers,
        report.issues.len(),
        score_class,
        report.score
    ));

    if report.issues.is_empty() {
        html.push_str(
            r#"    <div class="no-issues">
        <h2>✓ No animation issues found! Great job.</h2>
    </div>
"#,
        );
    } else {
        html.push_str("    <div class=\"issues\">\n        <h2>Issues Detected</h2>\n");

        for issue in &report.issues {
            let issue_class = match issue.severity {
                AnimSeverity::Error => "error",
                AnimSeverity::Warning => "warning",
                AnimSeverity::Info => "info",
            };

            html.push_str(&format!(
                r#"        <div class="issue {}">
            <div style="display: flex; justify-content: space-between; align-items: center;">
                <span class="severity {}">{}</span>
                <span style="color: #7f8c8d; font-size: 12px;">{} (line {})</span>
            </div>
            <div class="category">{}</div>
            <div style="color: #555; font-size: 14px; margin: 5px 0;">{}</div>
            <div class="code">{}</div>
            <div style="color: #555; margin: 5px 0;"><strong>Issue:</strong> {}</div>
            <div class="suggestion"><strong>Suggestion:</strong> {}</div>
        </div>
"#,
                issue_class,
                issue_class,
                issue.severity.as_str(),
                issue.file.display(),
                issue.line,
                issue.category,
                issue.detail,
                html_escape(&issue.snippet),
                issue.detail,
                issue.suggestion
            ));
        }

        html.push_str("    </div>\n");
    }

    html.push_str("</body>\n</html>\n");
    html
}

pub(super) fn html_escape(s: &str) -> String {
    s.replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace("\"", "&quot;")
}

use super::*;

/// Write a self-contained dark HTML report
pub fn write_theme_html_report(report: &ThemeAuditReport, output_path: &Path) -> Result<()> {
    let error_count = report
        .issues
        .iter()
        .filter(|i| i.severity == ThemeSeverity::Error)
        .count();
    let warning_count = report
        .issues
        .iter()
        .filter(|i| i.severity == ThemeSeverity::Warning)
        .count();
    let info_count = report
        .issues
        .iter()
        .filter(|i| i.severity == ThemeSeverity::Info)
        .count();

    // Build issues HTML
    let mut issues_html = String::new();
    if report.issues.is_empty() {
        issues_html.push_str(r#"<div class="no-issues"><p>✓ No theme issues detected!</p></div>"#);
    } else {
        for issue in &report.issues {
            let severity_class = match issue.severity {
                ThemeSeverity::Error => "error",
                ThemeSeverity::Warning => "warning",
                ThemeSeverity::Info => "info",
            };
            issues_html.push_str(&format!(
                r#"<div class="issue {severity}">
                    <div class="issue-header">
                        <span class="category">{category}</span>
                        <span class="location">{file}:{line}</span>
                    </div>
                    <pre class="code-snippet">{snippet}</pre>
                    <p class="detail">{detail}</p>
                    <p class="suggestion">💡 {suggestion}</p>
                </div>"#,
                severity = severity_class,
                category = issue.category,
                file = issue.file.display(),
                line = issue.line,
                snippet = html_escape(&issue.code_snippet),
                detail = issue.detail,
                suggestion = issue.suggestion,
            ));
        }
    }

    let score_color = if report.score >= 85 {
        "#10b981"
    } else if report.score >= 70 {
        "#f59e0b"
    } else {
        "#ef4444"
    };

    let consistency_percent = (report.summary.consistency_ratio * 100.0) as u32;
    let dark_theme_badge = if report.summary.has_dark_theme {
        r#"<span class="badge success">✓ Configured</span>"#
    } else {
        r#"<span class="badge error">✗ Missing</span>"#
    };

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>Falcon Theme Audit Report</title>
    <style>
        * {{
            margin: 0;
            padding: 0;
            box-sizing: border-box;
        }}

        body {{
            font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Oxygen, Ubuntu, Cantarell, sans-serif;
            background: #0f172a;
            color: #e2e8f0;
            line-height: 1.6;
        }}

        .container {{
            max-width: 1200px;
            margin: 0 auto;
            padding: 40px 20px;
        }}

        .header {{
            text-align: center;
            margin-bottom: 40px;
            border-bottom: 2px solid #334155;
            padding-bottom: 30px;
        }}

        .header h1 {{
            font-size: 2.5em;
            margin-bottom: 10px;
            color: #06b6d4;
        }}

        .score-display {{
            display: inline-flex;
            align-items: center;
            justify-content: center;
            width: 150px;
            height: 150px;
            border-radius: 50%;
            background: linear-gradient(135deg, rgba({}, 0.1), rgba({}, 0.05));
            border: 3px solid {};
            font-size: 3em;
            font-weight: bold;
            color: {};
            margin: 20px 0;
        }}

        .metrics {{
            display: grid;
            grid-template-columns: repeat(auto-fit, minmax(250px, 1fr));
            gap: 20px;
            margin: 30px 0;
        }}

        .metric {{
            background: #1e293b;
            border-left: 4px solid #06b6d4;
            padding: 20px;
            border-radius: 8px;
        }}

        .metric h3 {{
            font-size: 0.9em;
            text-transform: uppercase;
            color: #94a3b8;
            margin-bottom: 10px;
            letter-spacing: 1px;
        }}

        .metric .value {{
            font-size: 2em;
            font-weight: bold;
            color: #06b6d4;
        }}

        .metric .percentage {{
            font-size: 1em;
            color: #cbd5e1;
            margin-top: 5px;
        }}

        .stats {{
            display: grid;
            grid-template-columns: repeat(4, 1fr);
            gap: 15px;
            margin: 20px 0;
        }}

        .stat-item {{
            text-align: center;
            padding: 15px;
            background: #1e293b;
            border-radius: 6px;
        }}

        .stat-item .count {{
            font-size: 1.8em;
            font-weight: bold;
            margin-bottom: 5px;
        }}

        .stat-item .label {{
            font-size: 0.85em;
            color: #94a3b8;
            text-transform: uppercase;
        }}

        .stat-item.error .count {{
            color: #ef4444;
        }}

        .stat-item.warning .count {{
            color: #f59e0b;
        }}

        .stat-item.info .count {{
            color: #3b82f6;
        }}

        .badge {{
            display: inline-block;
            padding: 6px 12px;
            border-radius: 20px;
            font-size: 0.85em;
            font-weight: 600;
            margin-top: 10px;
        }}

        .badge.success {{
            background: rgba(16, 185, 129, 0.2);
            color: #10b981;
            border: 1px solid #10b981;
        }}

        .badge.error {{
            background: rgba(239, 68, 68, 0.2);
            color: #ef4444;
            border: 1px solid #ef4444;
        }}

        .issues-section {{
            margin-top: 40px;
            padding-top: 30px;
            border-top: 2px solid #334155;
        }}

        .issues-section h2 {{
            font-size: 1.5em;
            margin-bottom: 20px;
            color: #06b6d4;
        }}

        .issue {{
            background: #1e293b;
            border-left: 4px solid #94a3b8;
            padding: 20px;
            margin-bottom: 15px;
            border-radius: 6px;
        }}

        .issue.error {{
            border-left-color: #ef4444;
        }}

        .issue.warning {{
            border-left-color: #f59e0b;
        }}

        .issue.info {{
            border-left-color: #3b82f6;
        }}

        .issue-header {{
            display: flex;
            justify-content: space-between;
            align-items: center;
            margin-bottom: 10px;
            flex-wrap: wrap;
            gap: 10px;
        }}

        .category {{
            font-weight: bold;
            color: #06b6d4;
            font-size: 1em;
        }}

        .location {{
            color: #94a3b8;
            font-size: 0.9em;
        }}

        .code-snippet {{
            background: #0f172a;
            padding: 12px;
            border-radius: 4px;
            overflow-x: auto;
            margin: 12px 0;
            border: 1px solid #334155;
            color: #cbd5e1;
            font-size: 0.9em;
        }}

        .detail {{
            color: #cbd5e1;
            margin: 10px 0;
        }}

        .suggestion {{
            color: #a1d8ff;
            background: rgba(3, 102, 214, 0.1);
            padding: 10px 12px;
            border-radius: 4px;
            margin-top: 10px;
        }}

        .no-issues {{
            text-align: center;
            padding: 40px;
            background: rgba(16, 185, 129, 0.1);
            border: 2px solid #10b981;
            border-radius: 8px;
        }}

        .no-issues p {{
            font-size: 1.3em;
            color: #10b981;
            font-weight: 600;
        }}

        .footer {{
            text-align: center;
            margin-top: 40px;
            padding-top: 20px;
            border-top: 1px solid #334155;
            color: #64748b;
            font-size: 0.85em;
        }}
    </style>
</head>
<body>
    <div class="container">
        <div class="header">
            <h1>🎨 Falcon Theme Audit</h1>
            <div class="score-display">{}</div>
            <p>Theme Consistency Score</p>
        </div>

        <div class="metrics">
            <div class="metric">
                <h3>Consistency Ratio</h3>
                <div class="value">{}</div>
                <div class="percentage">{} of theme usage is consistent</div>
            </div>

            <div class="metric">
                <h3>Files Scanned</h3>
                <div class="value">{}</div>
            </div>

            <div class="metric">
                <h3>Issues Found</h3>
                <div class="value">{}</div>
            </div>

            <div class="metric">
                <h3>Dark Mode</h3>
                {}
            </div>
        </div>

        <div class="stats">
            <div class="stat-item error">
                <div class="count">{}</div>
                <div class="label">Errors</div>
            </div>
            <div class="stat-item warning">
                <div class="count">{}</div>
                <div class="label">Warnings</div>
            </div>
            <div class="stat-item info">
                <div class="count">{}</div>
                <div class="label">Info</div>
            </div>
            <div class="stat-item">
                <div class="count">{}</div>
                <div class="label">Hardcoded Colors</div>
            </div>
        </div>

        <div class="issues-section">
            <h2>Issues Detected</h2>
            {}
        </div>

        <div class="footer">
            <p>Generated by Falcon Theme Audit — v1.0</p>
        </div>
    </div>
</body>
</html>"#,
        extract_rgb(score_color),
        extract_rgb(score_color),
        score_color,
        score_color,
        report.score,
        consistency_percent,
        consistency_percent,
        report.total_files_scanned,
        report.issues.len(),
        dark_theme_badge,
        error_count,
        warning_count,
        info_count,
        report.summary.hardcoded_colors,
        issues_html
    );

    fs::write(output_path, html)?;
    Ok(())
}

/// Extract RGB values from hex color
pub(super) fn extract_rgb(hex: &str) -> String {
    let hex = hex.trim_start_matches('#');
    if hex.len() == 6 {
        format!(
            "{}, {}, {}",
            u8::from_str_radix(&hex[0..2], 16).unwrap_or(0),
            u8::from_str_radix(&hex[2..4], 16).unwrap_or(0),
            u8::from_str_radix(&hex[4..6], 16).unwrap_or(0)
        )
    } else {
        "6, 182, 212".to_string()
    }
}

/// HTML escape a string
pub(super) fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

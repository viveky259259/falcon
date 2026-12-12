use super::*;

/// Write an HTML report for localization coverage
pub fn write_l10n_html_report(report: &L10nCoverageReport, path: &Path) -> Result<()> {
    let html_content = generate_html_report(report);
    fs::write(path, html_content)?;
    Ok(())
}

/// Generate HTML content for localization report
pub(super) fn generate_html_report(report: &L10nCoverageReport) -> String {
    let mut html = String::from(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>Localization Coverage Report</title>
    <style>
        * { margin: 0; padding: 0; box-sizing: border-box; }
        body {
            font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Oxygen, Ubuntu, Cantarell, sans-serif;
            background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
            min-height: 100vh;
            padding: 40px 20px;
        }
        .container {
            max-width: 1200px;
            margin: 0 auto;
            background: white;
            border-radius: 12px;
            box-shadow: 0 20px 60px rgba(0,0,0,0.3);
            overflow: hidden;
        }
        .header {
            background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
            color: white;
            padding: 40px;
        }
        .header h1 {
            font-size: 32px;
            margin-bottom: 10px;
        }
        .header p {
            opacity: 0.9;
            font-size: 14px;
        }
        .stats {
            display: grid;
            grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
            gap: 20px;
            padding: 40px;
            background: #f8f9fa;
            border-bottom: 1px solid #e9ecef;
        }
        .stat {
            text-align: center;
        }
        .stat-value {
            font-size: 32px;
            font-weight: bold;
            color: #667eea;
            margin-bottom: 5px;
        }
        .stat-label {
            font-size: 14px;
            color: #6c757d;
            text-transform: uppercase;
            letter-spacing: 0.5px;
        }
        .content {
            padding: 40px;
        }
        .section {
            margin-bottom: 40px;
        }
        .section h2 {
            font-size: 20px;
            color: #333;
            margin-bottom: 20px;
            padding-bottom: 10px;
            border-bottom: 2px solid #667eea;
        }
        table {
            width: 100%;
            border-collapse: collapse;
            margin-bottom: 20px;
        }
        thead {
            background: #f8f9fa;
            font-weight: 600;
            color: #333;
        }
        th {
            padding: 12px;
            text-align: left;
            font-size: 13px;
            text-transform: uppercase;
            letter-spacing: 0.5px;
            color: #6c757d;
        }
        td {
            padding: 12px;
            border-bottom: 1px solid #e9ecef;
        }
        tr:hover {
            background: #f8f9fa;
        }
        .coverage-bar {
            width: 100%;
            height: 20px;
            background: #e9ecef;
            border-radius: 10px;
            overflow: hidden;
            margin: 5px 0;
        }
        .coverage-fill {
            height: 100%;
            background: linear-gradient(90deg, #28a745 0%, #ffc107 50%, #dc3545 100%);
            transition: width 0.3s ease;
        }
        .badge {
            display: inline-block;
            padding: 4px 8px;
            border-radius: 4px;
            font-size: 12px;
            font-weight: 600;
            text-transform: uppercase;
        }
        .badge-error { background: #f8d7da; color: #721c24; }
        .badge-warning { background: #fff3cd; color: #856404; }
        .badge-info { background: #d1ecf1; color: #0c5460; }
        .issue-list {
            background: #f8f9fa;
            border-radius: 8px;
            padding: 20px;
            margin-bottom: 20px;
        }
        .issue-item {
            padding: 12px;
            border-left: 4px solid #667eea;
            margin-bottom: 12px;
            background: white;
            border-radius: 4px;
        }
        .issue-item:last-child {
            margin-bottom: 0;
        }
        .issue-key {
            font-weight: 600;
            color: #333;
            margin-bottom: 5px;
        }
        .issue-detail {
            font-size: 13px;
            color: #6c757d;
            margin-bottom: 5px;
        }
        .issue-suggestion {
            font-size: 13px;
            color: #667eea;
            font-style: italic;
        }
        .footer {
            background: #f8f9fa;
            padding: 20px 40px;
            text-align: center;
            color: #6c757d;
            font-size: 12px;
        }
        .progress-excellent { color: #28a745; }
        .progress-good { color: #ffc107; }
        .progress-poor { color: #dc3545; }
    </style>
</head>
<body>
    <div class="container">
"#,
    );

    // Header
    html.push_str(
        r#"        <div class="header">
            <h1>📋 Localization Coverage Report</h1>
            <p>Flutter/Dart Project Localization Analysis</p>
        </div>
"#,
    );

    // Stats
    html.push_str(&format!(
        r#"        <div class="stats">
            <div class="stat">
                <div class="stat-value">{}</div>
                <div class="stat-label">Template Keys</div>
            </div>
            <div class="stat">
                <div class="stat-value">{}</div>
                <div class="stat-label">Locales</div>
            </div>
            <div class="stat">
                <div class="stat-value" class="progress-{}">{:.1}%</div>
                <div class="stat-label">Overall Coverage</div>
            </div>
            <div class="stat">
                <div class="stat-value">{}/100</div>
                <div class="stat-label">Quality Score</div>
            </div>
        </div>
"#,
        report.template_key_count,
        report.locales.len(),
        if report.overall_coverage_pct >= 95.0 {
            "excellent"
        } else if report.overall_coverage_pct >= 80.0 {
            "good"
        } else {
            "poor"
        },
        report.overall_coverage_pct,
        report.score
    ));

    // Content
    html.push_str(
        r#"        <div class="content">
"#,
    );

    // Locale Coverage Table
    html.push_str(
        r#"            <div class="section">
                <h2>Locale Coverage Matrix</h2>
                <table>
                    <thead>
                        <tr>
                            <th>Locale</th>
                            <th>Keys</th>
                            <th>Missing</th>
                            <th>Extra</th>
                            <th>Empty</th>
                            <th>Coverage</th>
                        </tr>
                    </thead>
                    <tbody>
"#,
    );

    for locale in &report.locales {
        let coverage_class = if locale.coverage_pct >= 95.0 {
            "progress-excellent"
        } else if locale.coverage_pct >= 80.0 {
            "progress-good"
        } else {
            "progress-poor"
        };

        html.push_str(&format!(
            r#"                        <tr>
                            <td><strong>{}</strong><br><small>{}</small></td>
                            <td>{}</td>
                            <td><span class="badge badge-error">{}</span></td>
                            <td><span class="badge badge-warning">{}</span></td>
                            <td><span class="badge badge-warning">{}</span></td>
                            <td>
                                <div class="coverage-bar">
                                    <div class="coverage-fill" style="width: {:.1}%"></div>
                                </div>
                                <span class="{}">{:.1}%</span>
                            </td>
                        </tr>
"#,
            locale.locale,
            locale.file.display(),
            locale.total_keys,
            locale.missing_keys.len(),
            locale.extra_keys.len(),
            locale.empty_values.len(),
            locale.coverage_pct,
            coverage_class,
            locale.coverage_pct
        ));
    }

    html.push_str(
        r#"                    </tbody>
                </table>
            </div>
"#,
    );

    // Issues
    if !report.issues.is_empty() {
        html.push_str(
            r#"            <div class="section">
                <h2>Issues</h2>
"#,
        );

        let mut by_category: std::collections::BTreeMap<&str, Vec<_>> =
            std::collections::BTreeMap::new();
        for issue in &report.issues {
            by_category
                .entry(issue.category.as_str())
                .or_insert_with(Vec::new)
                .push(issue);
        }

        for (category, issues) in by_category {
            let badge_class = if category == "Missing" || category == "Placeholder" {
                "badge-error"
            } else if category == "Extra" || category == "Empty" {
                "badge-warning"
            } else {
                "badge-info"
            };

            html.push_str(&format!(
                r#"                <div style="margin-bottom: 30px;">
                    <h3>{} <span class="badge {}">{} {}</span></h3>
                    <div class="issue-list">
"#,
                category,
                badge_class,
                issues.len(),
                if issues.len() == 1 { "issue" } else { "issues" }
            ));

            for issue in issues.iter().take(10) {
                html.push_str(&format!(
                    r#"                        <div class="issue-item">
                            <div class="issue-key">{} [{}]</div>
                            <div class="issue-detail">{}</div>
                            <div class="issue-suggestion">💡 {}</div>
                        </div>
"#,
                    issue.key, issue.locale, issue.detail, issue.suggestion
                ));
            }

            if issues.len() > 10 {
                html.push_str(&format!(
                    r#"                        <div style="text-align: center; padding: 10px; color: #999;">
                            ... and {} more issues
                        </div>
"#,
                    issues.len() - 10
                ));
            }

            html.push_str(
                r#"                    </div>
                </div>
"#,
            );
        }

        html.push_str(
            r#"            </div>
"#,
        );
    }

    // Unused keys
    if !report.unused_keys.is_empty() {
        html.push_str(&format!(
            r#"            <div class="section">
                <h2>Unused Keys ({} total)</h2>
                <div class="issue-list">
"#,
            report.unused_keys.len()
        ));

        for key in report.unused_keys.iter().take(20) {
            html.push_str(&format!(
                r#"                    <div class="issue-item" style="border-left-color: #999;">
                        <div class="issue-key">{}</div>
                        <div class="issue-detail">Defined but never referenced in code</div>
                    </div>
"#,
                key
            ));
        }

        if report.unused_keys.len() > 20 {
            html.push_str(&format!(
                r#"                    <div style="text-align: center; padding: 10px; color: #999;">
                        ... and {} more unused keys
                    </div>
"#,
                report.unused_keys.len() - 20
            ));
        }

        html.push_str(
            r#"                </div>
            </div>
"#,
        );
    }

    html.push_str(
        r#"        </div>
        <div class="footer">
            <p>Generated by Falcon - Flutter/Dart Static Analysis CLI</p>
        </div>
    </div>
</body>
</html>
"#,
    );

    html
}

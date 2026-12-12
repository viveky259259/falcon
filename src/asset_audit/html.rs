use super::*;

/// Generate an HTML report for the asset audit
pub fn write_asset_html_report(report: &AssetAuditReport, output_path: &Path) -> Result<()> {
    let html = generate_html_report(report);
    fs::write(output_path, html)?;
    Ok(())
}

/// Generate HTML report content
pub(super) fn generate_html_report(report: &AssetAuditReport) -> String {
    let health_score = report.score;
    let score_color = if health_score >= 90 {
        "#10b981"
    } else if health_score >= 70 {
        "#f59e0b"
    } else {
        "#ef4444"
    };

    let mut issues_by_category: HashMap<String, Vec<&AssetIssue>> = HashMap::new();
    for issue in &report.issues {
        issues_by_category
            .entry(issue.category.clone())
            .or_default()
            .push(issue);
    }

    let error_count = report
        .issues
        .iter()
        .filter(|i| i.severity == AssetSeverity::Error)
        .count();
    let warning_count = report
        .issues
        .iter()
        .filter(|i| i.severity == AssetSeverity::Warning)
        .count();
    let info_count = report
        .issues
        .iter()
        .filter(|i| i.severity == AssetSeverity::Info)
        .count();

    let issues_html = if report.issues.is_empty() {
        "<div style='text-align: center; padding: 40px; color: #10b981;'><p style='font-size: 18px;'>✓ All assets are optimized!</p></div>".to_string()
    } else {
        let mut html = String::new();
        for (category, mut issues) in issues_by_category {
            issues.sort_by_key(|i| std::cmp::Reverse(i.savings_bytes));
            let total_savings: u64 = issues.iter().map(|i| i.savings_bytes).sum();

            html.push_str(&format!(
                "<div style='margin-bottom: 24px;'>\
                <h3 style='margin: 0 0 16px 0; color: #e4e4ef; font-size: 16px;'>{} ({} issues, {} savings)</h3>\
                <table style='width: 100%; border-collapse: collapse;'>\
                <thead><tr style='border-bottom: 1px solid #2a2a3a;'>\
                <th style='text-align: left; padding: 12px; color: #8888a0;'>File</th>\
                <th style='text-align: left; padding: 12px; color: #8888a0;'>Severity</th>\
                <th style='text-align: left; padding: 12px; color: #8888a0;'>Detail</th>\
                <th style='text-align: right; padding: 12px; color: #8888a0;'>Savings</th>\
                </tr></thead><tbody>",
                category, issues.len(), format_bytes(total_savings)
            ));

            for (idx, issue) in issues.iter().enumerate() {
                let severity_badge = match issue.severity {
                    AssetSeverity::Error => "<span style='background: #fee2e2; color: #991b1b; padding: 4px 8px; border-radius: 4px; font-size: 12px;'>Error</span>",
                    AssetSeverity::Warning => "<span style='background: #fef3c7; color: #92400e; padding: 4px 8px; border-radius: 4px; font-size: 12px;'>Warning</span>",
                    AssetSeverity::Info => "<span style='background: #dbeafe; color: #1e40af; padding: 4px 8px; border-radius: 4px; font-size: 12px;'>Info</span>",
                };

                let bg = if idx % 2 == 0 {
                    "rgba(255, 255, 255, .02)"
                } else {
                    "transparent"
                };

                html.push_str(&format!(
                    "<tr style='background: {}; border-bottom: 1px solid #2a2a3a;'>\
                    <td style='padding: 12px; color: #e4e4ef; font-family: monospace; font-size: 12px;'>{}</td>\
                    <td style='padding: 12px;'>{}</td>\
                    <td style='padding: 12px; color: #8888a0;'>{}</td>\
                    <td style='padding: 12px; text-align: right; color: #e4e4ef;'>{}</td>\
                    </tr>",
                    bg,
                    issue.file.display(),
                    severity_badge,
                    issue.suggestion,
                    format_bytes(issue.savings_bytes)
                ));
            }

            html.push_str("</tbody></table></div>");
        }
        html
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>Falcon Asset Audit Report</title>
    <style>
        * {{
            margin: 0;
            padding: 0;
            box-sizing: border-box;
        }}

        body {{
            font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', 'Roboto', 'Oxygen', 'Ubuntu', 'Cantarell', 'Fira Sans', 'Droid Sans', 'Helvetica Neue', sans-serif;
            background: #0f0f14;
            color: #e4e4ef;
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
            border-bottom: 1px solid #2a2a3a;
            padding-bottom: 40px;
        }}

        .header h1 {{
            font-size: 36px;
            margin-bottom: 8px;
            background: linear-gradient(135deg, #6366f1, #818cf8);
            -webkit-background-clip: text;
            -webkit-text-fill-color: transparent;
            background-clip: text;
        }}

        .header p {{
            color: #8888a0;
            font-size: 16px;
        }}

        .summary-grid {{
            display: grid;
            grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
            gap: 16px;
            margin-bottom: 40px;
        }}

        .summary-card {{
            background: #1a1a24;
            border: 1px solid #2a2a3a;
            border-radius: 8px;
            padding: 20px;
            text-align: center;
        }}

        .summary-card .label {{
            color: #8888a0;
            font-size: 12px;
            text-transform: uppercase;
            letter-spacing: 1px;
            margin-bottom: 8px;
        }}

        .summary-card .value {{
            font-size: 28px;
            font-weight: 700;
            color: #e4e4ef;
        }}

        .score-card {{
            background: linear-gradient(135deg, rgba({}, 0.1), rgba({}, 0.05));
            border: 2px solid {};
            text-align: center;
        }}

        .score-card .value {{
            color: {};
        }}

        .issues-section {{
            margin-top: 40px;
        }}

        .issues-section h2 {{
            font-size: 20px;
            margin-bottom: 24px;
            color: #e4e4ef;
        }}

        table {{
            width: 100%;
            border-collapse: collapse;
        }}

        th {{
            background: #16161e;
            padding: 12px;
            text-align: left;
            color: #8888a0;
            font-size: 12px;
            font-weight: 600;
            text-transform: uppercase;
            letter-spacing: 0.5px;
            border-bottom: 2px solid #2a2a3a;
        }}

        td {{
            padding: 12px;
            border-bottom: 1px solid #2a2a3a;
        }}

        tr:hover {{
            background: rgba(99, 102, 241, 0.04);
        }}

        .severity-error {{
            background: #fee2e2;
            color: #991b1b;
            padding: 4px 8px;
            border-radius: 4px;
            font-size: 12px;
            font-weight: 600;
        }}

        .severity-warning {{
            background: #fef3c7;
            color: #92400e;
            padding: 4px 8px;
            border-radius: 4px;
            font-size: 12px;
            font-weight: 600;
        }}

        .severity-info {{
            background: #dbeafe;
            color: #1e40af;
            padding: 4px 8px;
            border-radius: 4px;
            font-size: 12px;
            font-weight: 600;
        }}

        .file-path {{
            font-family: 'Fira Code', 'JetBrains Mono', monospace;
            font-size: 12px;
            color: #818cf8;
            word-break: break-all;
        }}

        .footer {{
            text-align: center;
            margin-top: 40px;
            padding-top: 20px;
            border-top: 1px solid #2a2a3a;
            color: #5c5c72;
            font-size: 12px;
        }}
    </style>
</head>
<body>
    <div class="container">
        <div class="header">
            <h1>Asset Audit Report</h1>
            <p>Comprehensive analysis of your Flutter project's assets</p>
        </div>

        <div class="summary-grid">
            <div class="summary-card">
                <div class="label">Total Assets</div>
                <div class="value">{}</div>
            </div>
            <div class="summary-card">
                <div class="label">Total Size</div>
                <div class="value">{}</div>
            </div>
            <div class="summary-card">
                <div class="label">Issues Found</div>
                <div class="value">{}</div>
            </div>
            <div class="summary-card">
                <div class="label">Potential Savings</div>
                <div class="value">{}</div>
            </div>
            <div class="summary-card score-card" style="grid-column: 1 / -1;">
                <div class="label">Health Score</div>
                <div class="value">{}/100</div>
            </div>
        </div>

        <div style="display: grid; grid-template-columns: repeat(3, 1fr); gap: 16px; margin-bottom: 40px;">
            <div class="summary-card">
                <div class="label">Errors</div>
                <div class="value" style="color: #ef4444;">{}</div>
            </div>
            <div class="summary-card">
                <div class="label">Warnings</div>
                <div class="value" style="color: #f59e0b;">{}</div>
            </div>
            <div class="summary-card">
                <div class="label">Info</div>
                <div class="value" style="color: #6366f1;">{}</div>
            </div>
        </div>

        <div class="issues-section">
            <h2>Asset Issues</h2>
            {}
        </div>

        <div class="footer">
            <p>Generated by Falcon Asset Audit — v1.0</p>
        </div>
    </div>
</body>
</html>"#,
        extract_rgb(score_color),
        extract_rgb(score_color),
        score_color,
        score_color,
        report.total_assets,
        format_bytes(report.total_size_bytes),
        report.issues.len(),
        format_bytes(report.potential_savings_bytes),
        report.score,
        error_count,
        warning_count,
        info_count,
        issues_html
    )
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
        "99, 102, 241".to_string()
    }
}

//! Console and HTML reports for golden test generation.

use super::*;

/// Prints the golden test generation report to stdout with colors
pub fn print_golden_report(report: &GoldenGenReport) {
    println!(
        "\n{}",
        "=== Golden Test Generation Report ===".bright_cyan().bold()
    );
    println!(
        "  {} widgets discovered",
        report.widgets_found.to_string().bright_green()
    );
    println!(
        "  {} widgets already tested",
        report.widgets_already_tested.to_string().bright_yellow()
    );
    println!(
        "  {} test files generated",
        report.files_generated.to_string().bright_green()
    );

    if !report.generated.is_empty() {
        println!("\n{}:", "Generated Tests".bright_cyan());
        for test in &report.generated {
            println!("  ✓ {} -> {}", test.widget_name, test.test_file.display());
        }
    }

    if !report.skipped.is_empty() {
        println!("\n{}:", "Skipped".bright_yellow());
        for skip in &report.skipped {
            println!("  ⊘ {}", skip);
        }
    }
}

/// Writes an HTML report of the golden test generation
pub fn write_golden_html_report(report: &GoldenGenReport, path: &Path) -> Result<()> {
    let html = format!(
        r#"<!DOCTYPE html>
<html>
<head>
    <title>Golden Test Generation Report</title>
    <style>
        body {{ font-family: Arial, sans-serif; margin: 20px; background: #f5f5f5; }}
        .container {{ max-width: 900px; margin: 0 auto; background: white; padding: 20px; border-radius: 8px; }}
        h1 {{ color: #333; border-bottom: 2px solid #0066cc; padding-bottom: 10px; }}
        .stats {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 15px; margin: 20px 0; }}
        .stat {{ background: #f0f0f0; padding: 15px; border-left: 4px solid #0066cc; border-radius: 4px; }}
        .stat-value {{ font-size: 24px; font-weight: bold; color: #0066cc; }}
        .stat-label {{ font-size: 14px; color: #666; margin-top: 5px; }}
        .generated, .skipped {{ margin: 20px 0; }}
        table {{ width: 100%; border-collapse: collapse; margin: 10px 0; }}
        th {{ background: #0066cc; color: white; padding: 10px; text-align: left; }}
        td {{ padding: 10px; border-bottom: 1px solid #eee; }}
        tr:hover {{ background: #f9f9f9; }}
        .status-generated {{ color: #28a745; font-weight: bold; }}
        .status-skipped {{ color: #ffc107; font-weight: bold; }}
    </style>
</head>
<body>
    <div class="container">
        <h1>Golden Test Generation Report</h1>

        <div class="stats">
            <div class="stat">
                <div class="stat-value">{}</div>
                <div class="stat-label">Widgets Discovered</div>
            </div>
            <div class="stat">
                <div class="stat-value">{}</div>
                <div class="stat-label">Already Tested</div>
            </div>
            <div class="stat">
                <div class="stat-value">{}</div>
                <div class="stat-label">Tests Generated</div>
            </div>
        </div>

        <div class="generated">
            <h2>Generated Tests</h2>
            <table>
                <thead>
                    <tr>
                        <th>Widget Name</th>
                        <th>Source File</th>
                        <th>Test File</th>
                        <th>Parameters</th>
                    </tr>
                </thead>
                <tbody>
                    {}
                </tbody>
            </table>
        </div>

        <div class="skipped">
            <h2>Skipped</h2>
            <table>
                <thead>
                    <tr>
                        <th>Reason</th>
                    </tr>
                </thead>
                <tbody>
                    {}
                </tbody>
            </table>
        </div>
    </div>
</body>
</html>"#,
        report.widgets_found,
        report.widgets_already_tested,
        report.files_generated,
        report
            .generated
            .iter()
            .map(|test| {
                let params = test
                    .constructor_params
                    .iter()
                    .map(|p| format!("{}: {}", p.name, p.type_name))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    test.widget_name,
                    test.source_file.display(),
                    test.test_file.display(),
                    params
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        report
            .skipped
            .iter()
            .map(|skip| format!("<tr><td>{}</td></tr>", skip))
            .collect::<Vec<_>>()
            .join("\n")
    );

    fs::write(path, html)?;
    Ok(())
}

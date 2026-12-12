use super::*;

pub fn print_deeplink_report(report: &DeeplinkReport) {
    println!("\n{}", "=== Deep Link Validator Report ===".bold());

    println!("\n{}", "Detected Schemes".bold().underline());
    if !report.android_schemes.is_empty() {
        println!(
            "  {}: {}",
            "Android".cyan(),
            report.android_schemes.join(", ")
        );
    } else {
        println!("  {}: {}", "Android".cyan(), "none detected".dimmed());
    }

    if !report.ios_schemes.is_empty() {
        println!("  {}: {}", "iOS".cyan(), report.ios_schemes.join(", "));
    } else {
        println!("  {}: {}", "iOS".cyan(), "none detected".dimmed());
    }

    println!("\n{}", "Detected Routes".bold().underline());
    if !report.flutter_routes.is_empty() {
        println!(
            "  {}: {} routes",
            "Flutter".cyan(),
            report.flutter_routes.len()
        );
        for route in &report.flutter_routes {
            println!("    - {}", route.dimmed());
        }
    } else {
        println!("  {}: {}", "Flutter".cyan(), "none detected".dimmed());
    }

    if !report.issues.is_empty() {
        println!("\n{}", "Issues Found".bold().underline());
        for issue in &report.issues {
            let severity_str = match issue.severity {
                DeeplinkSeverity::Error => issue.severity.to_string().red().to_string(),
                DeeplinkSeverity::Warning => issue.severity.to_string().yellow().to_string(),
                DeeplinkSeverity::Info => issue.severity.to_string().blue().to_string(),
            };

            println!(
                "  {} [{}] {}",
                severity_str,
                issue.platform.cyan(),
                issue.category.bold()
            );
            println!("    Detail: {}", issue.detail);
            println!("    File: {}", issue.file.display());
            println!("    Suggestion: {}", issue.suggestion.italic());
        }
    } else {
        println!("\n{}", "No issues found!".green().bold());
    }

    println!(
        "\n{}: {}/100",
        "Deep Link Score".bold(),
        report.score.to_string().cyan()
    );
    println!();
}

pub fn write_deeplink_html_report(report: &DeeplinkReport, path: &Path) -> Result<()> {
    let mut html = String::new();

    html.push_str("<!DOCTYPE html>\n");
    html.push_str("<html>\n");
    html.push_str("<head>\n");
    html.push_str("  <title>Deep Link Validator Report</title>\n");
    html.push_str("  <style>\n");
    html.push_str(
        "    body { font-family: Arial, sans-serif; margin: 20px; background: #f5f5f5; }\n",
    );
    html.push_str("    .container { max-width: 1000px; margin: 0 auto; background: white; padding: 20px; border-radius: 8px; box-shadow: 0 2px 4px rgba(0,0,0,0.1); }\n");
    html.push_str(
        "    h1 { color: #333; border-bottom: 3px solid #007acc; padding-bottom: 10px; }\n",
    );
    html.push_str("    h2 { color: #007acc; margin-top: 30px; }\n");
    html.push_str("    .score { font-size: 48px; font-weight: bold; color: #007acc; }\n");
    html.push_str("    .score-high { color: #4caf50; }\n");
    html.push_str("    .score-medium { color: #ff9800; }\n");
    html.push_str("    .score-low { color: #f44336; }\n");
    html.push_str("    .schemes { display: flex; gap: 20px; margin: 20px 0; }\n");
    html.push_str(
        "    .scheme-box { border: 1px solid #ddd; padding: 15px; border-radius: 4px; }\n",
    );
    html.push_str("    .scheme-box h3 { margin: 0 0 10px 0; color: #007acc; }\n");
    html.push_str("    .scheme-list { list-style: none; padding: 0; margin: 0; }\n");
    html.push_str("    .scheme-list li { padding: 5px 0; }\n");
    html.push_str("    .issue { border-left: 4px solid; padding: 15px; margin: 10px 0; border-radius: 4px; }\n");
    html.push_str("    .issue-error { border-left-color: #f44336; background: #ffebee; }\n");
    html.push_str("    .issue-warning { border-left-color: #ff9800; background: #fff3e0; }\n");
    html.push_str("    .issue-info { border-left-color: #2196f3; background: #e3f2fd; }\n");
    html.push_str(
        "    .issue-title { font-weight: bold; font-size: 1.1em; margin-bottom: 5px; }\n",
    );
    html.push_str("    .issue-detail { margin: 5px 0; color: #666; }\n");
    html.push_str("    .issue-suggestion { margin: 10px 0; padding: 10px; background: rgba(0,0,0,0.05); border-radius: 4px; font-style: italic; }\n");
    html.push_str("    .routes { margin: 20px 0; }\n");
    html.push_str("    .route-list { list-style: none; padding: 0; margin: 10px 0; }\n");
    html.push_str("    .route-list li { padding: 8px; background: #f9f9f9; margin: 5px 0; border-left: 3px solid #007acc; padding-left: 12px; }\n");
    html.push_str("  </style>\n");
    html.push_str("</head>\n");
    html.push_str("<body>\n");
    html.push_str("  <div class=\"container\">\n");
    html.push_str("    <h1>Deep Link Validator Report</h1>\n");

    // Score
    let score_class = if report.score >= 80 {
        "score-high"
    } else if report.score >= 60 {
        "score-medium"
    } else {
        "score-low"
    };
    html.push_str(&format!(
        "    <p><span class=\"score {}\">Score: {}/100</span></p>\n",
        score_class, report.score
    ));

    // Schemes
    html.push_str("    <h2>Detected Schemes</h2>\n");
    html.push_str("    <div class=\"schemes\">\n");
    html.push_str("      <div class=\"scheme-box\">\n");
    html.push_str("        <h3>Android</h3>\n");
    if !report.android_schemes.is_empty() {
        html.push_str("        <ul class=\"scheme-list\">\n");
        for scheme in &report.android_schemes {
            html.push_str(&format!("          <li>{}</li>\n", scheme));
        }
        html.push_str("        </ul>\n");
    } else {
        html.push_str("        <p><em>None detected</em></p>\n");
    }
    html.push_str("      </div>\n");

    html.push_str("      <div class=\"scheme-box\">\n");
    html.push_str("        <h3>iOS</h3>\n");
    if !report.ios_schemes.is_empty() {
        html.push_str("        <ul class=\"scheme-list\">\n");
        for scheme in &report.ios_schemes {
            html.push_str(&format!("          <li>{}</li>\n", scheme));
        }
        html.push_str("        </ul>\n");
    } else {
        html.push_str("        <p><em>None detected</em></p>\n");
    }
    html.push_str("      </div>\n");
    html.push_str("    </div>\n");

    // Routes
    if !report.flutter_routes.is_empty() {
        html.push_str("    <h2>Detected Flutter Routes</h2>\n");
        html.push_str("    <ul class=\"route-list\">\n");
        for route in &report.flutter_routes {
            html.push_str(&format!("      <li>{}</li>\n", route));
        }
        html.push_str("    </ul>\n");
    }

    // Issues
    if !report.issues.is_empty() {
        html.push_str("    <h2>Issues Found</h2>\n");
        for issue in &report.issues {
            let issue_class = match issue.severity {
                DeeplinkSeverity::Error => "issue-error",
                DeeplinkSeverity::Warning => "issue-warning",
                DeeplinkSeverity::Info => "issue-info",
            };
            html.push_str(&format!("    <div class=\"issue {}\">\n", issue_class));
            html.push_str(&format!(
                "      <div class=\"issue-title\">[{}] {}</div>\n",
                issue.severity, issue.platform
            ));
            html.push_str(&format!(
                "      <div class=\"issue-detail\"><strong>Category:</strong> {}</div>\n",
                issue.category
            ));
            html.push_str(&format!(
                "      <div class=\"issue-detail\"><strong>Detail:</strong> {}</div>\n",
                issue.detail
            ));
            if !issue.file.as_os_str().is_empty() {
                html.push_str(&format!(
                    "      <div class=\"issue-detail\"><strong>File:</strong> {}</div>\n",
                    issue.file.display()
                ));
            }
            html.push_str(&format!(
                "      <div class=\"issue-suggestion\"><strong>Suggestion:</strong> {}</div>\n",
                issue.suggestion
            ));
            html.push_str("    </div>\n");
        }
    } else {
        html.push_str("    <h2 style=\"color: #4caf50;\">No Issues Found!</h2>\n");
    }

    html.push_str("  </div>\n");
    html.push_str("</body>\n");
    html.push_str("</html>\n");

    std::fs::write(path, html)?;
    Ok(())
}

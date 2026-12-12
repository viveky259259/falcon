use super::*;

/// Format a value with color based on score
pub(super) fn format_score_colored(score: u32) -> String {
    if score >= 85 {
        format!("{}", score.to_string().green().bold())
    } else if score >= 70 {
        format!("{}", score.to_string().yellow().bold())
    } else {
        format!("{}", score.to_string().red().bold())
    }
}

/// Format percentage for display
pub(super) fn format_percentage(ratio: f64) -> String {
    let percent = (ratio * 100.0) as u32;
    if percent >= 80 {
        format!("{:>3}%", percent).green().to_string()
    } else if percent >= 60 {
        format!("{:>3}%", percent).yellow().to_string()
    } else {
        format!("{:>3}%", percent).red().to_string()
    }
}

/// Print a formatted theme report to stdout
pub fn print_theme_report(report: &ThemeAuditReport) {
    println!(
        "\n{}",
        "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━".bold()
    );
    println!("{}", "  FALCON THEME AUDIT REPORT".bold().cyan());
    println!(
        "{}",
        "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━".bold()
    );

    // Summary section
    println!("\n{}", "SUMMARY".bold().underline());
    println!(
        "  Files Scanned:       {}",
        report.total_files_scanned.to_string().cyan()
    );
    println!("  Total Issues:        {}", report.issues.len());

    println!(
        "  Theme Score:         {}",
        format_score_colored(report.score)
    );

    // Details section
    println!("\n{}", "THEME USAGE BREAKDOWN".bold().underline());
    println!(
        "  Theme References:    {} ({})",
        report.summary.theme_references.to_string().cyan(),
        format_percentage(report.summary.consistency_ratio)
    );
    println!(
        "  Hardcoded Colors:    {}",
        report.summary.hardcoded_colors.to_string().yellow()
    );
    println!(
        "  Hardcoded Font Sizes: {}",
        report.summary.hardcoded_fonts.to_string().yellow()
    );
    println!(
        "  Hardcoded Padding:   {}",
        report.summary.hardcoded_padding.to_string().yellow()
    );

    // Dark theme section
    println!("\n{}", "DARK MODE SUPPORT".bold().underline());
    let dark_theme_status = if report.summary.has_dark_theme {
        "✓ Configured".green()
    } else {
        "✗ Missing".red()
    };
    println!("  Status:              {}", dark_theme_status);

    // Issues section
    if !report.issues.is_empty() {
        println!("\n{}", "DETECTED ISSUES".bold().underline());

        let mut errors = 0;
        let mut warnings = 0;
        let mut infos = 0;

        for issue in &report.issues {
            match issue.severity {
                ThemeSeverity::Error => errors += 1,
                ThemeSeverity::Warning => warnings += 1,
                ThemeSeverity::Info => infos += 1,
            }
        }

        println!("  {} Errors  {} Warnings  {} Info", errors, warnings, infos);
        println!();

        // Group issues by category
        let mut categories: BTreeMap<String, Vec<&ThemeIssue>> = BTreeMap::new();
        for issue in &report.issues {
            categories
                .entry(issue.category.clone())
                .or_default()
                .push(issue);
        }

        for (category, issues) in categories {
            println!("  {} ({})", category.bold(), issues.len());
            for issue in issues.iter().take(5) {
                let severity_str = match issue.severity {
                    ThemeSeverity::Error => "error".red(),
                    ThemeSeverity::Warning => "warning".yellow(),
                    ThemeSeverity::Info => "info".blue(),
                };
                println!(
                    "    {} {} at {}:{}",
                    issue.severity.symbol(),
                    severity_str,
                    issue.file.display(),
                    issue.line
                );
                println!("       → {}", issue.suggestion);
            }
            if issues.len() > 5 {
                println!("    ... and {} more", issues.len() - 5);
            }
            println!();
        }
    } else {
        println!("\n{}", "✓ No issues detected!".green().bold());
    }

    println!(
        "{}",
        "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━".bold()
    );
}

use super::*;

/// Print a beautiful localization coverage report to stdout
pub fn print_l10n_report(report: &L10nCoverageReport) {
    println!();
    println!("{}", "📋 LOCALIZATION COVERAGE REPORT".bright_cyan().bold());
    println!("{}", "=".repeat(60).cyan());

    // Header information
    println!(
        "Template Locale: {} | Keys: {}",
        report.template_locale.cyan(),
        report.template_key_count.to_string().yellow()
    );
    println!(
        "{}",
        format!(
            "Overall Coverage: {:.1}% | Score: {}/100",
            report.overall_coverage_pct, report.score
        )
        .bright_white()
    );
    println!();

    // Locale coverage matrix
    println!("{}", "LOCALE COVERAGE MATRIX".bright_cyan().bold());
    println!("{}", "-".repeat(60).cyan());

    // Header row
    print!("{:<12}", "Locale");
    print!("{:>10}", "Keys");
    print!("{:>10}", "Missing");
    print!("{:>10}", "Extra");
    print!("{:>10}", "Coverage");
    println!();
    println!("{}", "-".repeat(60).cyan());

    for locale in &report.locales {
        let coverage_str = format!("{:.1}%", locale.coverage_pct);
        let coverage_color = if locale.coverage_pct >= 95.0 {
            coverage_str.bright_green()
        } else if locale.coverage_pct >= 80.0 {
            coverage_str.bright_yellow()
        } else {
            coverage_str.bright_red()
        };

        print!("{:<12}", locale.locale.cyan());
        print!("{:>10}", locale.total_keys.to_string().white());
        print!("{:>10}", locale.missing_keys.len().to_string().bright_red());
        print!(
            "{:>10}",
            locale.extra_keys.len().to_string().bright_yellow()
        );
        print!("{:>10}", coverage_color);
        println!();
    }

    println!();

    // Issues summary
    if !report.issues.is_empty() {
        println!("{}", "ISSUES SUMMARY".bright_cyan().bold());
        println!("{}", "-".repeat(60).cyan());

        let mut errors = 0;
        let mut warnings = 0;
        let mut infos = 0;

        for issue in &report.issues {
            match issue.severity {
                L10nSeverity::Error => errors += 1,
                L10nSeverity::Warning => warnings += 1,
                L10nSeverity::Info => infos += 1,
            }
        }

        if errors > 0 {
            println!(
                "  {} {}",
                L10nSeverity::Error.symbol().bright_red(),
                format!("{} errors", errors).bright_red()
            );
        }
        if warnings > 0 {
            println!(
                "  {} {}",
                L10nSeverity::Warning.symbol().bright_yellow(),
                format!("{} warnings", warnings).bright_yellow()
            );
        }
        if infos > 0 {
            println!(
                "  {} {}",
                L10nSeverity::Info.symbol().bright_cyan(),
                format!("{} info", infos).bright_cyan()
            );
        }
        println!();
    }

    // Top issues
    if !report.issues.is_empty() {
        println!("{}", "TOP ISSUES".bright_cyan().bold());
        println!("{}", "-".repeat(60).cyan());

        // Group by category
        let mut by_category: std::collections::BTreeMap<&str, Vec<_>> =
            std::collections::BTreeMap::new();
        for issue in &report.issues {
            by_category
                .entry(issue.category.as_str())
                .or_insert_with(Vec::new)
                .push(issue);
        }

        for (category, issues) in by_category {
            let count = issues.len();
            println!(
                "{} ({} {})",
                category.bright_magenta(),
                count,
                if count == 1 { "issue" } else { "issues" }
            );

            for issue in issues.iter().take(3) {
                println!(
                    "  {} [{}] {}: {}",
                    issue.severity.symbol(),
                    issue.locale,
                    issue.key.yellow(),
                    issue.detail
                );
                println!("    {} {}", "→".cyan(), issue.suggestion);
            }

            if count > 3 {
                println!("  {} ... and {} more", "...".dimmed(), count - 3);
            }
            println!();
        }
    }

    // Unused keys
    if !report.unused_keys.is_empty() {
        println!("{}", "UNUSED KEYS".bright_cyan().bold());
        println!("{}", "-".repeat(60).cyan());
        for key in report.unused_keys.iter().take(5) {
            println!("  {} {}", "◦".cyan(), key.yellow());
        }
        if report.unused_keys.len() > 5 {
            println!(
                "  {} ... and {} more",
                "...".dimmed(),
                report.unused_keys.len() - 5
            );
        }
        println!();
    }

    println!("{}", "=".repeat(60).cyan());
}

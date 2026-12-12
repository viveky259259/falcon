use super::*;

/// Print formatted asset report to console
pub fn print_asset_report(report: &AssetAuditReport) {
    println!();
    println!(
        "{}",
        "╔════════════════════════════════════════════════════════╗".bright_cyan()
    );
    println!(
        "{}",
        "║          FALCON Asset Audit Report                    ║".bright_cyan()
    );
    println!(
        "{}",
        "╚════════════════════════════════════════════════════════╝".bright_cyan()
    );
    println!();

    // Summary cards
    println!(
        "  📦 {} assets  │  {} total",
        report.total_assets.to_string().bold(),
        format_bytes(report.total_size_bytes).bold()
    );
    println!(
        "  💾 {} potential savings  │  {} issues found",
        format_bytes(report.potential_savings_bytes).bold(),
        report.issues.len().to_string().bold()
    );
    println!("  🎯 Health Score: {}", format_score(report.score));
    println!();

    if report.issues.is_empty() {
        println!("  {} All assets optimized!", "✓".bright_green().bold());
        println!();
        return;
    }

    // Group issues by category
    let mut by_category: std::collections::BTreeMap<String, Vec<&AssetIssue>> =
        std::collections::BTreeMap::new();
    for issue in &report.issues {
        by_category
            .entry(issue.category.clone())
            .or_default()
            .push(issue);
    }

    // Print by category
    for (category, mut cat_issues) in by_category {
        cat_issues.sort_by_key(|i| std::cmp::Reverse(i.savings_bytes));

        let total_savings: u64 = cat_issues.iter().map(|i| i.savings_bytes).sum();
        println!(
            "  {} {}",
            "──".dimmed(),
            format!(
                "{} ({} issues, {} savings)",
                category,
                cat_issues.len(),
                format_bytes(total_savings)
            )
            .bright_white()
            .bold()
        );

        for (idx, issue) in cat_issues.iter().take(3).enumerate() {
            let severity_str = match issue.severity {
                AssetSeverity::Error => issue.severity.symbol().bright_red(),
                AssetSeverity::Warning => issue.severity.symbol().bright_yellow(),
                AssetSeverity::Info => issue.severity.symbol().bright_blue(),
            };

            println!(
                "    {} {} — {}",
                severity_str,
                issue.file.display(),
                issue.detail
            );

            if idx == 2 && cat_issues.len() > 3 {
                println!(
                    "    {} {} more issues in this category",
                    "└".dimmed(),
                    (cat_issues.len() - 3).to_string().dimmed()
                );
                break;
            }
        }
        println!();
    }
}

/// Format bytes to human-readable string
pub(super) fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
    }
}

/// Format score with color
pub(super) fn format_score(score: u32) -> String {
    match score {
        90..=100 => format!("{}/100", score).bright_green().bold().to_string(),
        70..=89 => format!("{}/100", score).bright_yellow().bold().to_string(),
        _ => format!("{}/100", score).bright_red().bold().to_string(),
    }
}

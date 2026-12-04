use colored::Colorize;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

#[derive(Debug)]
pub struct CompareResult {
    pub falcon_issues: usize,
    pub falcon_time_ms: u128,
    /// `None` when `dart analyze` could not be run or produced no result.
    pub dart_analyze_issues: Option<usize>,
    pub dart_analyze_time_ms: u128,
    pub falcon_unique: Vec<String>,
    pub overlap_categories: Vec<(String, usize)>,
    pub file_count: usize,
}

/// Compare Falcon analysis with `dart analyze` on the same project.
pub fn compare_with_dart_analyze(root: &Path) -> anyhow::Result<CompareResult> {
    let config = crate::config::FalconConfig::load(root)?;

    let falcon_start = Instant::now();
    let falcon = crate::Falcon::new(config)?;
    let report = falcon.analyze(root)?;
    let falcon_time = falcon_start.elapsed();

    let falcon_issues = report.issues.len();
    let file_count = report.file_count;

    let mut rule_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for issue in &report.issues {
        *rule_counts.entry(issue.rule.clone()).or_default() += 1;
    }

    let dart_start = Instant::now();
    let dart_output = Command::new(crate::program::dart())
        .args(["analyze", "--format", "json"])
        .current_dir(root)
        .output();
    let dart_time = dart_start.elapsed();

    let dart_analyze_issues = match dart_output {
        Ok(output) => count_dart_analyze_issues(
            &String::from_utf8_lossy(&output.stdout),
            output.status.success(),
        ),
        Err(_) => None,
    };

    let falcon_unique = vec![
        "avoid-empty-catch".to_string(),
        "avoid-print-in-production".to_string(),
        "avoid-hardcoded-credentials".to_string(),
        "ensure-dispose-lifecycle".to_string(),
        "avoid-unawaited-futures".to_string(),
        "ensure-stream-subscription-cancel".to_string(),
        "prefer-specific-catch-type".to_string(),
        "avoid-excessive-widget-nesting".to_string(),
        "cognitive-complexity".to_string(),
        "widget-rebuild-detection".to_string(),
        "layer-enforcement".to_string(),
        "codebase-intelligence".to_string(),
    ];

    let mut overlap_categories: Vec<(String, usize)> = rule_counts.into_iter().collect();
    overlap_categories.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    overlap_categories.truncate(15);

    Ok(CompareResult {
        falcon_issues,
        falcon_time_ms: falcon_time.as_millis(),
        dart_analyze_issues,
        dart_analyze_time_ms: dart_time.as_millis(),
        falcon_unique,
        overlap_categories,
        file_count,
    })
}

/// Count diagnostics in `dart analyze --format json` output. A clean run may
/// print nothing; any other output that is not the JSON report means the
/// analyzer failed, so there is no count.
fn count_dart_analyze_issues(output: &str, succeeded: bool) -> Option<usize> {
    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(output.trim()) {
        if let Some(diagnostics) = parsed.get("diagnostics").and_then(|d| d.as_array()) {
            return Some(diagnostics.len());
        }
    }
    (succeeded && output.trim().is_empty()).then_some(0)
}

pub fn print_compare_result(result: &CompareResult) {
    println!();
    println!("  {} Falcon vs dart analyze", "falcon".bright_cyan().bold());
    println!();

    println!("  Codebase: {} files", result.file_count);
    println!();

    let (dart_issues, dart_time) = match result.dart_analyze_issues {
        Some(issues) => (
            issues.to_string(),
            format!("{} ms", result.dart_analyze_time_ms),
        ),
        None => ("n/a".to_string(), "n/a".to_string()),
    };
    println!("  ┌─────────────────────┬──────────────┬──────────────┐");
    println!(
        "  │                     │ {} │ {} │",
        format!("{:<12}", "Falcon").bright_cyan().bold(),
        format!("{:<12}", "dart analyze").bright_yellow().bold(),
    );
    println!("  ├─────────────────────┼──────────────┼──────────────┤");
    println!(
        "  │ Issues found        │ {:<12} │ {:<12} │",
        result.falcon_issues, dart_issues,
    );
    println!(
        "  │ Time                │ {:<12} │ {:<12} │",
        format!("{} ms", result.falcon_time_ms),
        dart_time,
    );
    println!("  └─────────────────────┴──────────────┴──────────────┘");
    println!();

    match result.dart_analyze_issues {
        None => println!(
            "  {} dart analyze could not be run (is the Dart SDK on PATH?); no comparison made.",
            "⚠".yellow()
        ),
        Some(dart_issues) => {
            let speed_ratio = if result.dart_analyze_time_ms > 0 {
                result.dart_analyze_time_ms as f64 / result.falcon_time_ms.max(1) as f64
            } else {
                1.0
            };
            if speed_ratio > 1.0 {
                println!(
                    "  {} Falcon is {:.1}x faster than dart analyze",
                    "⚡".bright_yellow(),
                    speed_ratio
                );
            }
            if result.falcon_issues > dart_issues {
                println!(
                    "  {} Falcon found {} more issues",
                    "🔍".bright_cyan(),
                    result.falcon_issues - dart_issues
                );
            }
        }
    }

    println!();
    println!("  Falcon-exclusive capabilities:");
    for cap in &result.falcon_unique {
        println!("    {} {}", "+".green(), cap.bright_white());
    }

    println!();
    println!("  Top issues by rule:");
    for (rule, count) in &result.overlap_categories {
        let bar_len = (*count as f64 / result.overlap_categories[0].1 as f64 * 20.0) as usize;
        let bar = "█".repeat(bar_len.max(1));
        println!(
            "    {:<45} {} {}",
            rule.bright_white(),
            bar.bright_cyan(),
            count
        );
    }
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dart_analyze_json_counts_diagnostics() {
        let json = r#"{"version":1,"diagnostics":[{"code":"a"},{"code":"b"}]}"#;
        assert_eq!(count_dart_analyze_issues(json, false), Some(2));
    }

    #[test]
    fn clean_dart_analyze_run_counts_zero() {
        assert_eq!(count_dart_analyze_issues("", true), Some(0));
    }

    #[test]
    fn failed_dart_analyze_has_no_count() {
        // e.g. "Could not find a command named analyze" or a crash message:
        // none of its lines are diagnostics.
        let err = "error: something went wrong\nwarning: retrying\n";
        assert_eq!(count_dart_analyze_issues(err, false), None);
        assert_eq!(count_dart_analyze_issues("", false), None);
    }
}

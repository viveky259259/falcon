//! Terminal rendering of a snapshot comparison.

use super::{is_negligible, ComparisonResult};
use colored::Colorize;

pub fn print_comparison(result: &ComparisonResult) {
    let r1 = &result.run1;
    let r2 = &result.run2;
    let d = &result.deltas;

    println!();
    println!(
        "  🦅 {} {}",
        "falcon".bright_blue().bold(),
        "Report Comparison".bold()
    );
    println!();
    println!(
        "  🏷  {} {} (🌿 {})",
        "Run 1:".dimmed(),
        r1.timestamp,
        r1.branch.as_deref().unwrap_or("—").bright_cyan()
    );
    println!(
        "  🏷  {} {} (🌿 {})",
        "Run 2:".dimmed(),
        r2.timestamp,
        r2.branch.as_deref().unwrap_or("—").bright_cyan()
    );
    println!();

    let health_icon = if d.health.diff() > 0.5 {
        "📈"
    } else if d.health.diff() < -0.5 {
        "📉"
    } else {
        "📊"
    };
    println!("  {} {}", health_icon, "── Overview ──".dimmed());
    print_delta_row(
        "💚 Health Score",
        &format!("{:.0}", d.health.before),
        &format!("{:.0}", d.health.after),
        d.health.diff(),
        true,
    );
    print_delta_row(
        "📁 Files",
        &d.files.before.to_string(),
        &d.files.after.to_string(),
        d.files.diff() as f64,
        false,
    );
    print_delta_row(
        "📝 Lines",
        &d.lines.before.to_string(),
        &d.lines.after.to_string(),
        d.lines.diff() as f64,
        false,
    );
    print_delta_row(
        "⚡ Total Issues",
        &d.total_issues.before.to_string(),
        &d.total_issues.after.to_string(),
        d.total_issues.diff() as f64,
        false,
    );
    println!();

    println!("  🔍 {}", "── Issues ──".dimmed());
    print_delta_row(
        "🔴 Errors",
        &d.errors.before.to_string(),
        &d.errors.after.to_string(),
        d.errors.diff() as f64,
        false,
    );
    print_delta_row(
        "🟡 Warnings",
        &d.warnings.before.to_string(),
        &d.warnings.after.to_string(),
        d.warnings.diff() as f64,
        false,
    );
    print_delta_row(
        "🔵 Info",
        &d.info.before.to_string(),
        &d.info.after.to_string(),
        d.info.diff() as f64,
        false,
    );
    println!();

    println!("  📐 {}", "── Metrics ──".dimmed());
    print_delta_row(
        "🔄 Avg CC",
        &format!("{:.1}", d.avg_cc.before),
        &format!("{:.1}", d.avg_cc.after),
        d.avg_cc.diff(),
        false,
    );
    print_delta_row(
        "🔺 Max CC",
        &d.max_cc.before.to_string(),
        &d.max_cc.after.to_string(),
        d.max_cc.diff() as f64,
        false,
    );
    print_delta_row(
        "🛡  Avg MI",
        &format!("{:.1}", d.avg_mi.before),
        &format!("{:.1}", d.avg_mi.after),
        d.avg_mi.diff(),
        true,
    );
    print_delta_row(
        "🏗  God Files",
        &d.god_files.before.to_string(),
        &d.god_files.after.to_string(),
        d.god_files.diff() as f64,
        false,
    );
    println!();

    if !d.rules_changed.is_empty() {
        println!("  📋 {}", "── Rule Changes (top 10) ──".dimmed());
        for (rule, delta) in d.rules_changed.iter().take(10) {
            let (icon, arrow) = if *delta > 0 {
                ("⬆ ", format!("+{}", delta).red().to_string())
            } else {
                ("⬇ ", format!("{}", delta).green().to_string())
            };
            println!("    {} {} {}", icon, arrow, rule.dimmed());
        }
        println!();
    }

    if !d.rules_added.is_empty() {
        println!("  🆕 {} new rule(s) detected", d.rules_added.len());
    }
    if !d.rules_removed.is_empty() {
        println!("  ✅ {} rule(s) resolved", d.rules_removed.len());
    }
    println!();
}

fn print_delta_row(label: &str, before: &str, after: &str, diff: f64, higher_is_better: bool) {
    let negligible = is_negligible(diff);

    let arrow = if negligible {
        "─".dimmed().to_string()
    } else if diff > 0.0 {
        if higher_is_better {
            "▲".green().to_string()
        } else {
            "▲".red().to_string()
        }
    } else {
        if higher_is_better {
            "▼".red().to_string()
        } else {
            "▼".green().to_string()
        }
    };

    let diff_str = if negligible {
        "0".dimmed().to_string()
    } else if diff > 0.0 {
        let s = format!("+{:.0}", diff);
        if higher_is_better {
            s.green().to_string()
        } else {
            s.red().to_string()
        }
    } else {
        let s = format!("{:.0}", diff);
        if higher_is_better {
            s.red().to_string()
        } else {
            s.green().to_string()
        }
    };

    println!(
        "    {:<18} {:>8} → {:<8}  {} {}",
        label,
        before.dimmed(),
        after,
        arrow,
        diff_str
    );
}

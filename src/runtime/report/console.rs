//! Console (CLI) output for the runtime report.

use super::{RuntimeReport, RuntimeSeverity};
use crate::runtime::diagnostics::NetworkSummary;
use crate::runtime::network_capture::{format_bytes, DART_ONLY_NOTE};
use colored::Colorize;

/// The network section's lines, without the Dart-only note. A measured run
/// always shows its request, failure and socket counts, even when they are 0.
pub(crate) fn network_lines(net: &NetworkSummary) -> Vec<String> {
    if !net.measured {
        let reason = net
            .not_measured_reason
            .as_deref()
            .unwrap_or("HTTP profiling was not enabled for this run.");
        return vec![format!("Not measured: {reason}")];
    }
    let sockets = match net.socket_count {
        Some(count) => count.to_string(),
        None => "n/a (socket profiling unavailable)".to_string(),
    };
    let mut lines = vec![format!(
        "Requests: {} total │ {} failed │ Sockets: {}",
        net.total_requests, net.failed_requests, sockets
    )];
    if net.total_requests > 0 {
        lines.push(format!(
            "Latency: {:.0} ms avg │ {:.1} ms max",
            net.avg_latency_ms, net.max_latency_ms
        ));
        lines.push(format!(
            "Received: {}",
            format_bytes(net.total_bytes_received)
        ));
    }
    if net.profile_read_failures > 0 {
        let reads = net.profile_reads_ok + net.profile_read_failures;
        lines.push(format!(
            "{} of {} HTTP profile reads failed; counts are from the last successful read",
            net.profile_read_failures, reads
        ));
    }
    lines
}

/// Print the full runtime report to stdout.
pub fn print_report(report: &RuntimeReport) {
    println!();

    // ── Overall score ────────────────────────────────────────────────
    let score_color = match report.overall_score {
        90..=100 => "green",
        70..=89 => "yellow",
        _ => "red",
    };
    println!(
        "  {} {} {}",
        "Runtime Health Score:".bold(),
        format!("{}/100 (Grade: {})", report.overall_score, report.grade)
            .color(score_color)
            .bold(),
        score_bar(report.overall_score)
    );
    println!();

    // ── Dimension breakdown ──────────────────────────────────────────
    print_dimension("Memory", report.scores.memory);
    print_measured_dimension("Rendering", report.scores.rendering);
    print_measured_dimension("Network", report.scores.network);
    print_dimension("CPU", report.scores.cpu);
    print_dimension("Stability", report.scores.stability);
    println!();

    // ── Memory summary ───────────────────────────────────────────────
    println!("{}", "  ── Memory ──".bright_blue().bold());
    println!(
        "    Heap: {:.1} MB avg │ {:.1} MB peak │ Growth: {:.1} MB {}",
        report.memory.avg_heap_mb,
        report.memory.max_heap_mb,
        report.memory.heap_growth_mb,
        if report.memory.monotonic_growth {
            "⚠ monotonic".bright_red().to_string()
        } else {
            "✓".green().to_string()
        }
    );
    if report.memory.peak_external_mb > 0.1 {
        println!(
            "    External: {:.1} MB peak",
            report.memory.peak_external_mb
        );
    }
    println!();

    // ── Rendering summary ────────────────────────────────────────────
    println!("{}", "  ── Rendering ──".bright_blue().bold());
    if report.scores.rendering.is_none() {
        println!(
            "    {}",
            "No frames drawn: the window was hidden or minimized, or nothing on screen changed."
                .dimmed()
        );
        println!();
    } else {
        print_rendering_summary(report);
    }

    // ── Network summary ──────────────────────────────────────────────
    println!("{}", "  ── Network ──".bright_blue().bold());
    for line in network_lines(&report.network) {
        println!("    {line}");
    }
    println!("    {}", DART_ONLY_NOTE.dimmed());
    println!();

    // ── CPU summary ──────────────────────────────────────────────────
    if report.cpu.total_samples > 0 {
        println!("{}", "  ── CPU ──".bright_blue().bold());
        println!(
            "    Estimated usage: {:.0}% │ {} samples",
            report.cpu.estimated_usage_pct, report.cpu.total_samples
        );
        if !report.cpu.top_functions.is_empty() {
            println!("    Hot functions:");
            for (name, count) in report.cpu.top_functions.iter().take(5) {
                println!("      {} ({}×)", name.bright_white(), count);
            }
        }
        println!();
    }

    // ── Issues ───────────────────────────────────────────────────────
    if !report.issues.is_empty() {
        println!("{}", "  ── Issues ──".bright_blue().bold());
        println!();
        for issue in &report.issues {
            let (icon, color) = match issue.severity {
                RuntimeSeverity::Error => ("✗", "red"),
                RuntimeSeverity::Warning => ("⚠", "yellow"),
                RuntimeSeverity::Info => ("ℹ", "cyan"),
            };
            println!(
                "  {} {} [{}] ",
                icon.color(color).bold(),
                issue.title.color(color),
                issue.category.dimmed()
            );
            println!("    {}", issue.detail.dimmed());
            println!(
                "    {} {}",
                "→".bright_cyan(),
                issue.suggestion.bright_white()
            );
            println!();
        }
    }

    // ── Summary line ─────────────────────────────────────────────────
    println!(
        "  {} {} error(s), {} warning(s), {} info(s) — collected over {:.1}s ({} snapshots)",
        "Summary:".bold(),
        report.error_count().to_string().bright_red(),
        report.warning_count().to_string().bright_yellow(),
        report.info_count().to_string().bright_cyan(),
        report.duration_secs,
        report.snapshot_count,
    );
    println!();
}

/// Frame counts and timings, for a run that drew frames.
fn print_rendering_summary(report: &RuntimeReport) {
    println!(
        "    Frames: {} total │ {} dropped ({:.1}%)",
        report.rendering.total_frames,
        report.rendering.dropped_frames,
        report.rendering.dropped_pct
    );
    println!(
        "    Build:  {:.1} ms avg │ {:.1} ms max",
        report.rendering.avg_build_ms, report.rendering.max_build_ms
    );
    println!(
        "    Raster: {:.1} ms avg │ {:.1} ms max",
        report.rendering.avg_raster_ms, report.rendering.max_raster_ms
    );
    if report.rendering.jank_events > 0 {
        println!(
            "    Jank events: {}",
            report.rendering.jank_events.to_string().bright_yellow()
        );
    }
    println!();
}

/// A dimension score, or "not measured" when there was nothing to score.
fn print_measured_dimension(name: &str, score: Option<u32>) {
    match score {
        Some(score) => print_dimension(name, score),
        None => println!(
            "    {:<14} {} {}",
            name,
            "not measured".dimmed(),
            "(left out of the overall score)".dimmed()
        ),
    }
}

fn print_dimension(name: &str, score: u32) {
    let bar = score_bar(score);
    let color = match score {
        90..=100 => "green",
        70..=89 => "yellow",
        _ => "red",
    };
    println!(
        "    {:<14} {:>3}/100 {}",
        name,
        score.to_string().color(color),
        bar
    );
}

fn score_bar(score: u32) -> String {
    let filled = (score as usize) / 5;
    let empty = 20 - filled;
    format!(
        "{}{}",
        "█".repeat(filled).green(),
        "░".repeat(empty).dimmed()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(measured: bool) -> NetworkSummary {
        NetworkSummary {
            measured,
            not_measured_reason: (!measured).then(|| {
                "HTTP profiling could not be enabled (VM Service did not answer \
                 `ext.dart.io.httpEnableTimelineLogging` within 5s)."
                    .to_string()
            }),
            total_requests: 0,
            failed_requests: 0,
            avg_latency_ms: 0.0,
            max_latency_ms: 0.0,
            total_bytes_received: 0,
            socket_count: measured.then_some(0),
            profile_reads_ok: u32::from(measured) * 10,
            profile_read_failures: 0,
        }
    }

    #[test]
    fn measured_with_no_traffic_still_shows_counts() {
        let lines = network_lines(&summary(true));
        assert_eq!(lines, vec!["Requests: 0 total │ 0 failed │ Sockets: 0"]);
    }

    #[test]
    fn not_measured_says_why() {
        let lines = network_lines(&summary(false));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("Not measured: HTTP profiling could not be enabled"));
    }

    #[test]
    fn missing_socket_profile_and_failed_reads_are_shown() {
        let mut net = summary(true);
        net.total_requests = 3;
        net.failed_requests = 1;
        net.socket_count = None;
        net.profile_read_failures = 2;
        let lines = network_lines(&net);
        assert_eq!(
            lines[0],
            "Requests: 3 total │ 1 failed │ Sockets: n/a (socket profiling unavailable)"
        );
        assert!(lines
            .iter()
            .any(|l| l.starts_with("2 of 12 HTTP profile reads failed")));
    }
}

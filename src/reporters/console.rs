use super::{AnalysisReport, Issue, Reporter};
use crate::config::Severity;
use crate::metrics::MetricsResults;
use colored::*;
use std::fmt::Write;
use std::path::PathBuf;

pub struct ConsoleReporter;

impl Reporter for ConsoleReporter {
    fn report_analysis(&self, report: &AnalysisReport) {
        print!("{}", format_analysis(report));
    }

    fn report_metrics(&self, metrics: &[(PathBuf, MetricsResults)]) {
        print!("{}", format_metrics(metrics));
    }

    fn report_issues(&self, issues: &[Issue]) {
        print!("{}", format_issues(issues));
    }
}

fn format_analysis(report: &AnalysisReport) -> String {
    let mut out = String::new();
    out.push('\n');
    writeln!(
        out,
        "{}",
        "╔══════════════════════════════════════════════════╗".bright_cyan()
    )
    .unwrap();
    writeln!(
        out,
        "{}",
        "║           FALCON Analysis Report                ║".bright_cyan()
    )
    .unwrap();
    writeln!(
        out,
        "{}",
        "╚══════════════════════════════════════════════════╝".bright_cyan()
    )
    .unwrap();
    out.push('\n');

    writeln!(
        out,
        "  {} files analyzed",
        report.file_count.to_string().bold()
    )
    .unwrap();
    out.push('\n');

    if !report.issues.is_empty() {
        out.push_str(&format_issues(&report.issues));
    }

    if !report.metrics.is_empty() {
        out.push_str(&format_metrics(&report.metrics));
    }

    out.push('\n');
    out.push_str(&format_summary(report));
    out
}

fn format_metrics(metrics: &[(PathBuf, MetricsResults)]) -> String {
    let mut out = String::new();
    writeln!(out, "{}", "  ── Metrics ──".bright_blue().bold()).unwrap();
    out.push('\n');

    for (file, result) in metrics {
        let display_path = file
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("unknown");

        if result.functions.is_empty() && result.classes.is_empty() {
            continue;
        }

        writeln!(out, "  {}", display_path.bright_white().bold()).unwrap();

        for func in &result.functions {
            let cc_color = threshold_color(func.cyclomatic_complexity, 10, 20, 30);
            let mi_color = threshold_color_inverted(func.maintainability_index, 20.0, 40.0, 60.0);

            writeln!(
                out,
                "    {} {} │ CC: {} │ LOC: {} │ MI: {} │ HV: {:.0} │ Params: {} │ Nesting: {}",
                "fn".dimmed(),
                func.name.bright_white(),
                func.cyclomatic_complexity.to_string().color(cc_color),
                func.lines_of_code,
                format!("{:.1}", func.maintainability_index).color(mi_color),
                func.halstead_volume,
                func.number_of_parameters,
                func.max_nesting_level,
            )
            .unwrap();

            if func.widgets_nesting_level > 0 || func.number_of_used_widgets > 0 {
                writeln!(
                    out,
                    "           {} Widget Nesting: {} │ Widgets Used: {}",
                    "└".dimmed(),
                    func.widgets_nesting_level,
                    func.number_of_used_widgets,
                )
                .unwrap();
            }
        }

        for class in &result.classes {
            writeln!(
                out,
                "    {} {} │ Methods: {} │ WMC: {} │ CBO: {} │ DIT: {} │ RFC: {} │ LCOM: {}",
                "class".dimmed(),
                class.name.bright_white(),
                class.number_of_methods,
                class.weighted_methods_per_class,
                class.coupling_between_objects,
                class.depth_of_inheritance,
                class.response_for_class,
                class.lack_of_cohesion,
            )
            .unwrap();
            writeln!(
                out,
                "           {} TCC: {:.2} │ WOC: {:.2} │ Interfaces: {} │ Overridden: {} │ Added: {}",
                "└".dimmed(),
                class.tight_class_cohesion,
                class.weight_of_class,
                class.number_of_interfaces,
                class.number_of_overridden_methods,
                class.number_of_added_methods,
            )
            .unwrap();
        }

        out.push('\n');
    }
    out
}

fn format_issues(issues: &[Issue]) -> String {
    let mut out = String::new();
    writeln!(out, "{}", "  ── Issues ──".bright_yellow().bold()).unwrap();
    out.push('\n');

    if issues.is_empty() {
        writeln!(out, "  {} No issues found.", "✓".green().bold()).unwrap();
        out.push('\n');
        return out;
    }

    let mut sorted = issues.to_vec();
    sorted.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));

    let mut current_file = PathBuf::new();

    for issue in &sorted {
        if issue.file != current_file {
            current_file = issue.file.clone();
            let display = current_file
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or("unknown");
            writeln!(out, "  {}", display.bright_white().bold()).unwrap();
        }

        let severity_str = match issue.severity {
            Severity::Error => "ERROR".red().bold(),
            Severity::Warning => "WARN ".yellow().bold(),
            Severity::Info => "INFO ".blue().bold(),
        };

        writeln!(
            out,
            "    {} {}:{} {} {}",
            severity_str,
            issue.line.to_string().dimmed(),
            issue.column.to_string().dimmed(),
            issue.message,
            format!("({})", issue.rule).dimmed(),
        )
        .unwrap();
    }

    out.push('\n');
    out
}

fn format_summary(report: &AnalysisReport) -> String {
    let errors = report.error_count();
    let warnings = report.warning_count();
    let infos = report.info_count();

    let mut out = String::new();
    writeln!(out, "{}", "  ── Summary ──".bright_white().bold()).unwrap();

    if errors > 0 {
        writeln!(
            out,
            "    {} {}",
            "●".red(),
            format!("{} errors", errors).red().bold()
        )
        .unwrap();
    }
    if warnings > 0 {
        writeln!(
            out,
            "    {} {}",
            "●".yellow(),
            format!("{} warnings", warnings).yellow().bold()
        )
        .unwrap();
    }
    if infos > 0 {
        writeln!(
            out,
            "    {} {}",
            "●".blue(),
            format!("{} info", infos).blue()
        )
        .unwrap();
    }

    if errors == 0 && warnings == 0 && infos == 0 {
        writeln!(
            out,
            "    {} {}",
            "✓".green().bold(),
            "No issues found!".green()
        )
        .unwrap();
    }

    out.push('\n');
    out
}

fn threshold_color(value: u32, noted: u32, warning: u32, alarm: u32) -> Color {
    if value >= alarm || value >= warning {
        Color::Red
    } else if value >= noted {
        Color::Yellow
    } else {
        Color::Green
    }
}

fn threshold_color_inverted(value: f64, alarm: f64, warning: f64, noted: f64) -> Color {
    if value <= alarm {
        Color::Red
    } else if value <= warning || value <= noted {
        Color::Yellow
    } else {
        Color::Green
    }
}

#[cfg(test)]
mod tests;

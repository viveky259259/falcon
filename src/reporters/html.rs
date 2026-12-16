use super::{AnalysisReport, Issue, Reporter};
use crate::config::Severity;
use crate::metrics::MetricsResults;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod charts;
mod concern;
mod coverage;
mod layout;
mod project;
mod tables;

use charts::*;
use concern::*;
use coverage::*;
use layout::*;
use project::*;
use tables::*;

pub struct HtmlReporter {
    pub output_path: PathBuf,
}

impl Reporter for HtmlReporter {
    fn try_report_analysis(&self, report: &AnalysisReport) -> anyhow::Result<()> {
        super::write_report(
            &(build_full_report(report)),
            Some(self.output_path.as_path()),
        )
    }

    fn try_report_metrics(&self, metrics: &[(PathBuf, MetricsResults)]) -> anyhow::Result<()> {
        super::write_report(
            &(build_metrics_report(metrics)),
            Some(self.output_path.as_path()),
        )
    }

    fn try_report_issues(&self, issues: &[Issue]) -> anyhow::Result<()> {
        super::write_report(
            &(build_issues_report(issues)),
            Some(self.output_path.as_path()),
        )
    }

    fn report_analysis(&self, report: &AnalysisReport) {
        let html = build_full_report(report);
        match std::fs::write(&self.output_path, &html) {
            Ok(_) => println!("HTML report written to: {}", self.output_path.display()),
            Err(e) => eprintln!("Failed to write HTML report: {}", e),
        }
    }

    fn report_metrics(&self, metrics: &[(PathBuf, MetricsResults)]) {
        let html = build_metrics_report(metrics);
        match std::fs::write(&self.output_path, &html) {
            Ok(_) => println!("HTML report written to: {}", self.output_path.display()),
            Err(e) => eprintln!("Failed to write HTML report: {}", e),
        }
    }

    fn report_issues(&self, issues: &[Issue]) {
        let html = build_issues_report(issues);
        match std::fs::write(&self.output_path, &html) {
            Ok(_) => println!("HTML report written to: {}", self.output_path.display()),
            Err(e) => eprintln!("Failed to write HTML report: {}", e),
        }
    }
}

fn build_full_report(report: &AnalysisReport) -> String {
    let errors = report.error_count();
    let warnings = report.warning_count();
    let infos = report.info_count();
    let total_issues = errors + warnings + infos;
    let total_lines: u32 = report
        .metrics
        .iter()
        .map(|(_, m)| m.file_lines_of_code)
        .sum();
    let total_functions: usize = report.metrics.iter().map(|(_, m)| m.functions.len()).sum();
    let total_classes: usize = report.metrics.iter().map(|(_, m)| m.classes.len()).sum();

    let health_score = compute_health_score(errors, warnings, infos, report.file_count);

    let project_root = report
        .project_path
        .clone()
        .or_else(|| detect_project_root(&report.metrics));
    let project_info = project_root
        .as_ref()
        .map(|r| parse_pubspec(r))
        .unwrap_or_default();
    let project_name = if project_info.name.is_empty() {
        project_root
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Unknown Project")
            .to_string()
    } else {
        project_info.name.clone()
    };

    let mut html = String::with_capacity(256 * 1024);
    html.push_str(&html_header(&format!("Falcon — {}", project_name)));

    // Sidebar
    html.push_str(&sidebar(errors, warnings, infos));

    // Main content
    html.push_str(r#"<main class="main-content">"#);

    // Top bar with project name
    html.push_str(&top_bar_with_project(&project_name, report.file_count));

    // Tab navigation
    html.push_str(
        r#"<div class="tab-nav">
      <button class="tab-btn active" onclick="switchTab('overview')">Overview</button>
      <button class="tab-btn" onclick="switchTab('issues')">Issues</button>
      <button class="tab-btn" onclick="switchTab('metrics')">Metrics</button>
    </div>"#,
    );

    // === OVERVIEW TAB ===
    html.push_str(r#"<div id="tab-overview" class="tab-content active">"#);

    // Project Properties
    html.push_str(&project_properties_section(&project_info, &project_name));

    // Health score + summary cards row
    html.push_str(r#"<div class="overview-top">"#);
    html.push_str(&health_score_card(health_score));
    html.push_str(r#"<div class="kpi-grid">"#);
    html.push_str(&kpi_card(
        "Files",
        &report.file_count.to_string(),
        "icon-files",
        "",
    ));
    html.push_str(&kpi_card(
        "Lines of Code",
        &format_number(total_lines as usize),
        "icon-loc",
        "",
    ));
    html.push_str(&kpi_card(
        "Functions",
        &format_number(total_functions),
        "icon-functions",
        "",
    ));
    html.push_str(&kpi_card(
        "Classes",
        &format_number(total_classes),
        "icon-classes",
        "",
    ));
    html.push_str(&kpi_card(
        "Errors",
        &format_number(errors),
        "icon-errors",
        if errors > 0 { "kpi-danger" } else { "kpi-ok" },
    ));
    html.push_str(&kpi_card(
        "Warnings",
        &format_number(warnings),
        "icon-warnings",
        if warnings > 0 { "kpi-warn" } else { "kpi-ok" },
    ));
    html.push_str("</div></div>");

    // Level of Concern
    html.push_str(&level_of_concern_section(&report.issues, report.file_count));

    // Charts row
    html.push_str(r#"<div class="charts-row">"#);
    html.push_str(&severity_donut(errors, warnings, infos));
    html.push_str(&top_rules_chart(&report.issues));
    html.push_str("</div>");

    // Hotspots
    html.push_str(&hotspots_section(&report.metrics));

    // Test Coverage
    html.push_str(&test_coverage_section(&report.metrics));

    html.push_str("</div>"); // end overview tab

    // === ISSUES TAB ===
    html.push_str(r#"<div id="tab-issues" class="tab-content">"#);
    if !report.issues.is_empty() {
        html.push_str(&issues_section(&report.issues, total_issues));
    } else {
        html.push_str(r#"<div class="empty-state"><div class="empty-icon">&#10003;</div><h3>No issues found</h3><p>Your codebase is clean.</p></div>"#);
    }
    html.push_str("</div>");

    // === METRICS TAB ===
    html.push_str(r#"<div id="tab-metrics" class="tab-content">"#);
    if !report.metrics.is_empty() {
        html.push_str(&metrics_section(&report.metrics));
    } else {
        html.push_str(r#"<div class="empty-state"><h3>No metrics available</h3></div>"#);
    }
    html.push_str("</div>");

    html.push_str("</main>"); // end main content
    html.push_str(&html_footer());
    html
}

fn build_metrics_report(metrics: &[(PathBuf, MetricsResults)]) -> String {
    let mut html = String::new();
    html.push_str(&html_header("Falcon Metrics Report"));
    html.push_str(&sidebar(0, 0, 0));
    html.push_str(r#"<main class="main-content">"#);
    html.push_str(&top_bar(metrics.len()));
    html.push_str(&metrics_section(metrics));
    html.push_str("</main>");
    html.push_str(&html_footer());
    html
}

fn build_issues_report(issues: &[Issue]) -> String {
    let mut html = String::new();
    let errors = issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .count();
    let warnings = issues
        .iter()
        .filter(|i| i.severity == Severity::Warning)
        .count();
    let infos = issues
        .iter()
        .filter(|i| i.severity == Severity::Info)
        .count();
    html.push_str(&html_header("Falcon Issues Report"));
    html.push_str(&sidebar(errors, warnings, infos));
    html.push_str(r#"<main class="main-content">"#);
    html.push_str(&top_bar(0));
    html.push_str(&issues_section(issues, issues.len()));
    html.push_str("</main>");
    html.push_str(&html_footer());
    html
}

#[cfg(test)]
mod tests;

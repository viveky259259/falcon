use super::*;
use crate::config::Severity;
use crate::metrics::{ClassMetrics, FunctionMetrics, MetricsResults};
use crate::reporters::{AnalysisReport, Issue};
use std::path::PathBuf;
use tempfile::TempDir;

mod part2;
mod part3;

fn sample_function(name: &str) -> FunctionMetrics {
    FunctionMetrics {
        name: name.into(),
        line: 1,
        cyclomatic_complexity: 3,
        lines_of_code: 20,
        source_lines_of_code: 18,
        maintainability_index: 80.0,
        max_nesting_level: 2,
        number_of_parameters: 2,
        halstead_volume: 100.0,
        halstead_difficulty: 5.0,
        widgets_nesting_level: 0,
        number_of_used_widgets: 0,
    }
}

fn sample_class(name: &str) -> ClassMetrics {
    ClassMetrics {
        name: name.into(),
        line: 1,
        number_of_methods: 3,
        lines_of_code: 50,
        coupling_between_objects: 2,
        depth_of_inheritance: 1,
        number_of_added_methods: 1,
        number_of_interfaces: 0,
        number_of_overridden_methods: 1,
        response_for_class: 5,
        tight_class_cohesion: 0.5,
        weight_of_class: 0.6,
        weighted_methods_per_class: 8,
        lack_of_cohesion: 1,
    }
}

fn sample_metrics_results() -> MetricsResults {
    MetricsResults {
        file_lines_of_code: 100,
        file_source_lines_of_code: 80,
        functions: vec![sample_function("foo")],
        classes: vec![sample_class("Bar")],
    }
}

fn sample_issue(rule: &str, severity: Severity) -> Issue {
    Issue {
        rule: rule.into(),
        message: "test message".into(),
        severity,
        file: PathBuf::from("a.dart"),
        line: 1,
        column: 1,
    }
}

fn sample_report() -> AnalysisReport {
    AnalysisReport {
        issues: vec![],
        metrics: vec![],
        file_count: 5,
        project_path: None,
    }
}

// ── compute_health_score ──────────────────────────────────────────────────

// ── format_number ─────────────────────────────────────────────────────────

// ── classify_concern ─────────────────────────────────────────────────────

// ── concern_level_label ───────────────────────────────────────────────────

// ── coverage_grade ────────────────────────────────────────────────────────

// ── metric_class ──────────────────────────────────────────────────────────

// ── metric_class_inverted ─────────────────────────────────────────────────

// ── html_escape ───────────────────────────────────────────────────────────

// ── sidebar ───────────────────────────────────────────────────────────────

// ── top_bar ───────────────────────────────────────────────────────────────

// ── top_bar_with_project ──────────────────────────────────────────────────

// ── health_score_card ─────────────────────────────────────────────────────

// ── prop_item ─────────────────────────────────────────────────────────────

// ── kpi_card ──────────────────────────────────────────────────────────────

// ── severity_donut ────────────────────────────────────────────────────────

// ── top_rules_chart ───────────────────────────────────────────────────────

// ── hotspots_section ──────────────────────────────────────────────────────

// ── level_of_concern_section ──────────────────────────────────────────────

// ── project_properties_section ────────────────────────────────────────────

// ── issues_section ────────────────────────────────────────────────────────

// ── metrics_section ───────────────────────────────────────────────────────

// ── test_coverage_section ─────────────────────────────────────────────────

// ── html_header ───────────────────────────────────────────────────────────

#[test]
fn html_header_contains_html_tag() {
    let html = html_header("Test");
    assert!(html.contains("<html"), "html tag missing");
    assert!(
        html.contains("<head>") || html.contains("<head"),
        "head tag missing"
    );
}

#[test]
fn html_header_contains_charset() {
    let html = html_header("Test");
    assert!(html.contains("UTF-8"), "charset missing");
}

// ── html_footer ───────────────────────────────────────────────────────────

#[test]
fn html_footer_closes_body_and_html() {
    let html = html_footer();
    assert!(html.contains("</body>"), "</body> missing");
    assert!(html.contains("</html>"), "</html> missing");
}

#[test]
fn html_footer_contains_falcon_credit() {
    let html = html_footer();
    assert!(html.contains("Falcon"), "Falcon credit missing from footer");
}

// ── build_full_report ─────────────────────────────────────────────────────

#[test]
fn build_full_report_includes_doctype_and_file_count() {
    let mut report = sample_report();
    report.file_count = 7;
    let html = build_full_report(&report);
    assert!(html.contains("<!DOCTYPE"), "DOCTYPE missing");
    assert!(html.contains("7"), "file count 7 missing");
}

#[test]
fn build_full_report_contains_major_sections() {
    let report = sample_report();
    let html = build_full_report(&report);
    assert!(
        html.contains("Health Score"),
        "Health Score section missing"
    );
    assert!(html.contains("</html>"), "html closing tag missing");
}

#[test]
fn build_full_report_with_issues_includes_rule() {
    let mut report = sample_report();
    report.issues = vec![sample_issue("my-special-rule", Severity::Error)];
    report.file_count = 1;
    let html = build_full_report(&report);
    assert!(
        html.contains("my-special-rule"),
        "issue rule missing from full report"
    );
}

#[test]
fn build_full_report_with_metrics_includes_function_name() {
    let mut report = sample_report();
    report.metrics = vec![(
        PathBuf::from("/proj/lib/widget.dart"),
        sample_metrics_results(),
    )];
    report.file_count = 1;
    let html = build_full_report(&report);
    assert!(
        html.contains("foo"),
        "function name missing from full report"
    );
}

// ── build_metrics_report ──────────────────────────────────────────────────

#[test]
fn build_metrics_report_includes_doctype() {
    let html = build_metrics_report(&[]);
    assert!(html.contains("<!DOCTYPE"), "DOCTYPE missing");
}

#[test]
fn build_metrics_report_contains_metrics_section() {
    let metrics = vec![(PathBuf::from("lib/my_file.dart"), sample_metrics_results())];
    let html = build_metrics_report(&metrics);
    assert!(
        html.contains("Function Metrics") || html.contains("foo"),
        "metrics content missing"
    );
}

#[test]
fn build_metrics_report_includes_file_count() {
    let metrics = vec![
        (PathBuf::from("a.dart"), sample_metrics_results()),
        (PathBuf::from("b.dart"), sample_metrics_results()),
    ];
    let html = build_metrics_report(&metrics);
    assert!(html.contains("2"), "file count 2 missing");
}

// ── build_issues_report ───────────────────────────────────────────────────

#[test]
fn build_issues_report_includes_doctype() {
    let html = build_issues_report(&[]);
    assert!(html.contains("<!DOCTYPE"), "DOCTYPE missing");
}

#[test]
fn build_issues_report_contains_issue_rule() {
    let issues = vec![sample_issue("some-lint-rule", Severity::Warning)];
    let html = build_issues_report(&issues);
    assert!(
        html.contains("some-lint-rule"),
        "rule name missing from issues report"
    );
}

// ── parse_pubspec (file-IO) ───────────────────────────────────────────────

#[test]
fn parse_pubspec_missing_file_returns_default() {
    let tmp = TempDir::new().unwrap();
    let info = parse_pubspec(tmp.path());
    assert!(
        info.name.is_empty(),
        "expected empty name, got '{}'",
        info.name
    );
    assert!(info.version.is_empty(), "expected empty version");
}

#[test]
fn parse_pubspec_reads_name_and_description() {
    let tmp = TempDir::new().unwrap();
    let pubspec = tmp.path().join("pubspec.yaml");
    std::fs::write(
        &pubspec,
        "name: my_app\ndescription: An awesome app\nversion: 1.0.0\n",
    )
    .unwrap();
    let info = parse_pubspec(tmp.path());
    assert_eq!(info.name, "my_app");
    assert_eq!(info.description, "An awesome app");
    assert_eq!(info.version, "1.0.0");
}

#[test]
fn parse_pubspec_reads_dependencies() {
    let tmp = TempDir::new().unwrap();
    let pubspec = tmp.path().join("pubspec.yaml");
    let content = "name: my_app\ndependencies:\n  flutter:\n    sdk: flutter\n  http: ^0.13.0\n";
    std::fs::write(&pubspec, content).unwrap();
    let info = parse_pubspec(tmp.path());
    assert!(
        !info.dependencies.is_empty(),
        "expected at least one dependency"
    );
}

#[test]
fn parse_pubspec_reads_sdk_constraint() {
    let tmp = TempDir::new().unwrap();
    let pubspec = tmp.path().join("pubspec.yaml");
    let content = "name: test\nenvironment:\n  sdk: '>=2.17.0 <4.0.0'\n";
    std::fs::write(&pubspec, content).unwrap();
    let info = parse_pubspec(tmp.path());
    assert!(
        info.sdk_constraint.contains("2.17.0") || !info.sdk_constraint.is_empty(),
        "sdk_constraint should be set"
    );
}

// ── collect_dart_files (file-IO) ──────────────────────────────────────────

#[test]
fn collect_dart_files_walks_recursively() {
    let tmp = TempDir::new().unwrap();
    std::fs::write(tmp.path().join("a.dart"), "").unwrap();
    let sub = tmp.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("b.dart"), "").unwrap();
    let subsub = sub.join("deep");
    std::fs::create_dir(&subsub).unwrap();
    std::fs::write(subsub.join("c.dart"), "").unwrap();
    std::fs::write(tmp.path().join("readme.txt"), "").unwrap();

    let mut out = std::collections::HashSet::new();
    collect_dart_files(tmp.path(), &mut out);

    assert_eq!(
        out.len(),
        3,
        "expected 3 dart files, found {}: {:?}",
        out.len(),
        out
    );
    assert!(
        !out.iter().any(|f| f.ends_with(".txt")),
        "txt file should not be collected"
    );
}

#[test]
fn collect_dart_files_empty_dir_returns_empty() {
    let tmp = TempDir::new().unwrap();
    let mut out = std::collections::HashSet::new();
    collect_dart_files(tmp.path(), &mut out);
    assert!(out.is_empty());
}

// ── detect_project_root ───────────────────────────────────────────────────

#[test]
fn detect_project_root_finds_root_via_lib_prefix() {
    let metrics = vec![
        (
            PathBuf::from("/home/user/myapp/lib/src/widget.dart"),
            sample_metrics_results(),
        ),
        (
            PathBuf::from("/home/user/myapp/lib/main.dart"),
            sample_metrics_results(),
        ),
    ];
    let root = detect_project_root(&metrics);
    assert!(root.is_some(), "expected Some root");
    let root = root.unwrap();
    assert_eq!(
        root,
        PathBuf::from("/home/user/myapp"),
        "unexpected root: {:?}",
        root
    );
}

#[test]
fn detect_project_root_falls_back_to_parent() {
    // Paths without /lib/ prefix
    let metrics = vec![(PathBuf::from("/some/path/a.dart"), sample_metrics_results())];
    let root = detect_project_root(&metrics);
    assert!(root.is_some());
    assert_eq!(root.unwrap(), PathBuf::from("/some/path"));
}

#[test]
fn detect_project_root_empty_metrics_returns_none() {
    let root = detect_project_root(&[]);
    assert!(root.is_none());
}

// ── scan_test_coverage (file-IO) ──────────────────────────────────────────

#[test]
fn scan_test_coverage_zero_when_no_tests() {
    let tmp = TempDir::new().unwrap();
    let lib_dir = tmp.path().join("lib");
    std::fs::create_dir(&lib_dir).unwrap();
    std::fs::write(lib_dir.join("my_widget.dart"), "// code").unwrap();

    let metrics = vec![(lib_dir.join("my_widget.dart"), sample_metrics_results())];
    let coverage = scan_test_coverage(&metrics);
    let has_any_tested = coverage.iter().any(|c| c.has_test);
    assert!(
        !has_any_tested,
        "should have no tested files when no test/ dir exists"
    );
}

#[test]
fn scan_test_coverage_detects_test_files() {
    let tmp = TempDir::new().unwrap();
    let lib_dir = tmp.path().join("lib");
    let test_dir = tmp.path().join("test");
    std::fs::create_dir(&lib_dir).unwrap();
    std::fs::create_dir(&test_dir).unwrap();
    std::fs::write(lib_dir.join("my_widget.dart"), "// code").unwrap();
    std::fs::write(test_dir.join("my_widget_test.dart"), "// test").unwrap();

    let metrics = vec![(lib_dir.join("my_widget.dart"), sample_metrics_results())];
    let coverage = scan_test_coverage(&metrics);
    assert!(!coverage.is_empty(), "expected coverage entries");
    let entry = coverage.iter().find(|c| c.source_file == "my_widget.dart");
    assert!(entry.is_some(), "my_widget.dart entry not found");
    assert!(
        entry.unwrap().has_test,
        "my_widget.dart should be marked as tested"
    );
}

// ── HtmlReporter trait methods (file-IO) ──────────────────────────────────

#[test]
fn html_reporter_report_analysis_writes_file() {
    let tmp = TempDir::new().unwrap();
    let out_path = tmp.path().join("out.html");
    let reporter = HtmlReporter {
        output_path: out_path.clone(),
    };
    reporter.report_analysis(&sample_report());
    assert!(out_path.exists(), "output file not created");
    let content = std::fs::read_to_string(&out_path).unwrap();
    assert!(
        content.contains("<!DOCTYPE"),
        "DOCTYPE missing in written file"
    );
}

#[test]
fn html_reporter_report_metrics_writes_file() {
    let tmp = TempDir::new().unwrap();
    let out_path = tmp.path().join("metrics.html");
    let reporter = HtmlReporter {
        output_path: out_path.clone(),
    };
    let metrics = vec![(PathBuf::from("a.dart"), sample_metrics_results())];
    reporter.report_metrics(&metrics);
    assert!(out_path.exists(), "output file not created");
    let content = std::fs::read_to_string(&out_path).unwrap();
    assert!(content.contains("<!DOCTYPE"), "DOCTYPE missing");
}

#[test]
fn html_reporter_report_issues_writes_file() {
    let tmp = TempDir::new().unwrap();
    let out_path = tmp.path().join("issues.html");
    let reporter = HtmlReporter {
        output_path: out_path.clone(),
    };
    let issues = vec![sample_issue("test-rule", Severity::Warning)];
    reporter.report_issues(&issues);
    assert!(out_path.exists(), "output file not created");
    let content = std::fs::read_to_string(&out_path).unwrap();
    assert!(content.contains("<!DOCTYPE"), "DOCTYPE missing");
    assert!(
        content.contains("test-rule"),
        "issue rule missing from written file"
    );
}

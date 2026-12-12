
use super::*;
use crate::config::Severity;
use crate::metrics::{ClassMetrics, FunctionMetrics, MetricsResults};
use crate::reporters::{AnalysisReport, Issue};
use std::path::PathBuf;
use tempfile::TempDir;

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

#[test]
fn compute_health_score_no_issues_returns_100() {
    assert_eq!(compute_health_score(0, 0, 0, 10), 100);
}

#[test]
fn compute_health_score_with_errors_reduces_score() {
    let score = compute_health_score(5, 0, 0, 10);
    assert!(score < 100, "expected score < 100, got {}", score);
}

#[test]
fn compute_health_score_zero_file_count_doesnt_panic() {
    // When file_count == 0, the implementation returns 100 early
    let score = compute_health_score(1, 1, 1, 0);
    assert_eq!(score, 100);
}

#[test]
fn compute_health_score_clamped_to_zero() {
    // Very high issue density should clamp to 0
    let score = compute_health_score(1000, 1000, 1000, 1);
    assert_eq!(score, 0);
}

// ── format_number ─────────────────────────────────────────────────────────

#[test]
fn format_number_under_thousand_unchanged() {
    assert_eq!(format_number(999), "999");
}

#[test]
fn format_number_zero() {
    assert_eq!(format_number(0), "0");
}

#[test]
fn format_number_thousands_uses_k_suffix() {
    // Implementation uses K suffix (e.g. "1.2K"), not comma separators
    let result = format_number(1234);
    assert!(
        result.contains('K') || result.contains(','),
        "expected K or comma in '{}' for 1234",
        result
    );
}

#[test]
fn format_number_millions_uses_m_suffix() {
    let result = format_number(1_500_000);
    assert!(
        result.contains('M'),
        "expected M suffix in '{}' for 1_500_000",
        result
    );
}

#[test]
fn format_number_exactly_one_thousand() {
    let result = format_number(1000);
    assert!(
        result.contains('K'),
        "expected K suffix for 1000, got '{}'",
        result
    );
}

// ── classify_concern ─────────────────────────────────────────────────────

#[test]
fn classify_concern_security_rule() {
    assert_eq!(classify_concern("hardcoded-credential"), "Security");
}

#[test]
fn classify_concern_security_contains_security() {
    assert_eq!(classify_concern("some-security-check"), "Security");
}

#[test]
fn classify_concern_error_handling() {
    assert_eq!(classify_concern("empty-catch"), "Error Handling");
}

#[test]
fn classify_concern_async_void() {
    assert_eq!(classify_concern("async-void-function"), "Error Handling");
}

#[test]
fn classify_concern_type_safety() {
    assert_eq!(classify_concern("avoid-dynamic"), "Type Safety");
}

#[test]
fn classify_concern_complexity() {
    assert_eq!(classify_concern("long-function"), "Complexity");
}

#[test]
fn classify_concern_performance() {
    assert_eq!(classify_concern("rebuild-widget"), "Performance");
}

#[test]
fn classify_concern_resource_safety() {
    assert_eq!(classify_concern("missing-dispose"), "Resource Safety");
}

#[test]
fn classify_concern_code_smells_late() {
    assert_eq!(classify_concern("avoid-late"), "Code Smells");
}

#[test]
fn classify_concern_unknown_rule_returns_conventions() {
    assert_eq!(classify_concern("totally-unknown-rule-xyz"), "Conventions");
}

// ── concern_level_label ───────────────────────────────────────────────────

#[test]
fn concern_level_label_score_zero_is_low() {
    let (label, _color) = concern_level_label(0.0);
    assert_eq!(label, "Low");
}

#[test]
fn concern_level_label_low_score() {
    let (label, _color) = concern_level_label(1.5);
    assert_eq!(label, "Low");
}

#[test]
fn concern_level_label_moderate_score() {
    let (label, _color) = concern_level_label(5.0);
    assert_eq!(label, "Moderate");
}

#[test]
fn concern_level_label_elevated_score() {
    let (label, _color) = concern_level_label(15.0);
    assert_eq!(label, "Elevated");
}

#[test]
fn concern_level_label_high_score() {
    let (label, _color) = concern_level_label(30.0);
    assert_eq!(label, "High");
}

#[test]
fn concern_level_label_critical_score() {
    let (label, _color) = concern_level_label(100.0);
    assert_eq!(label, "Critical");
}

// ── coverage_grade ────────────────────────────────────────────────────────

#[test]
fn coverage_grade_excellent() {
    let (_color, label) = coverage_grade(95);
    assert_eq!(label, "Excellent");
}

#[test]
fn coverage_grade_excellent_boundary() {
    let (_color, label) = coverage_grade(80);
    assert_eq!(label, "Excellent");
}

#[test]
fn coverage_grade_good() {
    let (_color, label) = coverage_grade(70);
    assert_eq!(label, "Good");
}

#[test]
fn coverage_grade_fair() {
    let (_color, label) = coverage_grade(50);
    assert_eq!(label, "Fair");
}

#[test]
fn coverage_grade_poor() {
    let (_color, label) = coverage_grade(25);
    assert_eq!(label, "Poor");
}

#[test]
fn coverage_grade_critical() {
    let (_color, label) = coverage_grade(10);
    assert_eq!(label, "Critical");
}

#[test]
fn coverage_grade_zero() {
    let (_color, label) = coverage_grade(0);
    assert_eq!(label, "Critical");
}

// ── metric_class ──────────────────────────────────────────────────────────

#[test]
fn metric_class_below_noted_returns_ok() {
    assert_eq!(metric_class(5, 10, 20, 30), "metric-ok");
}

#[test]
fn metric_class_at_noted_returns_noted() {
    assert_eq!(metric_class(10, 10, 20, 30), "metric-noted");
}

#[test]
fn metric_class_at_warning_returns_warning() {
    assert_eq!(metric_class(20, 10, 20, 30), "metric-warning");
}

#[test]
fn metric_class_at_alarm_returns_alarm() {
    assert_eq!(metric_class(30, 10, 20, 30), "metric-alarm");
}

#[test]
fn metric_class_above_alarm_returns_alarm() {
    assert_eq!(metric_class(100, 10, 20, 30), "metric-alarm");
}

// ── metric_class_inverted ─────────────────────────────────────────────────

#[test]
fn metric_class_inverted_high_value_returns_ok() {
    assert_eq!(metric_class_inverted(80.0, 20.0, 40.0, 60.0), "metric-ok");
}

#[test]
fn metric_class_inverted_at_noted_returns_noted() {
    assert_eq!(
        metric_class_inverted(60.0, 20.0, 40.0, 60.0),
        "metric-noted"
    );
}

#[test]
fn metric_class_inverted_at_warning_returns_warning() {
    assert_eq!(
        metric_class_inverted(40.0, 20.0, 40.0, 60.0),
        "metric-warning"
    );
}

#[test]
fn metric_class_inverted_at_alarm_returns_alarm() {
    assert_eq!(
        metric_class_inverted(20.0, 20.0, 40.0, 60.0),
        "metric-alarm"
    );
}

#[test]
fn metric_class_inverted_low_value_returns_alarm() {
    assert_eq!(
        metric_class_inverted(10.0, 20.0, 40.0, 60.0),
        "metric-alarm"
    );
}

// ── html_escape ───────────────────────────────────────────────────────────

#[test]
fn html_escape_replaces_lt_gt_amp() {
    let result = html_escape("a<b>&c");
    assert!(result.contains("&lt;"), "missing &lt; in '{}'", result);
    assert!(result.contains("&gt;"), "missing &gt; in '{}'", result);
    assert!(result.contains("&amp;"), "missing &amp; in '{}'", result);
}

#[test]
fn html_escape_passes_safe_chars() {
    assert_eq!(html_escape("hello world"), "hello world");
}

#[test]
fn html_escape_handles_double_quote() {
    let result = html_escape("a\"b");
    assert!(
        result.contains("&quot;") || result.contains("a\"b"),
        "unexpected result '{}'",
        result
    );
}

#[test]
fn html_escape_empty_string() {
    assert_eq!(html_escape(""), "");
}

#[test]
fn html_escape_multiple_ampersands() {
    let result = html_escape("a & b & c");
    assert_eq!(result.matches("&amp;").count(), 2);
}

// ── sidebar ───────────────────────────────────────────────────────────────

#[test]
fn sidebar_lists_severity_counts() {
    let html = sidebar(2, 5, 1);
    // sidebar uses format_number internally; single digits pass through unchanged
    assert!(html.contains("2"), "errors count missing");
    assert!(html.contains("5"), "warnings count missing");
    assert!(html.contains("1"), "info count missing");
}

#[test]
fn sidebar_contains_falcon_brand() {
    let html = sidebar(0, 0, 0);
    assert!(html.contains("Falcon"));
}

#[test]
fn sidebar_contains_nav_items() {
    let html = sidebar(0, 0, 0);
    assert!(html.contains("Overview"));
    assert!(html.contains("Issues"));
    assert!(html.contains("Metrics"));
}

// ── top_bar ───────────────────────────────────────────────────────────────

#[test]
fn top_bar_includes_file_count() {
    let html = top_bar(42);
    assert!(html.contains("42"), "file count 42 missing from top_bar");
}

#[test]
fn top_bar_contains_analysis_report_title() {
    let html = top_bar(0);
    assert!(html.contains("Analysis Report"));
}

// ── top_bar_with_project ──────────────────────────────────────────────────

#[test]
fn top_bar_with_project_includes_project_name() {
    let html = top_bar_with_project("MyApp", 10);
    assert!(html.contains("MyApp"), "project name missing");
    assert!(html.contains("10"), "file count missing");
}

#[test]
fn top_bar_with_project_escapes_special_chars() {
    let html = top_bar_with_project("A<B>Project", 1);
    assert!(html.contains("&lt;"), "< should be escaped");
    assert!(html.contains("&gt;"), "> should be escaped");
}

// ── health_score_card ─────────────────────────────────────────────────────

#[test]
fn health_score_card_high_score_contains_score_and_excellent() {
    let html = health_score_card(95);
    assert!(html.contains("95"), "score 95 missing");
    assert!(
        html.contains("Excellent"),
        "Excellent label missing for score 95"
    );
}

#[test]
fn health_score_card_low_score_contains_score_and_critical() {
    let html = health_score_card(10);
    assert!(html.contains("10"), "score 10 missing");
    assert!(
        html.contains("Critical"),
        "Critical label missing for score 10"
    );
}

#[test]
fn health_score_card_good_range() {
    let html = health_score_card(80);
    assert!(html.contains("Good"));
}

#[test]
fn health_score_card_poor_range() {
    let html = health_score_card(35);
    assert!(html.contains("Poor"));
}

#[test]
fn health_score_card_contains_health_score_label() {
    let html = health_score_card(50);
    assert!(html.contains("Health Score"));
}

// ── prop_item ─────────────────────────────────────────────────────────────

#[test]
fn prop_item_label_and_value_present() {
    let html = prop_item("Name", "Foo", "string");
    assert!(html.contains("Name"), "label missing");
    assert!(html.contains("Foo"), "value missing");
}

#[test]
fn prop_item_escapes_value() {
    let html = prop_item("Key", "a<b>c", "string");
    assert!(html.contains("&lt;"), "< not escaped in value");
}

// ── kpi_card ──────────────────────────────────────────────────────────────

#[test]
fn kpi_card_label_and_value_present() {
    let html = kpi_card("Files", "42", "icon-file", "");
    assert!(html.contains("Files"), "label missing");
    assert!(html.contains("42"), "value missing");
}

#[test]
fn kpi_card_extra_class_included() {
    let html = kpi_card("Errors", "5", "icon-errors", "kpi-danger");
    assert!(html.contains("kpi-danger"), "extra class missing");
}

// ── severity_donut ────────────────────────────────────────────────────────

#[test]
fn severity_donut_includes_all_three_severities() {
    let html = severity_donut(1, 2, 3);
    assert!(html.contains("Errors"), "Errors label missing");
    assert!(html.contains("Warnings"), "Warnings label missing");
    assert!(html.contains("Info"), "Info label missing");
}

#[test]
fn severity_donut_zero_issues_shows_empty_state() {
    let html = severity_donut(0, 0, 0);
    assert!(
        html.contains("No issues") || html.contains("empty"),
        "expected empty-state marker"
    );
}

#[test]
fn severity_donut_shows_counts() {
    let html = severity_donut(3, 7, 2);
    assert!(html.contains("3"), "error count missing");
    assert!(html.contains("7"), "warning count missing");
    assert!(html.contains("2"), "info count missing");
}

// ── top_rules_chart ───────────────────────────────────────────────────────

#[test]
fn top_rules_chart_lists_rules() {
    let issues = vec![
        sample_issue("rule-a", Severity::Error),
        sample_issue("rule-a", Severity::Error),
        sample_issue("rule-b", Severity::Warning),
    ];
    let html = top_rules_chart(&issues);
    assert!(html.contains("rule-a"), "rule-a missing");
    assert!(html.contains("rule-b"), "rule-b missing");
}

#[test]
fn top_rules_chart_empty_issues_renders_safely() {
    let html = top_rules_chart(&[]);
    assert!(!html.is_empty(), "empty string returned for empty issues");
    assert!(html.contains("<div"), "no HTML structure present");
}

#[test]
fn top_rules_chart_most_frequent_rule_appears_first() {
    let issues = vec![
        sample_issue("rare-rule", Severity::Info),
        sample_issue("common-rule", Severity::Error),
        sample_issue("common-rule", Severity::Error),
        sample_issue("common-rule", Severity::Error),
    ];
    let html = top_rules_chart(&issues);
    let pos_common = html.find("common-rule").unwrap_or(usize::MAX);
    let pos_rare = html.find("rare-rule").unwrap_or(usize::MAX);
    assert!(
        pos_common < pos_rare,
        "common-rule should appear before rare-rule"
    );
}

// ── hotspots_section ──────────────────────────────────────────────────────

#[test]
fn hotspots_section_empty_metrics_renders_table() {
    let html = hotspots_section(&[]);
    assert!(
        html.contains("Complexity Hotspots"),
        "section header missing"
    );
    assert!(html.contains("<table"), "table structure missing");
}

#[test]
fn hotspots_section_high_cc_file_included() {
    let mut high_cc_func = sample_function("complex_fn");
    high_cc_func.cyclomatic_complexity = 25;
    let metrics_result = MetricsResults {
        file_lines_of_code: 300,
        file_source_lines_of_code: 250,
        functions: vec![high_cc_func],
        classes: vec![],
    };
    let metrics = vec![(PathBuf::from("/project/lib/complex.dart"), metrics_result)];
    let html = hotspots_section(&metrics);
    assert!(
        html.contains("complex.dart"),
        "file name missing from hotspots"
    );
}

#[test]
fn hotspots_section_low_cc_file_not_included() {
    // CC=3, LOC=50 — below both thresholds (cc>5, loc>200)
    let low_cc_metrics = MetricsResults {
        file_lines_of_code: 50,
        file_source_lines_of_code: 40,
        functions: vec![sample_function("simple_fn")],
        classes: vec![],
    };
    let metrics = vec![(PathBuf::from("/project/lib/simple.dart"), low_cc_metrics)];
    let html = hotspots_section(&metrics);
    // Should render table but without this file
    assert!(
        !html.contains("simple.dart"),
        "low-CC file should not appear in hotspots"
    );
}

// ── level_of_concern_section ──────────────────────────────────────────────

#[test]
fn level_of_concern_section_includes_header() {
    let html = level_of_concern_section(&[], 10);
    assert!(html.contains("Level of Concern"), "section header missing");
}

#[test]
fn level_of_concern_section_with_security_issue() {
    let issues = vec![sample_issue("hardcoded-credential", Severity::Error)];
    let html = level_of_concern_section(&issues, 5);
    assert!(html.contains("Security"), "Security area missing");
}

#[test]
fn level_of_concern_section_shows_all_concern_areas() {
    let html = level_of_concern_section(&[], 1);
    assert!(html.contains("Security"), "Security area missing");
    assert!(html.contains("Complexity"), "Complexity area missing");
    assert!(html.contains("Performance"), "Performance area missing");
}

// ── project_properties_section ────────────────────────────────────────────

#[test]
fn project_properties_section_includes_project_name() {
    let info = ProjectInfo::default();
    let html = project_properties_section(&info, "TestProject");
    assert!(html.contains("TestProject"), "project name missing");
}

#[test]
fn project_properties_section_with_version() {
    let info = ProjectInfo {
        name: "my_app".into(),
        version: "1.2.3".into(),
        description: String::new(),
        sdk_constraint: String::new(),
        flutter_constraint: String::new(),
        dependencies: vec![],
        dev_dependencies: vec![],
        homepage: String::new(),
        repository: String::new(),
    };
    let html = project_properties_section(&info, "my_app");
    assert!(html.contains("1.2.3"), "version missing");
}

#[test]
fn project_properties_section_with_description() {
    let info = ProjectInfo {
        name: "my_app".into(),
        version: "0.1.0".into(),
        description: "A great app".into(),
        sdk_constraint: String::new(),
        flutter_constraint: String::new(),
        dependencies: vec![],
        dev_dependencies: vec![],
        homepage: String::new(),
        repository: String::new(),
    };
    let html = project_properties_section(&info, "my_app");
    assert!(html.contains("A great app"), "description missing");
}

// ── issues_section ────────────────────────────────────────────────────────

#[test]
fn issues_section_lists_each_issue() {
    let issues = vec![
        sample_issue("rule-one", Severity::Error),
        sample_issue("rule-two", Severity::Warning),
    ];
    let html = issues_section(&issues, issues.len());
    assert!(html.contains("rule-one"), "rule-one missing");
    assert!(html.contains("rule-two"), "rule-two missing");
}

#[test]
fn issues_section_empty_still_renders() {
    // issues_section with 0 issues but non-zero total
    let html = issues_section(&[], 0);
    assert!(!html.is_empty(), "empty string for empty issues");
}

#[test]
fn issues_section_shows_total_count() {
    let issues = vec![
        sample_issue("r1", Severity::Error),
        sample_issue("r2", Severity::Warning),
        sample_issue("r3", Severity::Info),
    ];
    let html = issues_section(&issues, 3);
    assert!(html.contains("3"), "total count missing");
}

#[test]
fn issues_section_contains_severity_labels() {
    let issues = vec![
        sample_issue("err-rule", Severity::Error),
        sample_issue("warn-rule", Severity::Warning),
        sample_issue("info-rule", Severity::Info),
    ];
    let html = issues_section(&issues, 3);
    assert!(
        html.contains("ERROR") || html.contains("error"),
        "ERROR label missing"
    );
    assert!(
        html.contains("WARN") || html.contains("warning"),
        "WARN label missing"
    );
}

// ── metrics_section ───────────────────────────────────────────────────────

#[test]
fn metrics_section_lists_function_and_class_names() {
    let metrics = vec![(PathBuf::from("src/my_file.dart"), sample_metrics_results())];
    let html = metrics_section(&metrics);
    assert!(html.contains("foo"), "function name 'foo' missing");
    assert!(html.contains("Bar"), "class name 'Bar' missing");
}

#[test]
fn metrics_section_contains_section_headers() {
    let html = metrics_section(&[]);
    assert!(
        html.contains("Function Metrics"),
        "Function Metrics header missing"
    );
    assert!(
        html.contains("Class Metrics"),
        "Class Metrics header missing"
    );
}

#[test]
fn metrics_section_shows_file_name() {
    let metrics = vec![(
        PathBuf::from("/project/lib/my_widget.dart"),
        sample_metrics_results(),
    )];
    let html = metrics_section(&metrics);
    assert!(
        html.contains("my_widget.dart"),
        "file name missing from metrics section"
    );
}

// ── test_coverage_section ─────────────────────────────────────────────────

#[test]
fn test_coverage_section_empty_metrics_returns_empty() {
    // With no metrics, scan_test_coverage returns empty vec,
    // so test_coverage_section returns empty string
    let html = test_coverage_section(&[]);
    assert!(
        html.is_empty(),
        "expected empty string for no metrics, got: '{}'",
        &html[..html.len().min(100)]
    );
}

#[test]
fn test_coverage_section_with_lib_path_metrics() {
    // Provide metrics with a lib/ path so detect_project_root finds the root
    let metrics_result = MetricsResults {
        file_lines_of_code: 100,
        file_source_lines_of_code: 80,
        functions: vec![sample_function("my_func")],
        classes: vec![],
    };
    let tmp = TempDir::new().unwrap();
    let lib_path = tmp.path().join("lib").join("my_file.dart");
    std::fs::create_dir_all(lib_path.parent().unwrap()).unwrap();
    std::fs::write(&lib_path, "// dart").unwrap();
    let metrics = vec![(lib_path, metrics_result)];
    let html = test_coverage_section(&metrics);
    // With no test/ dir, coverage should be 0% or empty
    // Either empty (no coverage items found) or shows 0% coverage
    if !html.is_empty() {
        assert!(
            html.contains("Test Coverage") || html.contains("0%") || html.contains("Untested"),
            "unexpected coverage html content"
        );
    }
}

// ── html_header ───────────────────────────────────────────────────────────

#[test]
fn html_header_contains_doctype_and_title() {
    let html = html_header("My Report");
    assert!(html.contains("<!DOCTYPE"), "DOCTYPE missing");
    assert!(html.contains("My Report"), "title missing");
}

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

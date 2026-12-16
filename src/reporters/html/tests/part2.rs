use super::*;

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

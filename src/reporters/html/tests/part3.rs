use super::*;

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

#[test]
fn html_header_contains_doctype_and_title() {
    let html = html_header("My Report");
    assert!(html.contains("<!DOCTYPE"), "DOCTYPE missing");
    assert!(html.contains("My Report"), "title missing");
}

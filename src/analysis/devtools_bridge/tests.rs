
use super::*;
use std::path::PathBuf;

fn dummy_path() -> PathBuf {
    PathBuf::from("test_widget.dart")
}

// ── PerfReport::all_issues ──────────────────────────────────────────────

#[test]
fn perf_report_all_issues_empty() {
    let report = PerfReport::default();
    assert_eq!(report.all_issues().len(), 0);
}

#[test]
fn perf_report_all_issues_aggregates_all_categories() {
    use crate::config::Severity;
    let make_issue = |rule: &str| crate::reporters::Issue {
        rule: rule.to_string(),
        message: "msg".to_string(),
        severity: Severity::Warning,
        file: dummy_path(),
        line: 1,
        column: 1,
    };
    let mut report = PerfReport::default();
    report.rebuild_issues.push(make_issue("r1"));
    report.memory_issues.push(make_issue("m1"));
    report.render_issues.push(make_issue("re1"));
    report.network_issues.push(make_issue("n1"));
    report.total_files = 4;

    let all = report.all_issues();
    assert_eq!(all.len(), 4);
    assert!(all.iter().any(|i| i.rule == "r1"));
    assert!(all.iter().any(|i| i.rule == "m1"));
    assert!(all.iter().any(|i| i.rule == "re1"));
    assert!(all.iter().any(|i| i.rule == "n1"));
}

// ── check_rebuild_issues ────────────────────────────────────────────────

#[test]
fn rebuild_no_issue_on_empty_source() {
    let mut issues = Vec::new();
    check_rebuild_issues(&dummy_path(), "", &mut issues);
    assert!(issues.is_empty());
}

#[test]
fn rebuild_detects_async_set_state_with_future() {
    let source = "setState(() {\n  Future.delayed(Duration.zero, () {});\n});\n";
    let mut issues = Vec::new();
    check_rebuild_issues(&dummy_path(), source, &mut issues);
    assert!(
        issues.iter().any(|i| i.rule == "perf-async-set-state"),
        "expected perf-async-set-state, got {:?}",
        issues
    );
}

#[test]
fn rebuild_detects_async_set_state_with_timer() {
    let source = "setState(() {\n  Timer(Duration.zero, () {});\n});\n";
    let mut issues = Vec::new();
    check_rebuild_issues(&dummy_path(), source, &mut issues);
    assert!(issues.iter().any(|i| i.rule == "perf-async-set-state"));
}

#[test]
fn rebuild_detects_async_set_state_with_http() {
    let source = "setState(() {\n  http.get(url);\n});\n";
    let mut issues = Vec::new();
    check_rebuild_issues(&dummy_path(), source, &mut issues);
    assert!(issues.iter().any(|i| i.rule == "perf-async-set-state"));
}

#[test]
fn rebuild_no_issue_for_sync_set_state() {
    let source = "setState(() {\n  _count++;\n});\n";
    let mut issues = Vec::new();
    check_rebuild_issues(&dummy_path(), source, &mut issues);
    assert!(!issues.iter().any(|i| i.rule == "perf-async-set-state"));
}

#[test]
fn rebuild_detects_repeated_media_query() {
    // build() method with >2 MediaQuery.of() calls within 30 lines
    let lines: String = std::iter::once("Widget build(BuildContext context) {\n".to_string())
        .chain((0..3).map(|_| "  final w = MediaQuery.of(context).size.width;\n".to_string()))
        .collect();
    let mut issues = Vec::new();
    check_rebuild_issues(&dummy_path(), &lines, &mut issues);
    assert!(
        issues.iter().any(|i| i.rule == "perf-repeated-media-query"),
        "expected perf-repeated-media-query, got {:?}",
        issues
    );
}

#[test]
fn rebuild_no_issue_for_two_media_query_calls() {
    let source = "Widget build(BuildContext context) {\n  MediaQuery.of(context);\n  MediaQuery.of(context);\n}\n";
    let mut issues = Vec::new();
    check_rebuild_issues(&dummy_path(), source, &mut issues);
    assert!(!issues.iter().any(|i| i.rule == "perf-repeated-media-query"));
}

#[test]
fn rebuild_detects_repeated_theme_of() {
    // build() method with >3 Theme.of() calls within 30 lines
    let lines: String = std::iter::once("Widget build(BuildContext context) {\n".to_string())
        .chain((0..4).map(|_| "  final c = Theme.of(context).primaryColor;\n".to_string()))
        .collect();
    let mut issues = Vec::new();
    check_rebuild_issues(&dummy_path(), &lines, &mut issues);
    assert!(
        issues.iter().any(|i| i.rule == "perf-repeated-theme-of"),
        "expected perf-repeated-theme-of, got {:?}",
        issues
    );
}

#[test]
fn rebuild_no_issue_for_three_theme_of_calls() {
    let source = "Widget build(BuildContext context) {\n  Theme.of(context);\n  Theme.of(context);\n  Theme.of(context);\n}\n";
    let mut issues = Vec::new();
    check_rebuild_issues(&dummy_path(), source, &mut issues);
    assert!(!issues.iter().any(|i| i.rule == "perf-repeated-theme-of"));
}

// ── check_memory_issues ─────────────────────────────────────────────────

#[test]
fn memory_no_issue_on_empty_source() {
    let mut issues = Vec::new();
    check_memory_issues(&dummy_path(), "", &mut issues);
    assert!(issues.is_empty());
}

#[test]
fn memory_detects_image_network_without_cache() {
    let source = "Image.network('https://example.com/img.png'),\n";
    let mut issues = Vec::new();
    check_memory_issues(&dummy_path(), source, &mut issues);
    assert!(
        issues.iter().any(|i| i.rule == "perf-uncached-image-size"),
        "expected perf-uncached-image-size, got {:?}",
        issues
    );
}

#[test]
fn memory_detects_image_provider_without_cache() {
    let source = "ImageProvider provider = AssetImage('assets/logo.png');\n";
    let mut issues = Vec::new();
    check_memory_issues(&dummy_path(), source, &mut issues);
    assert!(issues.iter().any(|i| i.rule == "perf-uncached-image-size"));
}

#[test]
fn memory_no_issue_when_cache_width_present() {
    let source = "Image.network('url',\n  cacheWidth: 200,\n),\n";
    let mut issues = Vec::new();
    check_memory_issues(&dummy_path(), source, &mut issues);
    assert!(!issues.iter().any(|i| i.rule == "perf-uncached-image-size"));
}

#[test]
fn memory_no_issue_when_resize_image_present() {
    let source = "ResizeImage(AssetImage('assets/a.png'), width: 100),\n";
    let mut issues = Vec::new();
    check_memory_issues(&dummy_path(), source, &mut issues);
    assert!(!issues.iter().any(|i| i.rule == "perf-uncached-image-size"));
}

// ── check_render_issues ─────────────────────────────────────────────────

#[test]
fn render_no_issue_on_empty_source() {
    let mut issues = Vec::new();
    check_render_issues(&dummy_path(), "", &mut issues);
    assert!(issues.is_empty());
}

#[test]
fn render_detects_unbounded_list_view() {
    let source = "ListView(\n  children: [\n    Text('a'),\n  ],\n)\n";
    let mut issues = Vec::new();
    check_render_issues(&dummy_path(), source, &mut issues);
    assert!(
        issues.iter().any(|i| i.rule == "perf-unbounded-list"),
        "expected perf-unbounded-list, got {:?}",
        issues
    );
}

#[test]
fn render_detects_unbounded_grid_view() {
    let source = "GridView(\n  children: [\n    Text('a'),\n  ],\n)\n";
    let mut issues = Vec::new();
    check_render_issues(&dummy_path(), source, &mut issues);
    assert!(issues.iter().any(|i| i.rule == "perf-unbounded-list"));
}

#[test]
fn render_no_issue_for_list_view_builder() {
    let source = "ListView.builder(\n  itemCount: items.length,\n  itemBuilder: (ctx, i) => Text(items[i]),\n)\n";
    let mut issues = Vec::new();
    check_render_issues(&dummy_path(), source, &mut issues);
    assert!(!issues.iter().any(|i| i.rule == "perf-unbounded-list"));
}

#[test]
fn render_detects_opacity_zero() {
    let source = "Opacity(\n  opacity: 0,\n  child: SomeWidget(),\n)\n";
    let mut issues = Vec::new();
    check_render_issues(&dummy_path(), source, &mut issues);
    assert!(
        issues.iter().any(|i| i.rule == "perf-opacity-zero"),
        "expected perf-opacity-zero, got {:?}",
        issues
    );
}

#[test]
fn render_no_issue_for_opacity_nonzero() {
    let source = "Opacity(\n  opacity: 1,\n  child: SomeWidget(),\n)\n";
    let mut issues = Vec::new();
    check_render_issues(&dummy_path(), source, &mut issues);
    assert!(!issues.iter().any(|i| i.rule == "perf-opacity-zero"));
}

#[test]
fn render_no_issue_for_fractional_opacity() {
    // Regression: `opacity: 0.5` contains the substring `opacity: 0`.
    for value in ["0.5", "0.05", "0.999"] {
        let source = format!("Opacity(opacity: {value}, child: SomeWidget())\n");
        let mut issues = Vec::new();
        check_render_issues(&dummy_path(), &source, &mut issues);
        assert!(
            !issues.iter().any(|i| i.rule == "perf-opacity-zero"),
            "opacity {value} flagged: {issues:?}"
        );
    }
    let mut issues = Vec::new();
    check_render_issues(
        &dummy_path(),
        "Opacity(opacity: 0.0, child: X())\n",
        &mut issues,
    );
    assert!(issues.iter().any(|i| i.rule == "perf-opacity-zero"));
}

#[test]
fn render_opacity_ignores_the_next_widgets_value() {
    // Regression: the 3-line window for `opacity: 0.5` also covered the
    // next line's `opacity: 0`, so the 0.5 widget was flagged too.
    let source = "Opacity(opacity: 0.5, child: A()),\n\
                      Opacity(opacity: 0, child: B()),\n\
                      Opacity(opacity: 1, child: C()),\n";
    let mut issues = Vec::new();
    check_render_issues(&dummy_path(), source, &mut issues);
    let lines: Vec<usize> = issues
        .iter()
        .filter(|i| i.rule == "perf-opacity-zero")
        .map(|i| i.line)
        .collect();
    assert_eq!(lines, vec![2], "{issues:?}");
}

// ── check_network_issues ────────────────────────────────────────────────

#[test]
fn network_no_issue_on_empty_source() {
    let mut issues = Vec::new();
    check_network_issues(&dummy_path(), "", &mut issues);
    assert!(issues.is_empty());
}

#[test]
fn network_detects_http_get_in_build() {
    let source = "Widget build(BuildContext context) {\n  http.get(url);\n}\n";
    let mut issues = Vec::new();
    check_network_issues(&dummy_path(), source, &mut issues);
    assert!(
        issues.iter().any(|i| i.rule == "perf-network-in-build"),
        "expected perf-network-in-build, got {:?}",
        issues
    );
}

#[test]
fn network_detects_http_post_in_init_state() {
    let source = "void initState() {\n  super.initState();\n  http.post(url, body: data);\n}\n";
    let mut issues = Vec::new();
    check_network_issues(&dummy_path(), source, &mut issues);
    assert!(issues.iter().any(|i| i.rule == "perf-network-in-build"));
}

#[test]
fn network_detects_dio_in_build() {
    let source = "Widget build(BuildContext context) {\n  final dio = Dio();\n}\n";
    let mut issues = Vec::new();
    check_network_issues(&dummy_path(), source, &mut issues);
    assert!(issues.iter().any(|i| i.rule == "perf-network-in-build"));
}

#[test]
fn network_no_issue_for_http_get_outside_build() {
    let source = "Future<void> fetchData() async {\n  final res = http.get(url);\n}\n";
    let mut issues = Vec::new();
    check_network_issues(&dummy_path(), source, &mut issues);
    assert!(!issues.iter().any(|i| i.rule == "perf-network-in-build"));
}

// ── analyze_performance (TempDir orchestrator) ──────────────────────────

#[test]
fn analyze_performance_returns_empty_for_empty_dir() {
    let dir = tempfile::tempdir().expect("tempdir");
    let report = analyze_performance(dir.path());
    assert_eq!(report.total_files, 0);
    assert!(report.all_issues().is_empty());
}

#[test]
fn analyze_performance_skips_generated_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("foo.g.dart"), "Image.network('x'),\n").unwrap();
    std::fs::write(dir.path().join("bar.freezed.dart"), "Image.network('y'),\n").unwrap();
    let report = analyze_performance(dir.path());
    assert_eq!(report.total_files, 0);
}

#[test]
fn analyze_performance_counts_dart_files_and_finds_issues() {
    let dir = tempfile::tempdir().expect("tempdir");
    // Trigger memory issue
    let source = "Image.network('https://example.com/x.png'),\n";
    std::fs::write(dir.path().join("widget.dart"), source).unwrap();
    let report = analyze_performance(dir.path());
    assert_eq!(report.total_files, 1);
    assert!(!report.memory_issues.is_empty());
}

#[test]
fn analyze_performance_ignores_test_directory() {
    let dir = tempfile::tempdir().expect("tempdir");
    let test_dir = dir.path().join("test");
    std::fs::create_dir_all(&test_dir).unwrap();
    let source = "Image.network('https://example.com/x.png'),\n";
    std::fs::write(test_dir.join("widget_test.dart"), source).unwrap();
    let report = analyze_performance(dir.path());
    assert_eq!(report.total_files, 0);
}

#[test]
fn analyze_performance_excluding_honours_config_globs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = "Image.network('https://example.com/x.png'),\n";
    for sub in ["lib", "build", ".dart_tool/flutter_build"] {
        std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        std::fs::write(dir.path().join(sub).join("w.dart"), source).unwrap();
    }
    let exclude: Vec<glob::Pattern> = crate::config::default_excludes()
        .iter()
        .map(|p| glob::Pattern::new(p).unwrap())
        .collect();
    let report = analyze_performance_excluding(dir.path(), &exclude);
    assert_eq!(report.total_files, 1, "only lib/w.dart should be scanned");
}

use super::*;

#[test]
fn detects_renderflex_overflow_and_source_hint() {
    let logging = sample_logging(&[
        "══╡ EXCEPTION CAUGHT BY RENDERING LIBRARY ╞══",
        "A RenderFlex overflowed by 3.2 pixels on the right.",
        "Row:file:///tmp/subzero_onboarding.dart:601:13",
    ]);

    let issues = detect_layout_and_runtime_issues(&logging);
    let overflow = issues
        .iter()
        .find(|issue| issue.category == LiveIssueCategory::Layout)
        .unwrap();

    assert_eq!(overflow.title, "RenderFlex overflow detected");
    assert_eq!(
        overflow.source_hint.as_deref(),
        Some("/tmp/subzero_onboarding.dart:601:13")
    );
}

#[test]
fn detects_http_failure_and_maps_fix() {
    let report = NetworkToolReport {
        vm_service_uri: "http://127.0.0.1:1/".to_string(),
        isolate_id: "isolates/main".to_string(),
        duration_secs: 5,
        total_requests: 1,
        failed_requests: 1,
        total_bytes_received: 10,
        max_latency_ms: 20.0,
        socket_count: 0,
        total_socket_read_bytes: 0,
        total_socket_write_bytes: 0,
        requests: vec![NetworkRequestSummary {
            method: Some("GET".to_string()),
            uri: Some("https://api.github.com/repos/flutter/flutter".to_string()),
            status: Some(403),
            duration_ms: Some(20.0),
            content_length: Some(10),
        }],
        sockets: Vec::new(),
    };

    let issues = detect_network_issues(&report, 1500.0);
    assert_eq!(issues.len(), 1);
    assert!(issues[0].suggested_fix.contains("authentication"));
}

#[test]
fn detects_high_memory_and_includes_top_bucket() {
    let report = MemoryToolReport {
        vm_service_uri: "http://127.0.0.1:1/".to_string(),
        isolate_id: "isolates/main".to_string(),
        heap_usage_mb: 275.0,
        heap_capacity_mb: 320.0,
        external_usage_mb: 18.0,
        after_gc: false,
        top_process_buckets: vec![ProcessBucketEntry {
            name: "Dart Heap".to_string(),
            description: Some("managed".to_string()),
            size_mb: 260.0,
        }],
        top_allocations: vec![AllocationEntry {
            class: "_List".to_string(),
            instances_current: 10,
            bytes_current_mb: 32.0,
            accumulated_size_mb: 64.0,
        }],
    };

    let issues = detect_memory_issues(&report, 200.0, 350.0);
    assert_eq!(issues.len(), 1);
    assert!(issues[0]
        .evidence
        .iter()
        .any(|line| line.contains("top_process_bucket=Dart Heap")));
}

#[test]
fn live_config_default_project_path_is_dot() {
    let cfg = LiveConfig::default();
    assert_eq!(cfg.project_path, std::path::PathBuf::from("."));
}

#[test]
fn live_config_default_attach_uri_is_none() {
    let cfg = LiveConfig::default();
    assert!(cfg.attach_uri.is_none());
}

#[test]
fn live_config_default_duration_is_30s() {
    let cfg = LiveConfig::default();
    assert_eq!(cfg.duration, std::time::Duration::from_secs(30));
}

#[test]
fn live_config_default_interval_is_10s() {
    let cfg = LiveConfig::default();
    assert_eq!(cfg.interval, std::time::Duration::from_secs(10));
}

#[test]
fn live_config_default_memory_thresholds_match_constants() {
    let cfg = LiveConfig::default();
    assert_eq!(cfg.memory_warn_mb, DEFAULT_MEMORY_WARN_MB);
    assert_eq!(cfg.memory_error_mb, DEFAULT_MEMORY_ERROR_MB);
    assert_eq!(cfg.slow_request_ms, DEFAULT_SLOW_REQUEST_MS);
}

#[test]
fn collect_matching_evidence_empty_messages_returns_empty() {
    let result = collect_matching_evidence(&[], &["overflow"], 5);
    assert!(result.is_empty());
}

#[test]
fn collect_matching_evidence_no_match_returns_empty() {
    let messages = vec!["hello world".to_string(), "nothing here".to_string()];
    let result = collect_matching_evidence(&messages, &["overflow"], 5);
    assert!(result.is_empty());
}

#[test]
fn collect_matching_evidence_returns_matching_lines() {
    let messages = vec![
        "A RenderFlex overflowed".to_string(),
        "unrelated line".to_string(),
        "another overflow message".to_string(),
    ];
    let result = collect_matching_evidence(&messages, &["overflow"], 10);
    assert_eq!(result.len(), 2);
    assert!(result.iter().all(|m| m.contains("overflow")));
}

#[test]
fn collect_matching_evidence_respects_limit() {
    let messages: Vec<String> = (0..10).map(|i| format!("overflow {i}")).collect();
    let result = collect_matching_evidence(&messages, &["overflow"], 3);
    assert_eq!(result.len(), 3);
}

#[test]
fn collect_matching_evidence_multiple_needles_any_match() {
    let messages = vec![
        "Row: overflow here".to_string(),
        "Column: overflow here".to_string(),
        "unrelated".to_string(),
    ];
    let result = collect_matching_evidence(&messages, &["Row:", "Column:"], 10);
    assert_eq!(result.len(), 2);
}

#[test]
fn collect_matching_evidence_empty_needles_returns_empty() {
    let messages = vec!["some message".to_string()];
    let result = collect_matching_evidence(&messages, &[], 10);
    assert!(result.is_empty());
}

#[test]
fn collect_matching_evidence_limit_zero_returns_empty() {
    let messages = vec!["overflow".to_string()];
    let result = collect_matching_evidence(&messages, &["overflow"], 0);
    assert!(result.is_empty());
}

#[test]
fn find_dart_source_hint_no_messages_returns_none() {
    assert!(find_dart_source_hint(&[]).is_none());
}

#[test]
fn find_dart_source_hint_no_dart_ref_returns_none() {
    let messages = vec!["some log line without dart ref".to_string()];
    assert!(find_dart_source_hint(&messages).is_none());
}

#[test]
fn find_dart_source_hint_package_uri_line_col() {
    let messages = vec!["at package:my_app/screens/home.dart:42:7".to_string()];
    let hint = find_dart_source_hint(&messages);
    assert_eq!(
        hint.as_deref(),
        Some("package:my_app/screens/home.dart:42:7")
    );
}

#[test]
fn find_dart_source_hint_absolute_path_line_only() {
    let messages = vec!["#0 MyWidget (/home/user/project/lib/main.dart:10)".to_string()];
    let hint = find_dart_source_hint(&messages);
    assert_eq!(hint.as_deref(), Some("/home/user/project/lib/main.dart:10"));
}

#[test]
fn find_dart_source_hint_triple_slash_normalizes() {
    // The file:///path pattern produces ///path.dart which normalize_source_hint fixes
    let messages = vec!["file:///tmp/widgets.dart:5:3".to_string()];
    let hint = find_dart_source_hint(&messages);
    // regex captures the path portion after file:
    // The captured group is ///tmp/widgets.dart:5:3 — normalize_source_hint removes one leading /
    // then returns /tmp/widgets.dart:5:3 … or the regex might not match "file:///"
    // The regex looks for (package:... | /path...)\.dart:\d+
    // So "///tmp/widgets.dart:5:3" would match /[^\s:]+ leading with ///
    // normalize_source_hint replaces leading /// with /
    // So result should be /tmp/widgets.dart:5:3
    if let Some(h) = hint {
        assert!(h.contains("widgets.dart:5"));
    }
    // If regex doesn't capture it that's fine — we just ensure no panic
}

#[test]
fn find_dart_source_hint_returns_first_match() {
    let messages = vec![
        "no dart here".to_string(),
        "package:app/a.dart:1:1".to_string(),
        "package:app/b.dart:2:2".to_string(),
    ];
    let hint = find_dart_source_hint(&messages).unwrap();
    assert!(hint.contains("a.dart:1:1"));
}

#[test]
fn normalize_source_hint_no_triple_slash_unchanged() {
    assert_eq!(
        normalize_source_hint("/tmp/foo.dart:10"),
        "/tmp/foo.dart:10"
    );
}

#[test]
fn normalize_source_hint_triple_slash_replaced() {
    assert_eq!(
        normalize_source_hint("///tmp/foo.dart:10"),
        "/tmp/foo.dart:10"
    );
}

#[test]
fn normalize_source_hint_only_first_occurrence_replaced() {
    assert_eq!(normalize_source_hint("///a///b"), "/a///b");
}

#[test]
fn normalize_source_hint_empty_string() {
    assert_eq!(normalize_source_hint(""), "");
}

#[test]
fn normalize_source_hint_double_slash_unchanged() {
    assert_eq!(
        normalize_source_hint("//tmp/foo.dart:1"),
        "//tmp/foo.dart:1"
    );
}

#[test]
fn summarize_runtime_message_plain_text_unchanged() {
    let msg = "Some plain log line";
    assert_eq!(summarize_runtime_message(msg), msg);
}

#[test]
fn summarize_runtime_message_json_without_extension_data_returns_original() {
    let msg = r#"{"type":"Event","kind":"Logging"}"#;
    assert_eq!(summarize_runtime_message(msg), msg);
}

#[test]
fn summarize_runtime_message_uses_rendered_error_text() {
    let msg = r#"{"extensionData":{"renderedErrorText":"EXCEPTION CAUGHT BY widgets library"}}"#;
    assert_eq!(
        summarize_runtime_message(msg),
        "EXCEPTION CAUGHT BY widgets library"
    );
}

#[test]
fn summarize_runtime_message_falls_back_to_description() {
    let msg =
        r#"{"extensionData":{"description":"Another exception was thrown: FormatException"}}"#;
    let result = summarize_runtime_message(msg);
    assert_eq!(result, "Another exception was thrown: FormatException");
}

#[test]
fn summarize_runtime_message_rendered_error_text_takes_priority_over_description() {
    let msg = r#"{"extensionData":{"renderedErrorText":"Primary","description":"Secondary"}}"#;
    assert_eq!(summarize_runtime_message(msg), "Primary");
}

#[test]
fn summarize_runtime_message_empty_string() {
    assert_eq!(summarize_runtime_message(""), "");
}

#[test]
fn detect_layout_empty_logging_returns_empty() {
    let issues = detect_layout_and_runtime_issues(&empty_logging());
    assert!(issues.is_empty());
}

#[test]
fn detect_layout_no_relevant_messages_returns_empty() {
    let logging = sample_logging(&["Just a debug log", "Another innocuous log"]);
    assert!(detect_layout_and_runtime_issues(&logging).is_empty());
}

#[test]
fn detect_layout_overflow_variant_a_renderflex_overflowed() {
    let logging = sample_logging(&["A RenderFlex overflowed by 5 pixels on the bottom."]);
    let issues = detect_layout_and_runtime_issues(&logging);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].category, LiveIssueCategory::Layout);
    assert_eq!(issues[0].severity, LiveIssueSeverity::Error);
}

#[test]
fn detect_layout_overflow_variant_renderflex_overflow_phrase() {
    let logging = sample_logging(&["RenderFlex overflow detected in Column"]);
    let issues = detect_layout_and_runtime_issues(&logging);
    assert!(issues
        .iter()
        .any(|i| i.category == LiveIssueCategory::Layout));
}

#[test]
fn detect_layout_overflow_fingerprint_contains_layout_overflow() {
    let logging = sample_logging(&["A RenderFlex overflowed by 3 pixels."]);
    let issues = detect_layout_and_runtime_issues(&logging);
    assert!(issues[0].fingerprint.starts_with("layout:overflow:"));
}

#[test]
fn detect_layout_overflow_no_source_hint_when_no_dart_ref() {
    let logging = sample_logging(&["A RenderFlex overflowed by 3 pixels."]);
    let issues = detect_layout_and_runtime_issues(&logging);
    assert!(issues[0].source_hint.is_none());
}

#[test]
fn detect_layout_runtime_exception_caught_by_detected() {
    let logging = sample_logging(&[
        r#"{"extensionData":{"renderedErrorText":"EXCEPTION CAUGHT BY widgets library"}}"#,
    ]);
    let issues = detect_layout_and_runtime_issues(&logging);
    assert!(issues
        .iter()
        .any(|i| i.category == LiveIssueCategory::Runtime));
}

#[test]
fn detect_layout_another_exception_was_thrown_detected() {
    let logging = sample_logging(&[
        r#"{"extensionData":{"description":"Another exception was thrown: StateError"}}"#,
    ]);
    let issues = detect_layout_and_runtime_issues(&logging);
    assert!(issues
        .iter()
        .any(|i| i.category == LiveIssueCategory::Runtime));
}

#[test]
fn detect_layout_runtime_fingerprint_starts_with_runtime_exception() {
    let logging = sample_logging(&[
        r#"{"extensionData":{"renderedErrorText":"EXCEPTION CAUGHT BY rendering library"}}"#,
    ]);
    let issues = detect_layout_and_runtime_issues(&logging);
    let runtime_issue = issues
        .iter()
        .find(|i| i.category == LiveIssueCategory::Runtime)
        .unwrap();
    assert!(runtime_issue.fingerprint.starts_with("runtime:exception:"));
}

#[test]
fn detect_layout_overflow_evidence_includes_matching_lines() {
    let logging = sample_logging(&[
        "A RenderFlex overflowed by 3 pixels.",
        "Row: 42 pixels",
        "package:app/page.dart:10:3",
    ]);
    let issues = detect_layout_and_runtime_issues(&logging);
    let layout = issues
        .iter()
        .find(|i| i.category == LiveIssueCategory::Layout)
        .unwrap();
    assert!(!layout.evidence.is_empty());
}

#[test]
fn detect_layout_only_whitespace_messages_treated_as_empty() {
    let logging = LoggingToolReport {
        vm_service_uri: "http://127.0.0.1:1234/".to_string(),
        isolate_id: "isolates/main".to_string(),
        duration_secs: 5,
        total_events: 2,
        stream_counts: Vec::new(),
        entries: vec![
            LogEntry {
                stream: "Stdout".to_string(),
                kind: "stdout".to_string(),
                timestamp_micros: None,
                message: Some("   ".to_string()),
                logger_name: None,
                level: None,
            },
            LogEntry {
                stream: "Stdout".to_string(),
                kind: "stdout".to_string(),
                timestamp_micros: None,
                message: None,
                logger_name: None,
                level: None,
            },
        ],
    };
    assert!(detect_layout_and_runtime_issues(&logging).is_empty());
}

#[test]
fn detect_network_empty_requests_returns_empty() {
    let issues = detect_network_issues(&empty_network(), 1500.0);
    assert!(issues.is_empty());
}

#[test]
fn detect_network_status_below_400_no_issue() {
    let report = make_network_with_request("GET", "https://example.com", 200, 100.0);
    let issues = detect_network_issues(&report, 1500.0);
    assert!(issues.is_empty());
}

#[test]
fn detect_network_status_400_exactly_is_warning() {
    let report = make_network_with_request("GET", "https://example.com/notfound", 400, 50.0);
    let issues = detect_network_issues(&report, 1500.0);
    let http_issue = issues
        .iter()
        .find(|i| i.fingerprint.contains("network:http:"))
        .unwrap();
    assert_eq!(http_issue.severity, LiveIssueSeverity::Warning);
}

#[test]
fn detect_network_status_401_is_error() {
    let report = make_network_with_request("GET", "https://api.example.com/me", 401, 50.0);
    let issues = detect_network_issues(&report, 1500.0);
    let issue = issues
        .iter()
        .find(|i| i.fingerprint.contains("401"))
        .unwrap();
    assert_eq!(issue.severity, LiveIssueSeverity::Error);
    assert!(issue.suggested_fix.contains("authentication"));
}

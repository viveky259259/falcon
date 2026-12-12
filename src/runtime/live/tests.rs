use super::*;
use crate::runtime::tools::{AllocationEntry, LogEntry, NetworkRequestSummary, ProcessBucketEntry};

mod part2;
mod part3;

fn sample_logging(messages: &[&str]) -> LoggingToolReport {
    LoggingToolReport {
        vm_service_uri: "http://127.0.0.1:1234/abc=/".to_string(),
        isolate_id: "isolates/main".to_string(),
        duration_secs: 5,
        total_events: messages.len(),
        stream_counts: Vec::new(),
        entries: messages
            .iter()
            .enumerate()
            .map(|(index, message)| LogEntry {
                stream: "Stdout".to_string(),
                kind: "stdout".to_string(),
                timestamp_micros: Some(index as i64),
                message: Some((*message).to_string()),
                logger_name: None,
                level: None,
            })
            .collect(),
    }
}

// ── Helper builders ──────────────────────────────────────────────────────

fn empty_logging() -> LoggingToolReport {
    sample_logging(&[])
}

fn make_memory(heap_mb: f64) -> MemoryToolReport {
    MemoryToolReport {
        vm_service_uri: "http://127.0.0.1:1/".to_string(),
        isolate_id: "isolates/main".to_string(),
        heap_usage_mb: heap_mb,
        heap_capacity_mb: heap_mb + 50.0,
        external_usage_mb: 5.0,
        after_gc: false,
        top_process_buckets: Vec::new(),
        top_allocations: Vec::new(),
    }
}

fn make_network_with_request(
    method: &str,
    uri: &str,
    status: i64,
    duration_ms: f64,
) -> NetworkToolReport {
    NetworkToolReport {
        vm_service_uri: "http://127.0.0.1:1/".to_string(),
        isolate_id: "isolates/main".to_string(),
        duration_secs: 5,
        total_requests: 1,
        failed_requests: 0,
        total_bytes_received: 0,
        max_latency_ms: duration_ms,
        socket_count: 0,
        total_socket_read_bytes: 0,
        total_socket_write_bytes: 0,
        requests: vec![NetworkRequestSummary {
            method: Some(method.to_string()),
            uri: Some(uri.to_string()),
            status: Some(status),
            duration_ms: Some(duration_ms),
            content_length: None,
        }],
        sockets: Vec::new(),
    }
}

fn empty_network() -> NetworkToolReport {
    NetworkToolReport {
        vm_service_uri: "http://127.0.0.1:1/".to_string(),
        isolate_id: "isolates/main".to_string(),
        duration_secs: 5,
        total_requests: 0,
        failed_requests: 0,
        total_bytes_received: 0,
        max_latency_ms: 0.0,
        socket_count: 0,
        total_socket_read_bytes: 0,
        total_socket_write_bytes: 0,
        requests: Vec::new(),
        sockets: Vec::new(),
    }
}

// ── LiveConfig::default ───────────────────────────────────────────────────

// ── collect_matching_evidence ─────────────────────────────────────────────

// ── find_dart_source_hint ─────────────────────────────────────────────────

// ── normalize_source_hint ─────────────────────────────────────────────────

// ── summarize_runtime_message ─────────────────────────────────────────────

// ── detect_layout_and_runtime_issues ─────────────────────────────────────

// ── detect_network_issues ─────────────────────────────────────────────────

#[test]
fn detect_network_status_503_is_error() {
    let report = make_network_with_request("GET", "https://api.example.com/svc", 503, 50.0);
    let issues = detect_network_issues(&report, 1500.0);
    let issue = issues
        .iter()
        .find(|i| i.fingerprint.contains("503"))
        .unwrap();
    assert_eq!(issue.severity, LiveIssueSeverity::Error);
}

#[test]
fn detect_network_slow_request_above_threshold_creates_issue() {
    let report = make_network_with_request("GET", "https://api.example.com/slow", 200, 2000.0);
    let issues = detect_network_issues(&report, 1500.0);
    let slow_issue = issues
        .iter()
        .find(|i| i.fingerprint.contains("network:slow:"))
        .unwrap();
    assert_eq!(slow_issue.severity, LiveIssueSeverity::Warning);
    assert!(slow_issue.summary.contains("2000.00 ms"));
}

#[test]
fn detect_network_slow_request_exactly_at_threshold_creates_issue() {
    let report = make_network_with_request("GET", "https://api.example.com/edge", 200, 1500.0);
    let issues = detect_network_issues(&report, 1500.0);
    assert!(issues
        .iter()
        .any(|i| i.fingerprint.contains("network:slow:")));
}

#[test]
fn detect_network_slow_request_below_threshold_no_slow_issue() {
    let report = make_network_with_request("GET", "https://api.example.com/fast", 200, 1499.9);
    let issues = detect_network_issues(&report, 1500.0);
    assert!(!issues
        .iter()
        .any(|i| i.fingerprint.contains("network:slow:")));
}

#[test]
fn detect_network_both_error_status_and_slow_creates_two_issues() {
    let report = make_network_with_request("POST", "https://api.example.com/heavy", 500, 3000.0);
    let issues = detect_network_issues(&report, 1500.0);
    assert_eq!(issues.len(), 2);
}

#[test]
fn detect_network_fingerprint_contains_uri() {
    let uri = "https://api.example.com/repos";
    let report = make_network_with_request("GET", uri, 404, 50.0);
    let issues = detect_network_issues(&report, 1500.0);
    assert!(issues[0].fingerprint.contains(uri));
}

#[test]
fn detect_network_no_status_skips_status_check() {
    let report = NetworkToolReport {
        vm_service_uri: "http://127.0.0.1:1/".to_string(),
        isolate_id: "isolates/main".to_string(),
        duration_secs: 5,
        total_requests: 1,
        failed_requests: 0,
        total_bytes_received: 0,
        max_latency_ms: 100.0,
        socket_count: 0,
        total_socket_read_bytes: 0,
        total_socket_write_bytes: 0,
        requests: vec![NetworkRequestSummary {
            method: Some("GET".to_string()),
            uri: Some("https://example.com/".to_string()),
            status: None,
            duration_ms: Some(100.0),
            content_length: None,
        }],
        sockets: Vec::new(),
    };
    // No status => no http error; duration 100ms < 1500ms threshold => no slow issue
    let issues = detect_network_issues(&report, 1500.0);
    assert!(issues.is_empty());
}

#[test]
fn detect_network_no_uri_uses_unknown_fallback() {
    let report = NetworkToolReport {
        vm_service_uri: "http://127.0.0.1:1/".to_string(),
        isolate_id: "isolates/main".to_string(),
        duration_secs: 5,
        total_requests: 1,
        failed_requests: 1,
        total_bytes_received: 0,
        max_latency_ms: 100.0,
        socket_count: 0,
        total_socket_read_bytes: 0,
        total_socket_write_bytes: 0,
        requests: vec![NetworkRequestSummary {
            method: Some("GET".to_string()),
            uri: None,
            status: Some(500),
            duration_ms: Some(100.0),
            content_length: None,
        }],
        sockets: Vec::new(),
    };
    let issues = detect_network_issues(&report, 1500.0);
    assert!(issues.iter().any(|i| i.fingerprint.contains("<unknown>")));
}

// ── detect_memory_issues ──────────────────────────────────────────────────

#[test]
fn detect_memory_below_warn_threshold_no_issue() {
    let report = make_memory(100.0);
    assert!(detect_memory_issues(&report, 200.0, 350.0).is_empty());
}

#[test]
fn detect_memory_exactly_at_warn_threshold_is_warning() {
    let report = make_memory(200.0);
    let issues = detect_memory_issues(&report, 200.0, 350.0);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, LiveIssueSeverity::Warning);
}

#[test]
fn detect_memory_above_warn_below_error_is_warning() {
    let report = make_memory(250.0);
    let issues = detect_memory_issues(&report, 200.0, 350.0);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, LiveIssueSeverity::Warning);
}

#[test]
fn detect_memory_exactly_at_error_threshold_is_error() {
    let report = make_memory(350.0);
    let issues = detect_memory_issues(&report, 200.0, 350.0);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, LiveIssueSeverity::Error);
}

#[test]
fn detect_memory_above_error_threshold_is_error() {
    let report = make_memory(400.0);
    let issues = detect_memory_issues(&report, 200.0, 350.0);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, LiveIssueSeverity::Error);
}

#[test]
fn detect_memory_fingerprint_contains_floored_heap() {
    let report = make_memory(275.7);
    let issues = detect_memory_issues(&report, 200.0, 350.0);
    assert!(issues[0].fingerprint.starts_with("memory:heap:275"));
}

#[test]
fn detect_memory_evidence_always_includes_heap_usage() {
    let report = make_memory(250.0);
    let issues = detect_memory_issues(&report, 200.0, 350.0);
    assert!(issues[0]
        .evidence
        .iter()
        .any(|e| e.starts_with("heap_usage_mb=")));
}

#[test]
fn detect_memory_no_top_bucket_evidence_omits_top_process_bucket() {
    let report = make_memory(250.0); // top_process_buckets is empty
    let issues = detect_memory_issues(&report, 200.0, 350.0);
    assert!(!issues[0]
        .evidence
        .iter()
        .any(|e| e.starts_with("top_process_bucket=")));
}

#[test]
fn detect_memory_top_bucket_with_description_included_in_evidence() {
    let mut report = make_memory(250.0);
    report.top_process_buckets.push(ProcessBucketEntry {
        name: "Image Cache".to_string(),
        description: Some("decoded bitmaps".to_string()),
        size_mb: 50.0,
    });
    let issues = detect_memory_issues(&report, 200.0, 350.0);
    assert!(issues[0]
        .evidence
        .iter()
        .any(|e| e.contains("Image Cache") && e.contains("decoded bitmaps")));
}

#[test]
fn detect_memory_top_bucket_without_description_still_in_evidence() {
    let mut report = make_memory(250.0);
    report.top_process_buckets.push(ProcessBucketEntry {
        name: "Native Heap".to_string(),
        description: None,
        size_mb: 30.0,
    });
    let issues = detect_memory_issues(&report, 200.0, 350.0);
    assert!(issues[0].evidence.iter().any(|e| e.contains("Native Heap")));
}

// ── suggested_fix_for_status ──────────────────────────────────────────────

#[test]
fn suggested_fix_for_status_401_auth() {
    assert!(suggested_fix_for_status(401).contains("authentication"));
}

#[test]
fn suggested_fix_for_status_403_auth() {
    assert!(suggested_fix_for_status(403).contains("authentication"));
}

#[test]
fn suggested_fix_for_status_404_endpoint() {
    assert!(suggested_fix_for_status(404).contains("endpoint"));
}

#[test]
fn suggested_fix_for_status_429_rate_limited() {
    assert!(suggested_fix_for_status(429).contains("rate-limited"));
}

#[test]
fn suggested_fix_for_status_500_server_side() {
    assert!(suggested_fix_for_status(500).contains("server-side"));
}

#[test]
fn suggested_fix_for_status_599_server_side() {
    assert!(suggested_fix_for_status(599).contains("server-side"));
}

#[test]
fn suggested_fix_for_status_other_generic_message() {
    let fix = suggested_fix_for_status(422);
    assert!(fix.contains("request construction") || fix.contains("Inspect"));
}

// ── detect_issues (integration of all sub-detectors) ─────────────────────

#[test]
fn detect_issues_all_clean_returns_empty() {
    let memory = make_memory(50.0);
    let network = empty_network();
    let logging = empty_logging();
    let issues = detect_issues(
        std::path::Path::new("/nonexistent/path"),
        &memory,
        &network,
        &logging,
        200.0,
        350.0,
        1500.0,
    );
    assert!(issues.is_empty());
}

#[test]
fn detect_issues_memory_warn_found() {
    let memory = make_memory(250.0);
    let network = empty_network();
    let logging = empty_logging();
    let issues = detect_issues(
        std::path::Path::new("/nonexistent/path"),
        &memory,
        &network,
        &logging,
        200.0,
        350.0,
        1500.0,
    );
    assert!(issues
        .iter()
        .any(|i| i.category == LiveIssueCategory::Memory));
}

#[test]
fn detect_issues_network_error_found() {
    let memory = make_memory(50.0);
    let network = make_network_with_request("GET", "https://example.com", 500, 50.0);
    let logging = empty_logging();
    let issues = detect_issues(
        std::path::Path::new("/nonexistent/path"),
        &memory,
        &network,
        &logging,
        200.0,
        350.0,
        1500.0,
    );
    assert!(issues
        .iter()
        .any(|i| i.category == LiveIssueCategory::Network));
}

#[test]
fn detect_issues_layout_overflow_found() {
    let memory = make_memory(50.0);
    let network = empty_network();
    let logging = sample_logging(&["A RenderFlex overflowed by 3 pixels."]);
    let issues = detect_issues(
        std::path::Path::new("/nonexistent/path"),
        &memory,
        &network,
        &logging,
        200.0,
        350.0,
        1500.0,
    );
    assert!(issues
        .iter()
        .any(|i| i.category == LiveIssueCategory::Layout));
}

#[test]
fn detect_issues_source_hint_not_set_when_no_project_match() {
    // With a nonexistent path, infer_project_source_hint should fail and leave source_hint None
    let memory = make_memory(250.0);
    let network = empty_network();
    let logging = empty_logging();
    let issues = detect_issues(
        std::path::Path::new("/nonexistent/path"),
        &memory,
        &network,
        &logging,
        200.0,
        350.0,
        1500.0,
    );
    // Memory issues have no extractable class name matching the pattern,
    // so source_hint stays None.
    let memory_issue = issues
        .iter()
        .find(|i| i.category == LiveIssueCategory::Memory)
        .unwrap();
    assert!(memory_issue.source_hint.is_none());
}

// ── infer_project_source_hint (indirect via detect_issues) ───────────────

#[test]
fn infer_project_source_hint_returns_none_for_nonexistent_path() {
    // Path doesn't exist so rg call should fail → None
    let result = infer_project_source_hint(
        std::path::Path::new("/nonexistent_path_xyz"),
        "UserService failed to load",
    );
    assert!(result.is_none());
}

#[test]
fn infer_project_source_hint_returns_none_when_no_pattern_in_summary() {
    // Summary has no Service/Controller/ViewModel pattern
    let result = infer_project_source_hint(
        std::path::Path::new("."),
        "A RenderFlex overflowed by 3 pixels on the right.",
    );
    assert!(result.is_none());
}

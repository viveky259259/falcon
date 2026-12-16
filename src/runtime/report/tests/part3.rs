//! Tests for measured and unmeasured rendering and network dimensions.

use super::*;

// ── network measurement tests ─────────────────────────────────────────

fn capture(enabled: bool, reads_ok: u32, read_failures: u32) -> NetworkCapture {
    NetworkCapture {
        http_logging_enabled: enabled,
        socket_profiling_enabled: enabled,
        enable_error: (!enabled).then(|| "Unknown method".to_string()),
        http_reads_ok: reads_ok,
        http_read_failures: read_failures,
        last_read_error: (read_failures > 0).then(|| "timed out".to_string()),
        socket_profile: Some(json!({"sockets": []})),
    }
}

fn snap_with_http(profile: serde_json::Value) -> RuntimeSnapshot {
    let mut snap = snap_with(json!({"traceEvents": []}), json!({}));
    snap.http_profile = profile;
    snap
}

#[test]
fn measured_network_with_no_requests_scores_100_without_notice() {
    let snaps = vec![snap_with_http(json!({"requests": []}))];
    let report = build_report_with_network(&snaps, &default_thresholds(), &capture(true, 1, 0));
    assert!(report.network.measured);
    assert_eq!(report.network.total_requests, 0);
    assert_eq!(report.network.socket_count, Some(0));
    assert_eq!(report.scores.network, Some(100));
    assert!(report.issues.iter().all(|i| i.category != "Network"));
}

#[test]
fn network_not_measured_when_profiling_could_not_be_enabled() {
    let snaps = vec![snap_with_http(serde_json::Value::Null)];
    let report = build_report_with_network(&snaps, &default_thresholds(), &capture(false, 0, 0));
    assert_eq!(report.scores.network, None);
    let notice = report
        .issues
        .iter()
        .find(|i| i.category == "Network")
        .expect("a notice explains why");
    assert_eq!(notice.severity, RuntimeSeverity::Info);
    assert!(notice
        .detail
        .contains("HTTP profiling could not be enabled (Unknown method)."));
}

#[test]
fn network_not_measured_when_every_read_failed() {
    let snaps = vec![snap_with_http(serde_json::Value::Null)];
    let report = build_report_with_network(&snaps, &default_thresholds(), &capture(true, 0, 3));
    assert_eq!(report.scores.network, None);
    assert!(!report.network.measured);
    let reason = report.network.not_measured_reason.clone().unwrap();
    assert!(reason.contains("3 of 3 reads failed"), "{reason}");
}

#[test]
fn overall_renormalizes_without_network() {
    let scores = RuntimeScores {
        memory: 80,
        rendering: Some(60),
        network: None,
        cpu: 100,
        stability: 100,
    };
    // (80*25 + 60*30 + 100*15 + 100*15) / 85 = 6800 / 85 = 80
    assert_eq!(scores.overall(), 80);
    // A measured 100 would have lifted it: 8300 / 100 = 83.
    let with_network = RuntimeScores {
        network: Some(100),
        ..scores
    };
    assert_eq!(with_network.overall(), 83);
}

#[test]
fn overall_all_100_without_network_is_100() {
    let scores = RuntimeScores {
        memory: 100,
        rendering: Some(100),
        network: None,
        cpu: 100,
        stability: 100,
    };
    assert_eq!(scores.overall(), 100);
}

#[test]
fn overall_renormalizes_without_rendering() {
    let scores = RuntimeScores {
        memory: 80,
        rendering: None,
        network: Some(40),
        cpu: 100,
        stability: 100,
    };
    // (80*25 + 100*15 + 100*15 + 40*15) / 70 = 5600 / 70 = 80
    assert_eq!(scores.overall(), 80);
}

#[test]
fn no_frames_means_rendering_not_measured() {
    let report = build_report(
        &[snap_with_rendering(0, 0, 0.0, 0.0)],
        &default_thresholds(),
    );
    assert_eq!(report.scores.rendering, None);
    let notice = report
        .issues
        .iter()
        .find(|i| i.title == "Rendering not measured")
        .expect("a not-measured notice");
    assert_eq!(notice.severity, RuntimeSeverity::Info);
    assert!(notice.detail.contains("hidden or minimized"));
}

#[test]
fn frames_drawn_means_rendering_is_scored() {
    let report = build_report(
        &[snap_with_rendering(60, 0, 4.0, 6.0)],
        &default_thresholds(),
    );
    assert_eq!(report.scores.rendering, Some(100));
    assert!(report.issues.iter().all(|i| i.category != "Rendering"));
}

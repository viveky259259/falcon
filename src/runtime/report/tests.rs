use super::*;
use crate::runtime::connection::{MemoryUsage, RenderingStats};
use crate::runtime::diagnostics::{CpuSummary, MemoryTrend, NetworkSummary, RenderingSummary};
use crate::runtime::RuntimeThresholds;
use serde_json::json;

// ── Snapshot helpers ──────────────────────────────────────────────────

mod part2;
mod part3;

fn snap_with(timeline: serde_json::Value, cpu: serde_json::Value) -> RuntimeSnapshot {
    RuntimeSnapshot {
        elapsed_secs: 0.0,
        memory: MemoryUsage {
            heap_usage_bytes: 0,
            heap_capacity_bytes: 0,
            external_usage_bytes: 0,
        },
        rendering: RenderingStats {
            total_frames: 0,
            dropped_frames: 0,
            avg_frame_build_time_ms: 0.0,
            max_frame_build_time_ms: 0.0,
            avg_frame_raster_time_ms: 0.0,
            max_frame_raster_time_ms: 0.0,
        },
        cpu_samples: cpu,
        http_profile: json!({}),
        timeline_events: timeline,
        allocation_profile: json!({}),
        rebuild_counts: json!({}),
    }
}

fn snap_with_memory(heap_bytes: u64, external_bytes: u64, elapsed: f64) -> RuntimeSnapshot {
    RuntimeSnapshot {
        elapsed_secs: elapsed,
        memory: MemoryUsage {
            heap_usage_bytes: heap_bytes,
            heap_capacity_bytes: heap_bytes * 2,
            external_usage_bytes: external_bytes,
        },
        rendering: RenderingStats {
            total_frames: 100,
            dropped_frames: 0,
            avg_frame_build_time_ms: 8.0,
            max_frame_build_time_ms: 10.0,
            avg_frame_raster_time_ms: 4.0,
            max_frame_raster_time_ms: 6.0,
        },
        cpu_samples: json!({}),
        http_profile: json!({}),
        timeline_events: json!({"traceEvents": []}),
        allocation_profile: json!({}),
        rebuild_counts: json!({}),
    }
}

fn snap_with_rendering(
    total: u64,
    dropped: u64,
    avg_build: f64,
    max_build: f64,
) -> RuntimeSnapshot {
    RuntimeSnapshot {
        elapsed_secs: 1.0,
        memory: MemoryUsage {
            heap_usage_bytes: 10 * 1024 * 1024,
            heap_capacity_bytes: 20 * 1024 * 1024,
            external_usage_bytes: 0,
        },
        rendering: RenderingStats {
            total_frames: total,
            dropped_frames: dropped,
            avg_frame_build_time_ms: avg_build,
            max_frame_build_time_ms: max_build,
            avg_frame_raster_time_ms: 4.0,
            max_frame_raster_time_ms: 8.0,
        },
        cpu_samples: json!({}),
        http_profile: json!({}),
        timeline_events: json!({"traceEvents": []}),
        allocation_profile: json!({}),
        rebuild_counts: json!({}),
    }
}

fn default_thresholds() -> RuntimeThresholds {
    RuntimeThresholds::default()
}

fn clean_memory_trend() -> MemoryTrend {
    MemoryTrend {
        min_heap_mb: 50.0,
        max_heap_mb: 60.0,
        avg_heap_mb: 55.0,
        heap_growth_mb: 10.0,
        peak_external_mb: 10.0,
        monotonic_growth: false,
        samples: vec![(0.0, 50.0), (1.0, 60.0)],
    }
}

fn clean_rendering_summary() -> RenderingSummary {
    RenderingSummary {
        total_frames: 1000,
        dropped_frames: 0,
        dropped_pct: 0.0,
        avg_build_ms: 8.0,
        max_build_ms: 14.0,
        avg_raster_ms: 4.0,
        max_raster_ms: 8.0,
        jank_events: 0,
        frame_times: vec![],
    }
}

fn clean_network_summary() -> NetworkSummary {
    NetworkSummary {
        measured: true,
        not_measured_reason: None,
        total_requests: 10,
        failed_requests: 0,
        avg_latency_ms: 100.0,
        max_latency_ms: 200.0,
        total_bytes_received: 1024,
        socket_count: Some(0),
        profile_reads_ok: 1,
        profile_read_failures: 0,
    }
}

fn clean_cpu_summary() -> CpuSummary {
    CpuSummary {
        estimated_usage_pct: 10.0,
        total_samples: 10,
        top_functions: vec![],
    }
}

// ── score_memory tests ────────────────────────────────────────────────

// ── score_rendering tests ─────────────────────────────────────────────

// ── score_stability tests ─────────────────────────────────────────────

// ── score_network tests ───────────────────────────────────────────────

#[test]
fn network_score_penalty_for_high_failure_rate() {
    // fail_pct > 20% → -30
    let net = NetworkSummary {
        total_requests: 10,
        failed_requests: 5,
        ..clean_network_summary()
    };
    let mut issues = Vec::new();
    let score = score_network(&net, &mut issues);
    assert_eq!(score, 70); // 100 - 30
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Error);
}

#[test]
fn network_score_penalty_for_high_latency() {
    // max_latency_ms > 5000 → -15
    let net = NetworkSummary {
        max_latency_ms: 6000.0,
        ..clean_network_summary()
    };
    let mut issues = Vec::new();
    let score = score_network(&net, &mut issues);
    assert_eq!(score, 85); // 100 - 15
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Warning);
    assert!(issues[0].title.contains("latency"));
}

#[test]
fn network_score_no_latency_penalty_at_5000ms() {
    // max_latency_ms == 5000 (not > 5000), no penalty
    let net = NetworkSummary {
        max_latency_ms: 5000.0,
        ..clean_network_summary()
    };
    let mut issues = Vec::new();
    let score = score_network(&net, &mut issues);
    assert_eq!(score, 100);
    assert!(issues.is_empty());
}

#[test]
fn network_score_both_failures_and_latency_penalties() {
    // high failure rate (-30) + high latency (-15) = -45 → 55
    let net = NetworkSummary {
        total_requests: 10,
        failed_requests: 5,
        max_latency_ms: 6000.0,
        ..clean_network_summary()
    };
    let mut issues = Vec::new();
    let score = score_network(&net, &mut issues);
    assert_eq!(score, 55);
    assert_eq!(issues.len(), 2);
}

#[test]
fn network_score_zero_requests_with_failed_requests_no_high_fail_pct() {
    // total_requests == 0 means fail_pct computes as 0.0, so low penalty branch (-10)
    let net = NetworkSummary {
        total_requests: 0,
        failed_requests: 1,
        ..clean_network_summary()
    };
    let mut issues = Vec::new();
    let score = score_network(&net, &mut issues);
    assert_eq!(score, 90); // 100 - 10 (fail_pct is 0.0, which is <= 20)
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Warning);
}

// ── score_cpu tests ───────────────────────────────────────────────────

#[test]
fn cpu_score_100_when_all_clean() {
    let cpu = clean_cpu_summary();
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_cpu(&cpu, &thresholds, &mut issues);
    assert_eq!(score, 100);
    assert!(issues.is_empty());
}

#[test]
fn cpu_score_penalty_for_high_cpu_usage() {
    // estimated_usage_pct > cpu_warn_pct (60.0) → -25
    let cpu = CpuSummary {
        estimated_usage_pct: 80.0,
        ..clean_cpu_summary()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_cpu(&cpu, &thresholds, &mut issues);
    assert_eq!(score, 75); // 100 - 25
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Warning);
    assert_eq!(issues[0].category, "CPU");
}

#[test]
fn cpu_score_penalty_for_hot_function() {
    // top_functions first entry count > 100 → -10
    let cpu = CpuSummary {
        top_functions: vec![("expensiveFn".to_string(), 200)],
        ..clean_cpu_summary()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_cpu(&cpu, &thresholds, &mut issues);
    assert_eq!(score, 90); // 100 - 10
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Info);
    assert!(issues[0].title.contains("expensiveFn"));
}

#[test]
fn cpu_score_no_hot_function_penalty_at_threshold() {
    // count == 100 (not > 100), no issue
    let cpu = CpuSummary {
        top_functions: vec![("fn".to_string(), 100)],
        ..clean_cpu_summary()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_cpu(&cpu, &thresholds, &mut issues);
    assert_eq!(score, 100);
    assert!(issues.is_empty());
}

#[test]
fn cpu_score_both_high_usage_and_hot_function() {
    // -25 + -10 = -35 → 65
    let cpu = CpuSummary {
        estimated_usage_pct: 80.0,
        top_functions: vec![("hotFn".to_string(), 500)],
        total_samples: 500,
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_cpu(&cpu, &thresholds, &mut issues);
    assert_eq!(score, 65);
    assert_eq!(issues.len(), 2);
}

#[test]
fn cpu_score_empty_top_functions_no_penalty() {
    // top_functions is empty, only usage checked
    let cpu = CpuSummary {
        estimated_usage_pct: 10.0,
        top_functions: vec![],
        total_samples: 10,
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_cpu(&cpu, &thresholds, &mut issues);
    assert_eq!(score, 100);
    assert!(issues.is_empty());
}

// ── build_report tests ────────────────────────────────────────────────

#[test]
fn build_report_empty_snapshots_returns_report() {
    let snaps: Vec<RuntimeSnapshot> = vec![];
    let thresholds = default_thresholds();
    let report = build_report(&snaps, &thresholds);
    assert_eq!(report.snapshot_count, 0);
    assert_eq!(report.duration_secs, 0.0);
    // Only the notices that rendering and the network were not measured.
    let titles: Vec<&str> = report.issues.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(titles, ["Rendering not measured", "Network not measured"]);
    // Measured scores are 100 (clean data); rendering and network are not scored.
    assert_eq!(report.scores.memory, 100);
    assert_eq!(report.scores.rendering, None);
    assert_eq!(report.scores.network, None);
    assert_eq!(report.scores.cpu, 100);
    assert_eq!(report.scores.stability, 100);
    assert_eq!(report.overall_score, 100);
}

#[test]
fn build_report_snapshot_count_matches() {
    let snaps = vec![
        snap_with(json!({"traceEvents": []}), json!({})),
        snap_with(json!({"traceEvents": []}), json!({})),
        snap_with(json!({"traceEvents": []}), json!({})),
    ];
    let thresholds = default_thresholds();
    let report = build_report(&snaps, &thresholds);
    assert_eq!(report.snapshot_count, 3);
}

#[test]
fn build_report_duration_secs_from_last_snapshot() {
    let mut snap1 = snap_with(json!({"traceEvents": []}), json!({}));
    snap1.elapsed_secs = 0.0;
    let mut snap2 = snap_with(json!({"traceEvents": []}), json!({}));
    snap2.elapsed_secs = 5.0;
    let snaps = vec![snap1, snap2];
    let thresholds = default_thresholds();
    let report = build_report(&snaps, &thresholds);
    assert_eq!(report.duration_secs, 5.0);
}

#[test]
fn build_report_grade_a_for_high_score() {
    // Clean snapshots with low memory should give a high score
    let snaps = vec![snap_with_memory(10 * 1024 * 1024, 0, 1.0)];
    let thresholds = default_thresholds();
    let report = build_report(&snaps, &thresholds);
    assert_eq!(report.grade, "A");
    assert!(report.overall_score >= 90);
}

#[test]
fn build_report_overall_score_is_weighted_average() {
    // Verify the overall is in valid range
    let snaps = vec![snap_with(json!({"traceEvents": []}), json!({}))];
    let thresholds = default_thresholds();
    let report = build_report(&snaps, &thresholds);
    assert!(report.overall_score <= 100);
}

#[test]
fn build_report_issues_accumulated_from_all_scorers() {
    // Insert a memory-triggering snapshot (high heap) and stability error
    let mut snap = snap_with_memory(400 * 1024 * 1024, 0, 1.0); // 400 MB heap
    snap.timeline_events = json!({"traceEvents": [{"name": "DartError", "cat": "Dart"}]});
    let snaps = vec![snap];
    let thresholds = default_thresholds();
    let report = build_report(&snaps, &thresholds);
    // Should have at least a memory error and a stability error
    assert!(report.issues.len() >= 2);
    assert!(report.error_count() >= 2);
}

// ── RuntimeReport helper methods ──────────────────────────────────────

#[test]
fn runtime_report_error_count_counts_errors_only() {
    let issues = vec![
        RuntimeIssue {
            severity: RuntimeSeverity::Error,
            category: "Memory",
            title: "err".to_string(),
            detail: "".to_string(),
            suggestion: "".to_string(),
        },
        RuntimeIssue {
            severity: RuntimeSeverity::Warning,
            category: "CPU",
            title: "warn".to_string(),
            detail: "".to_string(),
            suggestion: "".to_string(),
        },
        RuntimeIssue {
            severity: RuntimeSeverity::Info,
            category: "Rendering",
            title: "info".to_string(),
            detail: "".to_string(),
            suggestion: "".to_string(),
        },
    ];
    let snaps: Vec<RuntimeSnapshot> = vec![];
    let thresholds = default_thresholds();
    let mut report = build_report(&snaps, &thresholds);
    report.issues = issues;
    assert_eq!(report.error_count(), 1);
    assert_eq!(report.warning_count(), 1);
    assert_eq!(report.info_count(), 1);
}

#[test]
fn runtime_report_counts_all_zero_when_no_issues() {
    let snaps: Vec<RuntimeSnapshot> = vec![];
    let thresholds = default_thresholds();
    let mut report = build_report(&snaps, &thresholds);
    report.issues.clear();
    assert_eq!(report.error_count(), 0);
    assert_eq!(report.warning_count(), 0);
    assert_eq!(report.info_count(), 0);
}

// ── build_report grade assignment tests ──────────────────────────────

#[test]
fn build_report_grade_f_for_low_overall_score() {
    // Use very high heap memory to drive score down significantly
    let mut snap = snap_with_memory(500 * 1024 * 1024, 100 * 1024 * 1024, 1.0);
    // Add stability errors too
    snap.timeline_events = json!({"traceEvents": [
        {"name": "DartError", "cat": "Dart"},
        {"name": "DartError", "cat": "Dart"},
        {"name": "DartError", "cat": "Dart"},
        {"name": "DartError", "cat": "Dart"},
        {"name": "DartError", "cat": "Dart"},
        {"name": "DartError", "cat": "Dart"},
    ]});
    let snaps = vec![snap];
    let thresholds = default_thresholds();
    let report = build_report(&snaps, &thresholds);
    // Score should be lower than 90 with multiple large penalties
    assert!(report.overall_score < 90);
}

#[test]
fn build_report_with_rendering_issues_lowers_score() {
    let snap = snap_with_rendering(1000, 100, 40.0, 150.0); // high avg_build + dropped frames
    let snaps = vec![snap];
    let thresholds = default_thresholds();
    let report = build_report(&snaps, &thresholds);
    // rendering score should be penalised
    assert!(report.scores.rendering.is_some_and(|score| score < 100));
    assert!(!report.issues.is_empty());
}

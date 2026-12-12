use super::*;

#[test]
fn memory_score_100_when_all_clean() {
    let mem = clean_memory_trend();
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_memory(&mem, &thresholds, &mut issues);
    assert_eq!(score, 100);
    assert!(issues.is_empty());
}

#[test]
fn memory_score_penalty_for_warn_heap() {
    // max_heap_mb > memory_warn_mb (150) but < memory_error_mb (300)
    let mem = MemoryTrend {
        max_heap_mb: 200.0,
        ..clean_memory_trend()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_memory(&mem, &thresholds, &mut issues);
    assert_eq!(score, 80); // 100 - 20
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Warning);
    assert_eq!(issues[0].category, "Memory");
}

#[test]
fn memory_score_penalty_for_error_heap() {
    // max_heap_mb > memory_error_mb (300)
    let mem = MemoryTrend {
        max_heap_mb: 400.0,
        ..clean_memory_trend()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_memory(&mem, &thresholds, &mut issues);
    assert_eq!(score, 50); // 100 - 50
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Error);
    assert_eq!(issues[0].category, "Memory");
}

#[test]
fn memory_score_penalty_for_monotonic_growth() {
    // monotonic_growth=true causes -35
    let mem = MemoryTrend {
        monotonic_growth: true,
        heap_growth_mb: 30.0,
        ..clean_memory_trend()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_memory(&mem, &thresholds, &mut issues);
    assert_eq!(score, 65); // 100 - 35
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Error);
}

#[test]
fn memory_score_penalty_for_heap_growth_above_20mb() {
    // heap_growth_mb > 20.0, no monotonic_growth → -10
    let mem = MemoryTrend {
        monotonic_growth: false,
        heap_growth_mb: 25.0,
        ..clean_memory_trend()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_memory(&mem, &thresholds, &mut issues);
    assert_eq!(score, 90); // 100 - 10
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Warning);
}

#[test]
fn memory_score_penalty_for_high_external_memory() {
    // peak_external_mb > 50.0 → -10
    let mem = MemoryTrend {
        peak_external_mb: 60.0,
        ..clean_memory_trend()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_memory(&mem, &thresholds, &mut issues);
    assert_eq!(score, 90); // 100 - 10
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Warning);
    assert!(issues[0].title.contains("external memory"));
}

#[test]
fn memory_score_combined_penalties() {
    // error heap (-50) + monotonic growth (-35) + external (-10) = 100 - 95 = 5
    let mem = MemoryTrend {
        max_heap_mb: 400.0,
        monotonic_growth: true,
        heap_growth_mb: 30.0,
        peak_external_mb: 60.0,
        ..clean_memory_trend()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_memory(&mem, &thresholds, &mut issues);
    assert_eq!(score, 5); // 100 - 50 - 35 - 10
    assert!(issues.len() >= 3);
}

#[test]
fn memory_score_no_growth_penalty_exactly_at_20mb() {
    // heap_growth_mb == 20.0 (not > 20.0), no issue
    let mem = MemoryTrend {
        monotonic_growth: false,
        heap_growth_mb: 20.0,
        ..clean_memory_trend()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_memory(&mem, &thresholds, &mut issues);
    assert_eq!(score, 100);
    assert!(issues.is_empty());
}

#[test]
fn rendering_score_100_when_all_clean() {
    let ren = clean_rendering_summary();
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_rendering(&ren, &thresholds, &mut issues);
    assert_eq!(score, 100);
    assert!(issues.is_empty());
}

#[test]
fn rendering_score_penalty_for_warn_build_time() {
    // avg_build_ms > frame_warn_ms (16) but <= frame_error_ms (32) → -15
    let ren = RenderingSummary {
        avg_build_ms: 20.0,
        ..clean_rendering_summary()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_rendering(&ren, &thresholds, &mut issues);
    assert_eq!(score, 85); // 100 - 15
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Warning);
    assert_eq!(issues[0].category, "Rendering");
}

#[test]
fn rendering_score_penalty_for_error_build_time() {
    // avg_build_ms > frame_error_ms (32) → -35
    let ren = RenderingSummary {
        avg_build_ms: 50.0,
        ..clean_rendering_summary()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_rendering(&ren, &thresholds, &mut issues);
    assert_eq!(score, 65); // 100 - 35
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Error);
}

#[test]
fn rendering_score_penalty_for_dropped_frames() {
    // dropped_pct > dropped_frames_warn_pct (5.0) → -20
    let ren = RenderingSummary {
        dropped_pct: 10.0,
        dropped_frames: 100,
        total_frames: 1000,
        ..clean_rendering_summary()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_rendering(&ren, &thresholds, &mut issues);
    assert_eq!(score, 80); // 100 - 20
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Warning);
}

#[test]
fn rendering_score_penalty_for_max_build_over_100ms() {
    // max_build_ms > 100 → -10
    let ren = RenderingSummary {
        max_build_ms: 150.0,
        ..clean_rendering_summary()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_rendering(&ren, &thresholds, &mut issues);
    assert_eq!(score, 90); // 100 - 10
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Warning);
    assert!(issues[0].title.contains("ms to build"));
}

#[test]
fn rendering_score_penalty_for_jank_events() {
    // jank_events > 5 → -10
    let ren = RenderingSummary {
        jank_events: 10,
        ..clean_rendering_summary()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_rendering(&ren, &thresholds, &mut issues);
    assert_eq!(score, 90); // 100 - 10
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Info);
    assert!(issues[0].title.contains("jank events"));
}

#[test]
fn rendering_score_jank_events_at_threshold_no_penalty() {
    // jank_events == 5 (not > 5), no issue
    let ren = RenderingSummary {
        jank_events: 5,
        ..clean_rendering_summary()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_rendering(&ren, &thresholds, &mut issues);
    assert_eq!(score, 100);
    assert!(issues.is_empty());
}

#[test]
fn rendering_score_clamped_to_zero_when_all_penalties() {
    // error build (-35) + dropped (-20) + max_build (-10) + jank (-10) = -75, result 25
    let ren = RenderingSummary {
        avg_build_ms: 50.0,
        dropped_pct: 10.0,
        dropped_frames: 100,
        max_build_ms: 150.0,
        jank_events: 10,
        ..clean_rendering_summary()
    };
    let thresholds = default_thresholds();
    let mut issues = Vec::new();
    let score = score_rendering(&ren, &thresholds, &mut issues);
    assert_eq!(score, 25);
    assert_eq!(issues.len(), 4);
}

#[test]
fn stability_score_is_100_when_no_errors() {
    let snaps = vec![snap_with(json!({"traceEvents": []}), json!({}))];
    let mut issues = Vec::new();
    assert_eq!(score_stability(&snaps, &mut issues), 100);
    assert!(issues.is_empty());
}

#[test]
fn stability_score_drops_per_error_event() {
    let snaps = vec![snap_with(
        json!({"traceEvents": [
            {"name": "DartError", "cat": "Dart"},
            {"name": "UncaughtException", "cat": "Embedder"},
        ]}),
        json!({}),
    )];
    let mut issues = Vec::new();
    let score = score_stability(&snaps, &mut issues);
    assert_eq!(score, 80); // 100 - 2*10
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].category, "stability");
}

#[test]
fn stability_score_penalises_pause_on_exception() {
    let snaps = vec![snap_with(
        json!({"traceEvents": []}),
        json!({"pauseEvent": {"kind": "PauseException"}}),
    )];
    let mut issues = Vec::new();
    assert_eq!(score_stability(&snaps, &mut issues), 75); // 100 - 25
    assert_eq!(issues.len(), 1);
}

#[test]
fn stability_score_empty_snapshots_returns_100() {
    let snaps: Vec<RuntimeSnapshot> = vec![];
    let mut issues = Vec::new();
    assert_eq!(score_stability(&snaps, &mut issues), 100);
    assert!(issues.is_empty());
}

#[test]
fn stability_score_detects_crash_in_name() {
    let snaps = vec![snap_with(
        json!({"traceEvents": [{"name": "AppCrash", "cat": "Embedder", "ph": "B"}]}),
        json!({}),
    )];
    let mut issues = Vec::new();
    let score = score_stability(&snaps, &mut issues);
    assert_eq!(score, 90); // 100 - 10
    assert_eq!(issues.len(), 1);
}

#[test]
fn stability_score_detects_embedder_error_category() {
    let snaps = vec![snap_with(
        json!({"traceEvents": [{"name": "SomeEvent", "cat": "Embedder/Error", "ph": "B"}]}),
        json!({}),
    )];
    let mut issues = Vec::new();
    let score = score_stability(&snaps, &mut issues);
    assert_eq!(score, 90);
    assert_eq!(issues.len(), 1);
}

#[test]
fn stability_score_clamped_at_zero_for_many_errors() {
    // 11 errors * 10 = 110 penalty, clamp to 0
    let events: Vec<serde_json::Value> = (0..11)
        .map(|_| json!({"name": "DartError", "cat": "Dart", "ph": "B"}))
        .collect();
    let snaps = vec![snap_with(json!({"traceEvents": events}), json!({}))];
    let mut issues = Vec::new();
    let score = score_stability(&snaps, &mut issues);
    assert_eq!(score, 0);
}

#[test]
fn stability_score_both_error_events_and_paused() {
    // 1 error (-10) + pause (-25) = -35 → 65
    let snaps = vec![snap_with(
        json!({"traceEvents": [{"name": "DartError", "cat": "Dart"}]}),
        json!({"pauseEvent": {"kind": "PauseException"}}),
    )];
    let mut issues = Vec::new();
    let score = score_stability(&snaps, &mut issues);
    assert_eq!(score, 65);
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[1].severity, RuntimeSeverity::Error);
}

#[test]
fn network_score_100_when_all_clean() {
    let net = clean_network_summary();
    let mut issues = Vec::new();
    let score = score_network(&net, &mut issues);
    assert_eq!(score, 100);
    assert!(issues.is_empty());
}

#[test]
fn network_score_penalty_for_low_failure_rate() {
    // failed_requests > 0 but fail_pct <= 20% → -10
    let net = NetworkSummary {
        total_requests: 100,
        failed_requests: 10,
        ..clean_network_summary()
    };
    let mut issues = Vec::new();
    let score = score_network(&net, &mut issues);
    assert_eq!(score, 90); // 100 - 10
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, RuntimeSeverity::Warning);
    assert_eq!(issues[0].category, "Network");
}

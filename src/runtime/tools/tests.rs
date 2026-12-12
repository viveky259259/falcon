
use super::*;

#[cfg(unix)]
#[tokio::test]
async fn output_within_stops_a_command_that_runs_too_long() {
    let mut command = tokio::process::Command::new("sleep");
    command.arg("30");
    let started = std::time::Instant::now();
    let err = output_within(command, Duration::from_millis(200))
        .await
        .unwrap_err()
        .to_string();
    assert!(started.elapsed() < Duration::from_secs(5), "took too long");
    assert!(err.contains("did not finish within 0.2s"), "{err}");
}

#[cfg(unix)]
#[tokio::test]
async fn output_within_returns_the_output_of_a_quick_command() {
    let mut command = tokio::process::Command::new("echo");
    command.arg("captured");
    let output = output_within(command, Duration::from_secs(10))
        .await
        .unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "captured");
}

#[test]
fn inspector_widget_name_prefers_the_widget_over_the_node_class() {
    let real = json!({"type": "_ElementDiagnosticableTreeNode", "widgetRuntimeType": "MyHomePage", "description": "MyHomePage"});
    assert_eq!(inspector_widget_name(&real), Some("MyHomePage"));
    let private_only = json!({"type": "_Node", "description": "Scaffold"});
    assert_eq!(inspector_widget_name(&private_only), Some("Scaffold"));
    assert_eq!(
        inspector_widget_name(&json!({"type": "Column"})),
        Some("Column")
    );
}

#[test]
fn inspector_root_unwraps_the_vm_extension_wrapper() {
    let node = json!({"type": "_ElementDiagnosticableTreeNode", "children": []});
    let wrapped = json!({"type": "_extensionType", "method": "x", "result": node.clone()});
    assert_eq!(inspector_root(&wrapped), &node);
    assert_eq!(inspector_root(&node), &node);
    assert_eq!(inspector_root(&json!({"result": node.clone()})), &node);
    let summary = collect_tree_signatures(&json!({
        "type": "_extensionType",
        "result": {"type": "Node", "description": "MyApp", "children": [{"description": "Text"}]}
    }));
    assert_eq!(summary.values().sum::<i64>(), 2);
}
use serde_json::json;

#[test]
fn collect_tree_signatures_counts_nodes_with_locations() {
    let tree = json!({
        "type": "Column",
        "children": [
            { "type": "Text", "creationLocation": { "file": "a.dart", "line": 10 } },
            { "type": "Text", "creationLocation": { "file": "a.dart", "line": 10 } },
            { "type": "Text", "creationLocation": { "file": "b.dart", "line": 3 } }
        ]
    });
    let counts = collect_tree_signatures(&tree);
    assert_eq!(counts.get("Column").copied(), Some(1));
    assert_eq!(counts.get("Text @ a.dart:10").copied(), Some(2));
    assert_eq!(counts.get("Text @ b.dart:3").copied(), Some(1));
}

#[test]
fn tree_diff_reports_text_changes_with_same_widgets() {
    let tree = |text: &str| {
        json!({
            "type": "_ElementDiagnosticableTreeNode",
            "widgetRuntimeType": "Column",
            "children": [{
                "widgetRuntimeType": "Text",
                "textPreview": text,
                "creationLocation": { "file": "main.dart", "line": 160 }
            }]
        })
    };
    let before = collect_tree_signatures(&tree("0"));
    let after = collect_tree_signatures(&tree("Error"));
    let (added, removed) = diff_tree_signatures(&before, &after);
    assert_eq!(added.len(), 1, "{added:?}");
    assert_eq!(added[0].signature, "Text @ main.dart:160 \"Error\"");
    assert_eq!(removed[0].signature, "Text @ main.dart:160 \"0\"");
}

#[test]
fn inspector_top_widgets_come_from_the_tree() {
    let tree = json!({
        "widgetRuntimeType": "Column",
        "children": [
            { "widgetRuntimeType": "Expanded", "children": [{ "widgetRuntimeType": "Text" }] },
            { "widgetRuntimeType": "Expanded", "children": [{ "widgetRuntimeType": "Text" }] },
            { "widgetRuntimeType": "Expanded", "creationLocation": { "file": "m.dart", "line": 3 } }
        ]
    });
    let summary = summarize_inspector_tree(&tree);
    assert_eq!(summary.total_nodes, 6);
    assert_eq!(summary.top_widgets[0].widget, "Expanded");
    assert_eq!(summary.top_widgets[0].count, 3);
    assert_eq!(summary.top_widgets[0].location.as_deref(), Some("m.dart:3"));
    assert_eq!(summary.top_widgets[1].widget, "Text");
}

#[test]
fn diff_tree_signatures_reports_added_and_removed() {
    let before = collect_tree_signatures(&json!({
        "type": "Scaffold",
        "children": [ { "type": "Spinner" } ]
    }));
    let after = collect_tree_signatures(&json!({
        "type": "Scaffold",
        "children": [ { "type": "ListView" }, { "type": "ListView" } ]
    }));
    let (added, removed) = diff_tree_signatures(&before, &after);
    assert!(added
        .iter()
        .any(|e| e.signature == "ListView" && e.count == 2));
    assert!(removed
        .iter()
        .any(|e| e.signature == "Spinner" && e.count == 1));
}

#[test]
fn summarize_frame_timeline_counts_jank_and_extremes() {
    let timeline = json!({
        "traceEvents": [
            { "name": "Frame", "dur": 8000 },   // 8 ms
            { "name": "Frame", "dur": 24000 },  // 24 ms (jank)
            { "name": "Frame", "dur": 40000 },  // 40 ms (jank, worst)
            { "name": "Other", "dur": 99000 }   // ignored
        ]
    });
    let s = summarize_frame_timeline(&timeline, 16.0);
    assert_eq!(s.total_frames, 3);
    assert_eq!(s.jank_frames, 2);
    assert_eq!(s.worst_frame_ms, 40.0);
    assert!((s.avg_frame_ms - 24.0).abs() < 1e-9);
}

#[test]
fn summarize_frame_timeline_handles_no_frames() {
    let s = summarize_frame_timeline(&json!({ "traceEvents": [] }), 16.0);
    assert_eq!(s.total_frames, 0);
    assert_eq!(s.jank_frames, 0);
    assert_eq!(s.worst_frame_ms, 0.0);
    assert_eq!(s.avg_frame_ms, 0.0);
}

#[test]
fn is_navigation_kind_matches_flutter_navigation() {
    assert!(is_navigation_kind("Flutter.Navigation"));
    assert!(is_navigation_kind("MyRouteChanged"));
    assert!(!is_navigation_kind("Flutter.Frame"));
}

#[test]
fn parse_route_event_extracts_named_route_and_skips_non_nav() {
    let nav = json!({
        "streamId": "Extension",
        "event": {
            "extensionKind": "Flutter.Navigation",
            "timestamp": 1234,
            "extensionData": { "route": { "settings": { "name": "/detail" } } }
        }
    });
    let parsed = parse_route_event(&nav).unwrap();
    assert_eq!(parsed.kind, "Flutter.Navigation");
    assert_eq!(parsed.route.as_deref(), Some("/detail"));
    assert_eq!(parsed.timestamp_micros, Some(1234));

    let frame = json!({
        "streamId": "Extension",
        "event": { "extensionKind": "Flutter.Frame", "extensionData": {} }
    });
    assert!(parse_route_event(&frame).is_none());
}

#[test]
fn parse_route_event_falls_back_to_description() {
    let nav = json!({
        "event": {
            "extensionKind": "Flutter.Navigation",
            "extensionData": { "route": { "description": "MaterialPageRoute<dynamic>" } }
        }
    });
    let parsed = parse_route_event(&nav).unwrap();
    assert_eq!(parsed.route.as_deref(), Some("MaterialPageRoute<dynamic>"));
}

#[test]
fn decode_screenshot_roundtrips_png_bytes() {
    // 8-byte PNG magic header, base64-encoded, with surrounding whitespace.
    let png_magic = [0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    let encoded = format!("  {}\n", STANDARD.encode(png_magic));
    let decoded = decode_screenshot(&encoded).unwrap();
    assert_eq!(decoded, png_magic);
}

#[test]
fn decode_screenshot_rejects_invalid_base64() {
    assert!(decode_screenshot("not valid base64!!!").is_err());
}

#[test]
fn extract_process_buckets_sorts_and_truncates() {
    let buckets = extract_process_buckets(
        &json!({
            "items": [
                { "name": "A", "description": "alpha", "size": 10 },
                { "name": "B", "size": 30 },
                { "name": "C", "size": 20 },
                { "description": "missing-name", "size": 99 }
            ]
        }),
        2,
    );

    assert_eq!(buckets.len(), 2);
    assert_eq!(buckets[0].name, "B");
    assert_eq!(buckets[1].name, "C");
}

#[test]
fn request_failed_counts_errors_without_a_status() {
    assert!(request_failed(&json!({"response": {"statusCode": 404}})));
    assert!(!request_failed(
        &json!({"response": {"statusCode": 200}, "endTime": 1})
    ));
    assert!(request_failed(
        &json!({"request": {"error": "SocketException"}, "endTime": 1})
    ));
    assert!(request_failed(&json!({"endTime": 1})));
    assert!(!request_failed(&json!({"startTime": 1})), "still in flight");
}

#[test]
fn summarize_network_handles_missing_durations_and_socket_totals() {
    let summary = summarize_network(
        &json!({
            "requests": [
                {
                    "method": "GET",
                    "uri": "https://a.test",
                    "startTime": 0,
                    "endTime": 5000,
                    "response": { "statusCode": 500, "contentLength": 25 }
                },
                {
                    "method": "POST",
                    "uri": "https://b.test",
                    "startTime": 10,
                    "response": { "statusCode": 200, "contentLength": 5 }
                }
            ]
        }),
        &json!({
            "sockets": [
                { "id": "s1", "address": "1.1.1.1", "port": 443, "socketType": "tcp", "readBytes": 5, "writeBytes": 7, "endTime": null },
                { "id": "s2", "address": "2.2.2.2", "port": 80, "socketType": "ws", "readBytes": 50, "writeBytes": 20, "endTime": 1 }
            ]
        }),
    );

    assert_eq!(summary.total_requests, 2);
    assert_eq!(summary.failed_requests, 1);
    assert_eq!(summary.total_bytes_received, 30);
    assert_eq!(summary.max_latency_ms, 5.0);
    assert_eq!(summary.socket_count, 2);
    assert_eq!(summary.total_socket_read_bytes, 55);
    assert_eq!(summary.total_socket_write_bytes, 27);
    assert_eq!(summary.sockets[0].id.as_deref(), Some("s2"));
    assert_eq!(summary.requests[0].uri.as_deref(), Some("https://a.test"));
}

#[test]
fn summarize_performance_counts_unknown_and_slowest_events() {
    let summary = summarize_performance(&json!({
        "traceEvents": [
            { "name": "Frame", "dur": 3000 },
            { "name": "Frame", "dur": 1000 },
            { "dur": 9000 }
        ]
    }));

    assert_eq!(summary.timeline_event_count, 3);
    assert_eq!(summary.top_event_counts[0].name, "Frame");
    assert_eq!(summary.top_event_counts[0].count, 2);
    assert_eq!(summary.top_duration_events[0].duration_ms, 9.0);
}

#[test]
fn summarize_performance_pairs_begin_end_events() {
    let summary = summarize_performance(&json!({
        "traceEvents": [
            { "name": "Animator::BeginFrame", "ph": "B", "tid": 1, "ts": 1000 },
            { "name": "BUILD", "ph": "B", "tid": 1, "ts": 1500 },
            { "name": "BUILD", "ph": "E", "tid": 1, "ts": 4500 },
            { "name": "Animator::BeginFrame", "ph": "E", "tid": 1, "ts": 9000 },
            { "name": "GPURasterizer::Draw", "ph": "B", "tid": 2, "ts": 2000 },
            { "name": "GPURasterizer::Draw", "ph": "E", "tid": 2, "ts": 4000 }
        ]
    }));
    // E events close spans; they are not counted as separate events.
    assert_eq!(
        summary
            .top_event_counts
            .iter()
            .map(|c| c.count)
            .sum::<usize>(),
        3
    );
    let top = &summary.top_duration_events;
    assert_eq!(top[0].name, "Animator::BeginFrame");
    assert_eq!(top[0].duration_ms, 8.0);
    assert_eq!(top[1].name, "BUILD");
    assert_eq!(top[1].duration_ms, 3.0);
    assert_eq!(top[2].duration_ms, 2.0);
}

#[test]
fn summarize_cpu_samples_ignores_missing_stack_and_counts_top_frames() {
    let summary = summarize_cpu_samples(&json!({
        "sampleCount": 3,
        "samplePeriod": 1000,
        "maxStackDepth": 128,
        "samples": [
            { "stack": [ { "function": { "name": "foo" } } ] },
            { "stack": [ { "function": { "name": "foo" } } ] },
            { "stack": [ { "function": { "name": "bar" } } ] },
            { "stack": [] },
            {}
        ]
    }));

    assert_eq!(summary.sample_count, 3);
    assert_eq!(summary.sample_period_micros, Some(1000));
    assert_eq!(summary.hot_functions[0].name, "foo");
    assert_eq!(summary.hot_functions[0].samples, 2);
}

#[test]
fn summarize_cpu_samples_resolves_function_indexes_from_profile_table() {
    let summary = summarize_cpu_samples(&json!({
        "sampleCount": 2,
        "samplePeriod": 250,
        "functions": [
            { "function": { "name": "root" } },
            { "function": { "name": "renderFrame" } },
            { "function": { "name": "fetchRepo" } }
        ],
        "samples": [
            { "stack": [2, 1, 0], "vmTag": "Dart" },
            { "stack": [2, 0], "vmTag": "Dart" }
        ]
    }));

    assert_eq!(summary.sample_count, 2);
    assert_eq!(summary.sample_period_micros, Some(250));
    assert_eq!(summary.max_stack_depth, Some(3));
    assert_eq!(summary.hot_functions[0].name, "fetchRepo");
    assert_eq!(summary.hot_functions[0].samples, 2);
}

#[test]
fn summarize_debugger_extracts_frames_for_paused_isolate() {
    let summary = summarize_debugger(
        &json!({
            "name": "main",
            "isSystemIsolate": false,
            "pauseEvent": { "kind": "PauseBreakpoint" },
            "exceptionPauseMode": "Unhandled"
        }),
        Some(&json!({
            "frames": [
                {
                    "function": { "name": "main" },
                    "code": { "name": "main" },
                    "location": { "script": { "uri": "package:app/main.dart" }, "tokenPos": 42 }
                }
            ]
        })),
    );

    assert_eq!(summary.isolate_name.as_deref(), Some("main"));
    assert_eq!(summary.pause_event_kind.as_deref(), Some("PauseBreakpoint"));
    assert_eq!(summary.frame_count, 1);
    assert_eq!(
        summary.frames[0].script_uri.as_deref(),
        Some("package:app/main.dart")
    );
}

#[test]
fn summarize_logging_decodes_stdout_and_logging_events() {
    let summary = summarize_logging(&[
        json!({
            "streamId": "Stdout",
            "event": { "timestamp": 2, "bytes": "aGVsbG8K" }
        }),
        json!({
            "streamId": "Logging",
            "event": {
                "timestamp": 3,
                "kind": "Logging",
                "logRecord": {
                    "message": { "valueAsString": "developer log" },
                    "loggerName": "app.logger",
                    "level": 800
                }
            }
        }),
        json!({
            "streamId": "Stderr",
            "event": { "timestamp": 1, "bytes": "%%%not-base64%%%" }
        }),
    ]);

    assert_eq!(summary.total_events, 3);
    assert_eq!(summary.stream_counts[0].count, 1);
    assert_eq!(summary.entries[0].message.as_deref(), Some("developer log"));
    assert_eq!(summary.entries[1].message.as_deref(), Some("hello\n"));
    assert_eq!(
        summary.entries[2].message.as_deref(),
        Some("%%%not-base64%%%")
    );
}


use super::*;

#[test]
fn flutter_run_args_avoid_removed_observatory_flag() {
    // Flutter 3.x rejects `--observatory-port` ("Could not find an option
    // named"), which broke every launch-mode runtime command.
    let args = flutter_run_args();
    assert_eq!(args.first(), Some(&"run"));
    assert!(!args.iter().any(|arg| arg.contains("observatory")));
}

#[test]
fn launch_failure_message_includes_flutter_output() {
    let mut tail = Vec::new();
    for i in 0..20 {
        push_tail(&mut tail, format!("line {i}"));
    }
    push_tail(&mut tail, "   ".to_string());
    assert_eq!(tail.len(), LAUNCH_OUTPUT_TAIL_LINES);
    assert_eq!(tail.last().map(String::as_str), Some("line 19"));

    let message = launch_failure_message(&["Error: No pubspec.yaml file found.".into()]);
    assert!(message.contains("without printing a VM Service URI"));
    assert!(message.contains("No pubspec.yaml file found"));
    assert_eq!(
        launch_failure_message(&[]),
        "flutter run exited without printing a VM Service URI"
    );
}

#[test]
fn isolate_is_paused_recognises_pause_events() {
    let isolate = |kind: &str| json!({ "pauseEvent": { "kind": kind } });
    assert!(isolate_is_paused(&isolate("PauseInterrupted")));
    assert!(isolate_is_paused(&isolate("PauseBreakpoint")));
    assert!(!isolate_is_paused(&isolate("Resume")));
    assert!(!isolate_is_paused(&json!({})));
}

#[test]
fn replayed_history_is_limited_to_newly_subscribed_streams() {
    let stdout = json!({ "streamId": "Stdout", "event": { "kind": "WriteEvent" } });
    let extension = json!({ "streamId": "Extension", "event": { "kind": "Extension" } });
    let subscribed = ["Stdout", "Logging"];
    assert!(is_replayed_history(&stdout, &subscribed));
    // Extension was already subscribed earlier, so its buffered events are live.
    assert!(!is_replayed_history(&extension, &subscribed));
    assert!(!is_replayed_history(&json!({}), &subscribed));
}

/// A minimal VM service that, like DDS, replays stream history before it
/// replies to `streamListen`, then sends one live event.
async fn spawn_replaying_vm_service() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        let notify = |n: u32| {
            Message::Text(
                json!({
                    "jsonrpc": "2.0",
                    "method": "streamNotify",
                    "params": { "streamId": "Stdout", "event": { "n": n } }
                })
                .to_string(),
            )
        };
        while let Some(Ok(Message::Text(text))) = ws.next().await {
            let request: Value = serde_json::from_str(&text).unwrap();
            let result = match request["method"].as_str() {
                Some("getVM") => {
                    json!({ "isolates": [{ "id": "isolates/1", "name": "main" }] })
                }
                Some("streamListen") => {
                    for n in 0..3 {
                        ws.send(notify(n)).await.unwrap();
                    }
                    json!({ "type": "Success" })
                }
                _ => json!({ "type": "Success" }),
            };
            let reply = json!({ "jsonrpc": "2.0", "id": request["id"], "result": result });
            ws.send(Message::Text(reply.to_string())).await.unwrap();
            if request["method"] == "streamListen" {
                tokio::time::sleep(Duration::from_millis(50)).await;
                ws.send(notify(99)).await.unwrap();
            }
        }
    });
    format!("ws://{addr}/ws")
}

#[tokio::test]
async fn collect_stream_events_skips_replayed_history() {
    let uri = spawn_replaying_vm_service().await;
    let client = VmServiceClient::connect(&uri).await.unwrap();
    let events = client
        .collect_stream_events(&["Stdout"], Duration::from_millis(400), 2, |_| true)
        .await
        .unwrap();
    let ns: Vec<_> = events.iter().map(|e| e["event"]["n"].clone()).collect();
    assert_eq!(ns, vec![json!(99)]);
}

#[tokio::test]
async fn launch_flutter_run_rejects_missing_project_directory() {
    let err = launch_flutter_run(Path::new("/nonexistent/falcon-flutter-project"))
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("does not exist"), "{err}");
}

#[test]
fn scale_to_fit_keeps_a_tall_painted_area_under_the_limit() {
    // A probe at 1/20 scale of an area 1206 x 9558 pixels.
    let scale = scale_to_fit((61, 478), 0.05, 4_096);
    assert!(scale < 1.0);
    assert!(9_558.0 * scale <= 4_096.0, "{scale}");
    assert!(9_558.0 * scale > 3_900.0, "{scale}");
    // A small area is never scaled up.
    assert_eq!(scale_to_fit((40, 30), 0.05, 4_096), 1.0);
}

#[test]
fn base64_png_dimensions_reads_the_header() {
    use base64::Engine;
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend_from_slice(&1206u32.to_be_bytes());
    png.extend_from_slice(&2622u32.to_be_bytes());
    png.extend_from_slice(&[8, 6, 0, 0, 0]);
    let encoded = base64::engine::general_purpose::STANDARD.encode(&png);
    assert_eq!(base64_png_dimensions(&encoded), Some((1206, 2622)));
    assert_eq!(base64_png_dimensions("AAAA"), None);
}

use super::{
    convert_to_websocket_url, extract_vm_service_uri, normalize_vm_service_uri, parse_response,
    parse_stream_notification, sanitize_input, MemoryUsage, RenderingStats,
};
use serde_json::json;

#[test]
fn normalize_vm_service_uri_handles_devtools_query_param() {
    let uri = normalize_vm_service_uri(
        "http://127.0.0.1:9101?uri=http%3A%2F%2F127.0.0.1%3A56142%2FHOwgrxalK00%3D%2F",
    )
    .unwrap();
    assert_eq!(uri.as_str(), "http://127.0.0.1:56142/HOwgrxalK00=/");
}

#[test]
fn normalize_vm_service_uri_handles_shell_escaped_query() {
    let uri = normalize_vm_service_uri(
            r#"http://127.0.0.1:52231/Y-c3GOrIQCI=/devtools/\?uri\=ws://127.0.0.1:52231/Y-c3GOrIQCI=/ws"#,
        )
        .unwrap();
    assert_eq!(uri.as_str(), "ws://127.0.0.1:52231/Y-c3GOrIQCI=/ws");
}

#[test]
fn convert_to_websocket_url_matches_vm_service_behavior() {
    let input = normalize_vm_service_uri("http://localhost:123/ABCDEF=").unwrap();
    let output = convert_to_websocket_url(&input);
    assert_eq!(output.as_str(), "ws://localhost:123/ABCDEF=/ws");
}

#[test]
fn parse_stream_notification_extracts_stream_notify_payload() {
    let payload = json!({
        "jsonrpc": "2.0",
        "method": "streamNotify",
        "params": {
            "streamId": "Stdout",
            "event": {
                "kind": "WriteEvent",
                "bytes": "aGVsbG8="
            }
        }
    })
    .to_string();

    let notification = parse_stream_notification(&payload).unwrap().unwrap();
    assert_eq!(notification["streamId"].as_str(), Some("Stdout"));
    assert_eq!(notification["event"]["kind"].as_str(), Some("WriteEvent"));
}

// ── extract_vm_service_uri ──────────────────────────────────────────

#[test]
fn extract_vm_service_uri_finds_http_127_0_0_1() {
    let result = extract_vm_service_uri("Some log: http://127.0.0.1:8080/abc/ — done");
    assert_eq!(result, Some("http://127.0.0.1:8080/abc".to_string()));
}

#[test]
fn extract_vm_service_uri_finds_http_localhost() {
    let result = extract_vm_service_uri("VM at http://localhost:9101/xy/");
    assert_eq!(result, Some("http://localhost:9101/xy".to_string()));
}

#[test]
fn extract_vm_service_uri_finds_https_variant() {
    let result = extract_vm_service_uri("https://localhost:443/path/");
    assert_eq!(result, Some("https://localhost:443/path".to_string()));
}

#[test]
fn extract_vm_service_uri_no_match_returns_none() {
    let result = extract_vm_service_uri("plain log line");
    assert_eq!(result, None);
}

#[test]
fn extract_vm_service_uri_strips_trailing_slash() {
    let result = extract_vm_service_uri("http://127.0.0.1:1/foo/");
    let uri = result.expect("should match");
    assert!(!uri.ends_with('/'), "trailing slash should be stripped");
}

// ── sanitize_input ─────────────────────────────────────────────────

#[test]
fn sanitize_input_trims_whitespace() {
    assert_eq!(sanitize_input("  hello  "), "hello");
}

#[test]
fn sanitize_input_strips_surrounding_double_quotes() {
    assert_eq!(sanitize_input(r#""hello""#), "hello");
}

#[test]
fn sanitize_input_strips_surrounding_single_quotes() {
    assert_eq!(sanitize_input("'hello'"), "hello");
}

#[test]
fn sanitize_input_unescapes_shell_escapes() {
    assert_eq!(sanitize_input(r"a\?b\=c\&d"), "a?b=c&d");
}

#[test]
fn sanitize_input_no_changes_for_clean_input() {
    assert_eq!(sanitize_input("clean"), "clean");
}

// ── normalize_vm_service_uri additional ───────────────────────────

#[test]
fn normalize_vm_service_uri_strips_fragment() {
    let uri = normalize_vm_service_uri("http://127.0.0.1:1/foo#frag").unwrap();
    assert!(uri.fragment().is_none(), "fragment should be stripped");
}

#[test]
fn normalize_vm_service_uri_rejects_invalid_uri() {
    assert!(normalize_vm_service_uri("not a uri").is_err());
}

#[test]
fn normalize_vm_service_uri_handles_plain_http() {
    let uri = normalize_vm_service_uri("http://localhost:1234").unwrap();
    assert_eq!(uri.scheme(), "http");
    assert_eq!(uri.host_str(), Some("localhost"));
}

// ── convert_to_websocket_url additional ───────────────────────────

#[test]
fn convert_to_websocket_url_https_becomes_wss() {
    let input = normalize_vm_service_uri("https://x/path/").unwrap();
    let output = convert_to_websocket_url(&input);
    assert!(
        output.as_str().starts_with("wss://"),
        "scheme should be wss"
    );
    assert!(
        output.path().ends_with("/path/ws"),
        "path should end with /path/ws"
    );
}

#[test]
fn convert_to_websocket_url_appends_ws_to_no_trailing_slash_path() {
    let input = normalize_vm_service_uri("http://x/abc").unwrap();
    let output = convert_to_websocket_url(&input);
    assert!(
        output.path().ends_with("/abc/ws"),
        "path should end with /abc/ws"
    );
}

#[test]
fn convert_to_websocket_url_preserves_ws_path() {
    let input = normalize_vm_service_uri("http://x/abc/ws").unwrap();
    let output = convert_to_websocket_url(&input);
    assert!(
        output.path().ends_with("/abc/ws"),
        "path should end with /abc/ws"
    );
    assert!(
        !output.path().ends_with("/abc/ws/ws"),
        "should not double-append ws"
    );
}

// ── parse_response ─────────────────────────────────────────────────

#[test]
fn parse_response_returns_result_for_matching_id() {
    let msg = json!({"id": 1u64, "result": {"v": 42}}).to_string();
    let result = parse_response(&msg, 1).unwrap();
    assert_eq!(result, Some(json!({"v": 42})));
}

#[test]
fn parse_response_returns_none_for_mismatched_id() {
    let msg = json!({"id": 1u64, "result": {"v": 42}}).to_string();
    let result = parse_response(&msg, 2).unwrap();
    assert_eq!(result, None);
}

#[test]
fn parse_response_bails_on_error_field() {
    let msg = json!({"id": 1u64, "error": {"code": -1}}).to_string();
    assert!(parse_response(&msg, 1).is_err());
}

#[test]
fn parse_response_invalid_json_returns_none() {
    let result = parse_response("not json", 1).unwrap();
    assert_eq!(result, None);
}

#[test]
fn parse_response_missing_id_returns_none() {
    let msg = json!({"result": {}}).to_string();
    let result = parse_response(&msg, 1).unwrap();
    assert_eq!(result, None);
}

// ── parse_stream_notification additional ──────────────────────────

#[test]
fn parse_stream_notification_returns_none_for_non_stream_method() {
    let msg = json!({"jsonrpc": "2.0", "method": "getVM", "params": {}}).to_string();
    let result = parse_stream_notification(&msg).unwrap();
    assert_eq!(result, None);
}

#[test]
fn parse_stream_notification_returns_none_for_invalid_json() {
    let result = parse_stream_notification("garbage").unwrap();
    assert_eq!(result, None);
}

// ── MemoryUsage methods ────────────────────────────────────────────

#[test]
fn memory_usage_heap_usage_mb_converts_bytes() {
    let m = MemoryUsage {
        heap_usage_bytes: 1024 * 1024 * 4,
        heap_capacity_bytes: 0,
        external_usage_bytes: 0,
    };
    assert_eq!(m.heap_usage_mb(), 4.0);
}

#[test]
fn memory_usage_heap_capacity_mb_converts() {
    let m = MemoryUsage {
        heap_usage_bytes: 0,
        heap_capacity_bytes: 1024 * 1024,
        external_usage_bytes: 0,
    };
    assert_eq!(m.heap_capacity_mb(), 1.0);
}

#[test]
fn memory_usage_external_usage_mb_zero() {
    let m = MemoryUsage {
        heap_usage_bytes: 0,
        heap_capacity_bytes: 0,
        external_usage_bytes: 0,
    };
    assert_eq!(m.external_usage_mb(), 0.0);
}

// ── RenderingStats methods ─────────────────────────────────────────

#[test]
fn rendering_stats_dropped_frame_pct_with_zero_total_returns_zero() {
    let s = RenderingStats {
        total_frames: 0,
        dropped_frames: 0,
        avg_frame_build_time_ms: 0.0,
        max_frame_build_time_ms: 0.0,
        avg_frame_raster_time_ms: 0.0,
        max_frame_raster_time_ms: 0.0,
    };
    assert_eq!(s.dropped_frame_pct(), 0.0);
}

#[test]
fn rendering_stats_dropped_frame_pct_correct_percentage() {
    let s = RenderingStats {
        total_frames: 100,
        dropped_frames: 5,
        avg_frame_build_time_ms: 0.0,
        max_frame_build_time_ms: 0.0,
        avg_frame_raster_time_ms: 0.0,
        max_frame_raster_time_ms: 0.0,
    };
    assert_eq!(s.dropped_frame_pct(), 5.0);
}

#[test]
fn rendering_stats_dropped_frame_pct_full_loss() {
    let s = RenderingStats {
        total_frames: 10,
        dropped_frames: 10,
        avg_frame_build_time_ms: 0.0,
        max_frame_build_time_ms: 0.0,
        avg_frame_raster_time_ms: 0.0,
        max_frame_raster_time_ms: 0.0,
    };
    assert_eq!(s.dropped_frame_pct(), 100.0);
}

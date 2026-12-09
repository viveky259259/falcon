use super::connection::{launch_flutter_run, VmServiceClient};
use anyhow::Result;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use colored::Colorize;
use serde::Serialize;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

const DEFAULT_TOP_ALLOCATIONS_LIMIT: usize = 10;
const DEFAULT_TOP_PROCESS_BUCKETS_LIMIT: usize = 10;
const DEFAULT_TOP_REQUESTS_LIMIT: usize = 20;
const DEFAULT_TOP_SOCKETS_LIMIT: usize = 20;
const DEFAULT_TOP_TIMELINE_COUNTS_LIMIT: usize = 10;
const DEFAULT_TOP_TIMELINE_DURATIONS_LIMIT: usize = 10;
const DEFAULT_TOP_HOT_FUNCTIONS_LIMIT: usize = 10;
const DEFAULT_STACK_FRAME_LIMIT: usize = 20;
const DEFAULT_LOG_EVENT_LIMIT: usize = 200;
/// How long the `flutter screenshot` fallback may run, tool startup included.
const FLUTTER_SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize)]
pub struct AllocationEntry {
    pub class: String,
    pub instances_current: u64,
    pub bytes_current_mb: f64,
    pub accumulated_size_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessBucketEntry {
    pub name: String,
    pub description: Option<String>,
    pub size_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemoryToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub heap_usage_mb: f64,
    pub heap_capacity_mb: f64,
    pub external_usage_mb: f64,
    /// Whether a full garbage collection ran first, so the heap figures
    /// count only live objects.
    pub after_gc: bool,
    pub top_process_buckets: Vec<ProcessBucketEntry>,
    pub top_allocations: Vec<AllocationEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkRequestSummary {
    pub method: Option<String>,
    pub uri: Option<String>,
    pub status: Option<i64>,
    pub duration_ms: Option<f64>,
    pub content_length: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SocketSummary {
    pub id: Option<String>,
    pub address: Option<String>,
    pub port: Option<u64>,
    pub socket_type: Option<String>,
    pub status: Option<String>,
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub last_read_time: Option<i64>,
    pub last_write_time: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub duration_secs: u64,
    pub total_requests: usize,
    pub failed_requests: usize,
    pub total_bytes_received: u64,
    pub max_latency_ms: f64,
    pub socket_count: usize,
    pub total_socket_read_bytes: u64,
    pub total_socket_write_bytes: u64,
    pub requests: Vec<NetworkRequestSummary>,
    pub sockets: Vec<SocketSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimelineCount {
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimelineDuration {
    pub name: String,
    pub duration_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PerformanceToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub duration_secs: u64,
    pub timeline_event_count: usize,
    pub top_event_counts: Vec<TimelineCount>,
    pub top_duration_events: Vec<TimelineDuration>,
    /// Frame build/raster timings from `Flutter.Frame` events in the window;
    /// `None` when the app does not emit them (non-Flutter or release mode).
    pub frames: Option<FrameTraceSummary>,
}

/// Frame time that counts as jank in the performance report (60 Hz budget).
const PERFORMANCE_JANK_MS: f64 = 16.0;

#[derive(Debug, Clone, Serialize)]
pub struct HotFunction {
    pub name: String,
    pub samples: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfilerToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub duration_secs: u64,
    pub sample_count: u64,
    pub sample_period_micros: Option<u64>,
    pub max_stack_depth: Option<u64>,
    pub hot_functions: Vec<HotFunction>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DebuggerFrame {
    pub function: Option<String>,
    pub code: Option<String>,
    pub script_uri: Option<String>,
    pub token_pos: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DebuggerToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub isolate_name: Option<String>,
    pub is_system_isolate: bool,
    pub pause_event_kind: Option<String>,
    pub exception_pause_mode: Option<String>,
    pub frame_count: usize,
    pub frames: Vec<DebuggerFrame>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub stream: String,
    pub kind: String,
    pub timestamp_micros: Option<i64>,
    pub message: Option<String>,
    pub logger_name: Option<String>,
    pub level: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoggingToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub duration_secs: u64,
    pub total_events: usize,
    pub stream_counts: Vec<TimelineCount>,
    pub entries: Vec<LogEntry>,
}

#[derive(Debug, Clone, Copy)]
pub enum DebuggerAction {
    Pause,
    Resume,
    StepOver,
    StepIn,
    StepOut,
}

#[derive(Debug, Clone, Serialize)]
pub struct RebuildEntry {
    pub widget: String,
    pub count: u64,
    pub location: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RebuildsToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub total_widgets: usize,
    pub total_rebuilds: u64,
    pub top_widgets: Vec<RebuildEntry>,
    pub stats_enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct InspectorNode {
    pub widget: String,
    pub description: Option<String>,
    pub creation_location: Option<String>,
    pub child_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct InspectorToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub total_nodes: usize,
    pub max_depth: usize,
    pub root: Option<InspectorNode>,
    /// Most frequent widget types in the tree (count = instances).
    pub top_widgets: Vec<RebuildEntry>,
    /// Widgets rebuilt most since rebuild tracking started; empty until the
    /// app rebuilds something after tracking is on.
    pub top_rebuilders: Vec<RebuildEntry>,
    pub selected: Option<InspectorNode>,
}

#[derive(Debug, Clone, Copy)]
pub enum ReloadMode {
    HotReload,
    HotRestart,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReloadToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub mode: String,
    pub success: bool,
    pub reason: Option<String>,
    pub reloaded_libraries: Option<u64>,
    pub elapsed_ms: u128,
    pub reassembled: bool,
    /// `flutter run` when the attached app's `flutter run` session handled it
    /// (recompiles edited sources), `vm service` for the bare VM fallback.
    pub via: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenshotToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub output_path: String,
    pub byte_count: usize,
    /// Which capture path produced the image: `rasterizer` (VM Service
    /// `_flutter.screenshot`), `inspector` (`ext.flutter.inspector.screenshot`,
    /// used when the engine refuses, e.g. under Impeller, and first on
    /// Android) or `device` (the OS framebuffer, through adb on a known
    /// Android device or else the `flutter screenshot` CLI).
    pub method: String,
    /// What the image shows, for captures that are not a full device screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
}

/// What a capture made by `method` shows, when it is not the whole device
/// screen. `rasterizer` and `inspector` render only Flutter's own surface.
pub fn screenshot_note(method: &str) -> Option<&'static str> {
    match method {
        "rasterizer" | "inspector" => Some(
            "Flutter-rendered app surface only: no status bar, notch or system UI. Good for checking layout; not a device screenshot.",
        ),
        _ => None,
    }
}

/// Decode a base64-encoded PNG returned by `_flutter.screenshot` into raw bytes.
fn decode_screenshot(base64_png: &str) -> Result<Vec<u8>> {
    STANDARD
        .decode(base64_png.trim())
        .map_err(|e| anyhow::anyhow!("Failed to decode base64 screenshot payload: {e}"))
}

pub async fn connect_client(
    project_path: &Path,
    attach_uri: Option<&str>,
) -> Result<(String, VmServiceClient)> {
    let vm_uri = match attach_uri {
        Some(uri) => uri.to_string(),
        None => launch_flutter_run(project_path).await?,
    };
    let client = VmServiceClient::connect(&vm_uri).await?;
    client.enable_extensions().await?;
    Ok((vm_uri, client))
}

/// Capture a screenshot of the running app, writing a PNG to `output_path`.
///
/// Cross-platform strategy so every target Flutter supports is covered:
///  1. **rasterizer** — VM Service `_flutter.screenshot` renders the layer tree
///     to a PNG. Works on Android, iOS, macOS, Windows, and Linux.
///  2. **device** — fall back to the `flutter screenshot` CLI, which captures the
///     OS framebuffer (e.g. `adb screencap` on Android) when the rasterizer path
///     is unavailable.
///  3. **web** — neither path applies (Flutter web runs on DWDS, not the Dart VM
///     rasterizer); the returned error explains this rather than crashing.
pub async fn collect_screenshot(
    client: &VmServiceClient,
    vm_service_uri: &str,
    output_path: &Path,
    project_path: &Path,
    device: Option<&str>,
) -> Result<ScreenshotToolReport> {
    let method = capture_screenshot_file(client, output_path, project_path, device).await?;
    let byte_count = std::fs::metadata(output_path)
        .map(|m| m.len() as usize)
        .unwrap_or(0);

    Ok(ScreenshotToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        output_path: output_path.display().to_string(),
        byte_count,
        note: screenshot_note(&method),
        method,
    })
}

/// Capture a single PNG to `output_path` using the cross-platform strategy and
/// return which method succeeded (`"rasterizer"`, `"inspector"` or `"device"`). Shared by the
/// one-shot `screenshot` command and the `journey` recorder. The order comes
/// from [`super::capture_order::capture_order`]: Android never uses the engine
/// rasterizer, which crashes apps under Impeller on OpenGLES.
pub async fn capture_screenshot_file(
    client: &VmServiceClient,
    output_path: &Path,
    project_path: &Path,
    device: Option<&str>,
) -> Result<String> {
    use super::capture_order::{capture_order, CapturePath};
    ensure_parent_dir(output_path);
    let operating_system = client
        .call("getVM", serde_json::json!({}))
        .await
        .ok()
        .and_then(|vm| vm["operatingSystem"].as_str().map(str::to_string))
        .unwrap_or_default();
    let write = |bytes: &[u8]| {
        std::fs::write(output_path, bytes).map_err(|e| {
            anyhow::anyhow!(
                "Failed to write screenshot to {}: {e}",
                output_path.display()
            )
        })
    };
    let mut failures: Vec<String> = Vec::new();
    for path in capture_order(&operating_system) {
        match path {
            CapturePath::Rasterizer => match client.capture_screenshot().await {
                Ok(base64_png) => {
                    write(&decode_screenshot(&base64_png)?)?;
                    return Ok("rasterizer".to_string());
                }
                Err(e) => failures.push(format!("rasterizer (VM Service): {e:#}")),
            },
            // `ext.flutter.inspector.screenshot` renders the root widget and,
            // unlike `_flutter.screenshot`, works under Impeller.
            CapturePath::Inspector => match client.capture_inspector_screenshot().await {
                Ok((base64_png, scale)) => {
                    let bytes = decode_screenshot(&base64_png)?;
                    write(&crop_to_screen(client, bytes, scale).await)?;
                    return Ok("inspector".to_string());
                }
                Err(e) => failures.push(format!(
                    "inspector (ext.flutter.inspector.screenshot): {e:#}"
                )),
            },
            CapturePath::Device => {
                match capture_device(output_path, project_path, device, &operating_system).await {
                    Ok(()) => return Ok("device".to_string()),
                    Err(e) => failures.push(format!("device: {e:#}")),
                }
            }
        }
    }
    anyhow::bail!(
        "Screenshot capture failed on all paths.\n  - {}\n\
         Note: Flutter web targets cannot be captured this way — run on a mobile or desktop device.",
        failures.join("\n  - ")
    )
}

/// The OS screenshot: `adb exec-out screencap -p` for a known Android
/// device, else `flutter screenshot`.
async fn capture_device(
    output_path: &Path,
    project_path: &Path,
    device: Option<&str>,
    operating_system: &str,
) -> Result<()> {
    if let (Some(device), "android") = (device, operating_system) {
        use super::native::{android, detect_target, SystemRunner, Tools};
        let (runner, tools) = (SystemRunner, Tools::detect());
        if let Some(serial) = detect_target(device, &runner, &tools).android_serial() {
            return android::screencap(serial, output_path, &runner, &tools)
                .map_err(anyhow::Error::msg);
        }
    }
    capture_via_flutter_cli(output_path, project_path, device).await
}

/// Cut an inspector screenshot down to the screen. The inspector paints
/// everything the widgets draw, so a widget that overflows makes the image
/// taller or wider than the screen. `scale` is the image's pixels per
/// physical pixel. The image is returned unchanged when the screen size
/// can't be read or the image already fits.
async fn crop_to_screen(client: &VmServiceClient, png: Vec<u8>, scale: f64) -> Vec<u8> {
    let Some(image) = super::png_crop::dimensions(&png) else {
        return png;
    };
    let Ok(screen) = super::interact::describe(client, 1).await else {
        return png;
    };
    let size = &screen["screen"];
    let number = |key: &str| size[key].as_f64().unwrap_or(0.0);
    let target = super::png_crop::screen_crop(
        (
            number("width"),
            number("height"),
            number("device_pixel_ratio"),
        ),
        image,
        scale,
    );
    match target.map(|(w, h)| super::png_crop::crop_top_left(&png, w, h)) {
        Some(Ok(Some(cropped))) => cropped,
        _ => png,
    }
}

fn ensure_parent_dir(output_path: &Path) {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).ok();
        }
    }
}

/// Fall back to `flutter screenshot` for OS-level device capture.
async fn capture_via_flutter_cli(
    output_path: &Path,
    project_path: &Path,
    device: Option<&str>,
) -> Result<()> {
    let mut command = tokio::process::Command::new(crate::program::flutter());
    command.arg("screenshot").current_dir(project_path);
    command.arg(format!("--out={}", output_path.display()));
    if let Some(device) = device {
        command.arg("-d").arg(device);
    }

    let output = output_within(command, FLUTTER_SCREENSHOT_TIMEOUT)
        .await
        .map_err(|e| anyhow::anyhow!("`flutter screenshot` {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(
            "`flutter screenshot` exited with {}: {}",
            output.status,
            stderr.trim()
        );
    }
    if !output_path.exists() {
        anyhow::bail!("`flutter screenshot` reported success but no file was written");
    }
    Ok(())
}

/// Run `command` to completion with captured output, killing it if it runs
/// longer than `timeout`. Errors read as a predicate of the command's name.
async fn output_within(
    mut command: tokio::process::Command,
    timeout: Duration,
) -> Result<std::process::Output> {
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let child = command
        .spawn()
        .map_err(|e| anyhow::anyhow!("could not be started (is Flutter on PATH?): {e}"))?;
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(output) => output.map_err(|e| anyhow::anyhow!("failed while running: {e}")),
        // Dropping the timed-out future drops the child, which kills it.
        Err(_) => anyhow::bail!(
            "did not finish within {}s and was stopped",
            timeout.as_secs_f32()
        ),
    }
}

pub async fn collect_memory_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
) -> Result<MemoryToolReport> {
    collect_memory_report_with(client, vm_service_uri, false).await
}

/// [`collect_memory_report`], optionally running a full garbage collection
/// first. Without it, the heap includes garbage not yet collected, so a
/// growing heap may not be a leak; with it, what remains is still reachable.
pub async fn collect_memory_report_with(
    client: &VmServiceClient,
    vm_service_uri: &str,
    gc: bool,
) -> Result<MemoryToolReport> {
    // The GC runs inside getAllocationProfile, so read the heap after it.
    let allocation_profile = if gc {
        client.get_allocation_profile_after_gc().await?
    } else {
        client.get_allocation_profile().await.unwrap_or(Value::Null)
    };
    let memory = client.get_memory_usage().await?;
    let process_memory = client
        .get_process_memory_usage()
        .await
        .unwrap_or(Value::Null);

    Ok(MemoryToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        heap_usage_mb: memory.heap_usage_mb(),
        heap_capacity_mb: memory.heap_capacity_mb(),
        external_usage_mb: memory.external_usage_mb(),
        after_gc: gc,
        top_process_buckets: extract_process_buckets(
            &process_memory,
            DEFAULT_TOP_PROCESS_BUCKETS_LIMIT,
        ),
        top_allocations: extract_allocations(&allocation_profile, DEFAULT_TOP_ALLOCATIONS_LIMIT),
    })
}

pub async fn collect_network_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    duration: Duration,
) -> Result<NetworkToolReport> {
    let _ = client.enable_http_timeline_logging(true).await;
    let _ = client.enable_socket_profiling(true).await;
    let _ = client.clear_http_profile().await;
    let _ = client.clear_socket_profile().await;

    tokio::time::sleep(duration).await;

    let http_profile = client.get_http_timeline().await.unwrap_or(Value::Null);
    let socket_profile = client.get_socket_profile().await.unwrap_or(Value::Null);
    let network_summary = summarize_network(&http_profile, &socket_profile);

    Ok(NetworkToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        duration_secs: duration.as_secs(),
        total_requests: network_summary.total_requests,
        failed_requests: network_summary.failed_requests,
        total_bytes_received: network_summary.total_bytes_received,
        max_latency_ms: network_summary.max_latency_ms,
        socket_count: network_summary.socket_count,
        total_socket_read_bytes: network_summary.total_socket_read_bytes,
        total_socket_write_bytes: network_summary.total_socket_write_bytes,
        requests: network_summary.requests,
        sockets: network_summary.sockets,
    })
}

pub async fn collect_performance_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    duration: Duration,
) -> Result<PerformanceToolReport> {
    let _ = client
        .set_vm_timeline_flags(&["Compiler", "Dart", "Embedder", "GC", "Isolate", "VM"])
        .await;
    let _ = client.clear_vm_timeline().await;
    // Drop frames from before the window; `None` if the stream is unavailable.
    let frames_stream = client.take_frame_timings().await.is_ok();
    let start = client.get_vm_timeline_micros().await?;
    tokio::time::sleep(duration).await;
    let end = client.get_vm_timeline_micros().await?;
    let frames = if frames_stream {
        client
            .take_frame_timings()
            .await
            .ok()
            .map(|timings| summarize_flutter_frames(&timings, PERFORMANCE_JANK_MS))
    } else {
        None
    };
    let timeline = client
        .get_vm_timeline_range(start, end.saturating_sub(start))
        .await
        .unwrap_or(Value::Null);

    let performance_summary = summarize_performance(&timeline);

    Ok(PerformanceToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        duration_secs: duration.as_secs(),
        timeline_event_count: performance_summary.timeline_event_count,
        top_event_counts: performance_summary.top_event_counts,
        top_duration_events: performance_summary.top_duration_events,
        frames,
    })
}

pub async fn collect_profiler_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    duration: Duration,
) -> Result<ProfilerToolReport> {
    let _ = client.set_flag("profiler", "true").await;
    let _ = client.set_flag("profile_period", "250").await;
    let _ = client.clear_cpu_samples().await;
    tokio::time::sleep(duration).await;
    let cpu_samples = client.get_cpu_samples().await?;
    let cpu_summary = summarize_cpu_samples(&cpu_samples);

    Ok(ProfilerToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        duration_secs: duration.as_secs(),
        sample_count: cpu_summary.sample_count,
        sample_period_micros: cpu_summary.sample_period_micros,
        max_stack_depth: cpu_summary.max_stack_depth,
        hot_functions: cpu_summary.hot_functions,
    })
}

pub async fn collect_debugger_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    action: Option<DebuggerAction>,
) -> Result<DebuggerToolReport> {
    if let Some(action) = action {
        match action {
            DebuggerAction::Pause => {
                let _ = client.pause().await;
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            DebuggerAction::Resume => {
                let _ = client.resume(None).await;
            }
            DebuggerAction::StepOver => {
                let _ = client.resume(Some("Over")).await;
            }
            DebuggerAction::StepIn => {
                let _ = client.resume(Some("Into")).await;
            }
            DebuggerAction::StepOut => {
                let _ = client.resume(Some("Out")).await;
            }
        }
    }

    let isolate = client.get_isolate().await?;
    let paused = isolate["pauseEvent"]["kind"]
        .as_str()
        .map(|kind| kind != "Resume")
        .unwrap_or(false);
    let stack = if paused {
        client.get_stack(Some(DEFAULT_STACK_FRAME_LIMIT)).await.ok()
    } else {
        None
    };
    let debugger_summary = summarize_debugger(&isolate, stack.as_ref());

    Ok(DebuggerToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        isolate_name: debugger_summary.isolate_name,
        is_system_isolate: debugger_summary.is_system_isolate,
        pause_event_kind: debugger_summary.pause_event_kind,
        exception_pause_mode: debugger_summary.exception_pause_mode,
        frame_count: debugger_summary.frame_count,
        frames: debugger_summary.frames,
    })
}

/// Rebuild counts over `window`. Tracking starts on the first request, so the
/// window is what gets measured; an idle app rebuilds nothing.
pub async fn collect_rebuilds_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    window: Duration,
) -> Result<RebuildsToolReport> {
    let _ = client.get_rebuild_counts().await;
    tokio::time::sleep(window).await;
    let raw = client.get_rebuild_counts().await.unwrap_or(Value::Null);
    let summary = summarize_rebuilds(&raw);
    Ok(RebuildsToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        total_widgets: summary.total_widgets,
        total_rebuilds: summary.total_rebuilds,
        top_widgets: summary.top_widgets,
        stats_enabled: summary.stats_enabled,
    })
}

pub async fn collect_inspector_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
) -> Result<InspectorToolReport> {
    let tree = client.get_root_widget_tree().await.unwrap_or(Value::Null);
    let selected = client.get_selected_widget().await.unwrap_or(Value::Null);
    client.dispose_inspector_group().await;
    let rebuilds = client.get_rebuild_counts().await.unwrap_or(Value::Null);

    let tree_summary = summarize_inspector_tree(&tree);
    let selected_summary = summarize_inspector_node(&selected);
    let rebuild_summary = summarize_rebuilds(&rebuilds);

    Ok(InspectorToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        total_nodes: tree_summary.total_nodes,
        max_depth: tree_summary.max_depth,
        root: tree_summary.root,
        top_widgets: tree_summary.top_widgets,
        top_rebuilders: rebuild_summary.top_widgets,
        selected: selected_summary,
    })
}

pub async fn collect_reload_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    mode: ReloadMode,
) -> Result<ReloadToolReport> {
    let start = std::time::Instant::now();
    let service = match mode {
        ReloadMode::HotReload => "reloadSources",
        ReloadMode::HotRestart => "hotRestart",
    };
    let mut report = ReloadToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        mode: match mode {
            ReloadMode::HotReload => "reload".into(),
            ReloadMode::HotRestart => "restart".into(),
        },
        success: false,
        reason: None,
        reloaded_libraries: None,
        elapsed_ms: 0,
        reassembled: false,
        via: "flutter run".into(),
    };

    // `flutter run` registers `sN.reloadSources` / `sN.hotRestart`, which
    // recompile edited sources before reloading. Prefer them when present.
    if let Some(method) = client.registered_service(service).await {
        let params = serde_json::json!({ "isolateId": client.isolate_id, "pause": false });
        match client
            .call_service(&method, params, Duration::from_secs(120))
            .await
        {
            Ok(resp) => {
                report.success = resp["type"].as_str() == Some("Success")
                    || resp["success"].as_bool().unwrap_or(false);
                report.reassembled = report.success;
                if !report.success {
                    report.reason = Some(resp.to_string());
                }
            }
            Err(e) => report.reason = Some(format!("{e:#}")),
        }
        report.elapsed_ms = start.elapsed().as_millis();
        return Ok(report);
    }

    report.via = "vm service".into();
    if let ReloadMode::HotRestart = mode {
        report.reason = Some(
            "Hot restart needs the `flutter run` session that launched the app; \
             none is attached to this VM Service."
                .into(),
        );
        report.elapsed_ms = start.elapsed().as_millis();
        return Ok(report);
    }
    let resp = client.reload_sources(false, false).await?;
    report.success = resp["success"].as_bool().unwrap_or(false);
    report.reason = resp["notices"]
        .as_array()
        .and_then(|n| n.first())
        .and_then(|n| n["message"].as_str())
        .map(|s| s.to_string())
        .or_else(|| resp["reason"].as_str().map(|s| s.to_string()));
    if !report.success {
        if let Some(reason) = report.reason.as_mut() {
            reason.push_str(
                " (the VM can't recompile sources itself; start the app with `flutter run` \
                 and attach to that session for hot reload)",
            );
        }
    }
    report.reloaded_libraries = resp["details"]["loadedLibraryCount"]
        .as_u64()
        .or_else(|| resp["loadedLibraryCount"].as_u64());
    if report.success && client.flutter_reassemble().await.is_ok() {
        report.reassembled = true;
    }
    report.elapsed_ms = start.elapsed().as_millis();
    Ok(report)
}

pub async fn collect_logging_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    duration: Duration,
) -> Result<LoggingToolReport> {
    let events = client
        .collect_stream_events(
            &["Stdout", "Stderr", "Logging", "GC", "Extension", "Timer"],
            duration,
            DEFAULT_LOG_EVENT_LIMIT,
            |_| true,
        )
        .await?;
    let logging_summary = summarize_logging(&events);

    Ok(LoggingToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        duration_secs: duration.as_secs(),
        total_events: logging_summary.total_events,
        stream_counts: logging_summary.stream_counts,
        entries: logging_summary.entries,
    })
}

pub fn print_screenshot_report(report: &ScreenshotToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!(
        "{} {}",
        "Saved screenshot:".bright_cyan(),
        report.output_path.bright_white().bold()
    );
    println!(
        "{} {:.1} KB",
        "Size:".bright_cyan(),
        report.byte_count as f64 / 1024.0
    );
    println!("{} {}", "Capture method:".bright_cyan(), report.method);
}

pub fn print_memory_report(report: &MemoryToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!(
        "{} {:.2} MB",
        "Heap usage:".bright_cyan(),
        report.heap_usage_mb
    );
    println!(
        "{} {:.2} MB",
        "Heap capacity:".bright_cyan(),
        report.heap_capacity_mb
    );
    println!(
        "{} {:.2} MB",
        "External usage:".bright_cyan(),
        report.external_usage_mb
    );

    if !report.top_process_buckets.is_empty() {
        println!();
        println!("{}", "Top process memory buckets".bright_white().bold());
        for entry in &report.top_process_buckets {
            match &entry.description {
                Some(description) => {
                    println!(
                        "  - {}: {:.2} MB ({})",
                        entry.name, entry.size_mb, description
                    );
                }
                None => println!("  - {}: {:.2} MB", entry.name, entry.size_mb),
            }
        }
    }

    if !report.top_allocations.is_empty() {
        println!();
        println!("{}", "Top allocations".bright_white().bold());
        for entry in &report.top_allocations {
            println!(
                "  - {}: {:.2} MB current, {} instances",
                entry.class, entry.bytes_current_mb, entry.instances_current
            );
        }
    }
}

pub fn print_network_report(report: &NetworkToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Duration:".bright_cyan(), report.duration_secs);
    println!(
        "{} {}",
        "HTTP requests:".bright_cyan(),
        report.total_requests
    );
    println!(
        "{} {}",
        "Failed requests:".bright_cyan(),
        report.failed_requests
    );
    println!(
        "{} {}",
        "Socket entries:".bright_cyan(),
        report.socket_count
    );
    println!(
        "{} {} bytes",
        "Received bytes:".bright_cyan(),
        report.total_bytes_received
    );
    println!(
        "{} {} bytes",
        "Socket read bytes:".bright_cyan(),
        report.total_socket_read_bytes
    );
    println!(
        "{} {} bytes",
        "Socket write bytes:".bright_cyan(),
        report.total_socket_write_bytes
    );
    println!(
        "{} {:.2} ms",
        "Max latency:".bright_cyan(),
        report.max_latency_ms
    );
    if !report.requests.is_empty() {
        println!();
        println!("{}", "Slowest requests".bright_white().bold());
        for request in &report.requests {
            println!(
                "  - {} {} [{}] {:.2} ms",
                request.method.as_deref().unwrap_or("?"),
                request.uri.as_deref().unwrap_or("?"),
                request.status.unwrap_or(0),
                request.duration_ms.unwrap_or_default()
            );
        }
    }
    if !report.sockets.is_empty() {
        println!();
        println!("{}", "Busiest sockets".bright_white().bold());
        for socket in &report.sockets {
            println!(
                "  - {}:{} [{}] read={} write={} status={}",
                socket.address.as_deref().unwrap_or("?"),
                socket.port.unwrap_or(0),
                socket.socket_type.as_deref().unwrap_or("?"),
                socket.read_bytes,
                socket.write_bytes,
                socket.status.as_deref().unwrap_or("?")
            );
        }
    }
}

pub fn print_performance_report(report: &PerformanceToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Duration:".bright_cyan(), report.duration_secs);
    println!(
        "{} {}",
        "Timeline events:".bright_cyan(),
        report.timeline_event_count
    );
    if let Some(frames) = &report.frames {
        println!(
            "{} {} ({} janky, avg {:.1} ms, worst {:.1} ms)",
            "Frames:".bright_cyan(),
            frames.total_frames,
            frames.jank_frames,
            frames.avg_frame_ms,
            frames.worst_frame_ms
        );
    }
    if !report.top_event_counts.is_empty() {
        println!();
        println!("{}", "Top event counts".bright_white().bold());
        for event in &report.top_event_counts {
            println!("  - {}: {}", event.name, event.count);
        }
    }
    if !report.top_duration_events.is_empty() {
        println!();
        println!("{}", "Slowest events".bright_white().bold());
        for event in &report.top_duration_events {
            println!("  - {}: {:.2} ms", event.name, event.duration_ms);
        }
    }
}

pub fn print_profiler_report(report: &ProfilerToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Duration:".bright_cyan(), report.duration_secs);
    println!("{} {}", "Sample count:".bright_cyan(), report.sample_count);
    if let Some(sample_period_micros) = report.sample_period_micros {
        println!(
            "{} {} µs",
            "Sample period:".bright_cyan(),
            sample_period_micros
        );
    }
    if let Some(max_stack_depth) = report.max_stack_depth {
        println!("{} {}", "Max stack depth:".bright_cyan(), max_stack_depth);
    }
    if !report.hot_functions.is_empty() {
        println!();
        println!("{}", "Hot functions".bright_white().bold());
        for function in &report.hot_functions {
            println!("  - {}: {}", function.name, function.samples);
        }
    }
}

pub fn print_debugger_report(report: &DebuggerToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    if let Some(name) = &report.isolate_name {
        println!("{} {}", "Isolate name:".bright_cyan(), name);
    }
    println!(
        "{} {}",
        "System isolate:".bright_cyan(),
        report.is_system_isolate
    );
    if let Some(kind) = &report.pause_event_kind {
        println!("{} {}", "Pause event:".bright_cyan(), kind);
    }
    if let Some(mode) = &report.exception_pause_mode {
        println!("{} {}", "Exception pause mode:".bright_cyan(), mode);
    }
    println!("{} {}", "Stack frames:".bright_cyan(), report.frame_count);
    if !report.frames.is_empty() {
        println!();
        println!("{}", "Top stack frames".bright_white().bold());
        for frame in &report.frames {
            println!(
                "  - {} ({})",
                frame.function.as_deref().unwrap_or("<unknown>"),
                frame.script_uri.as_deref().unwrap_or("?")
            );
        }
    }
}

pub fn print_rebuilds_report(report: &RebuildsToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    if !report.stats_enabled {
        println!(
            "{}",
            "  Note: rebuild profiling is off — start the app with `--profile-widget-builds` or call `WidgetsBinding.instance.deferFirstFrame` in profile mode for accurate counts."
                .yellow()
        );
    }
    println!(
        "{} {}",
        "Tracked widgets:".bright_cyan(),
        report.total_widgets
    );
    println!(
        "{} {}",
        "Total rebuilds:".bright_cyan(),
        report.total_rebuilds
    );
    if !report.top_widgets.is_empty() {
        println!();
        println!("{}", "Hot rebuilders".bright_white().bold());
        for entry in &report.top_widgets {
            match &entry.location {
                Some(loc) => println!("  - {} × {}  ({})", entry.widget, entry.count, loc),
                None => println!("  - {} × {}", entry.widget, entry.count),
            }
        }
    }
}

pub fn print_inspector_report(report: &InspectorToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!(
        "{} {}",
        "Widget tree nodes:".bright_cyan(),
        report.total_nodes
    );
    println!("{} {}", "Max depth:".bright_cyan(), report.max_depth);
    if let Some(root) = &report.root {
        println!(
            "{} {} ({} children)",
            "Root:".bright_cyan(),
            root.widget,
            root.child_count
        );
        if let Some(loc) = &root.creation_location {
            println!("  at {}", loc.dimmed());
        }
    }
    if let Some(selected) = &report.selected {
        println!();
        println!("{}", "Selected widget".bright_white().bold());
        println!("  - {}", selected.widget);
        if let Some(desc) = &selected.description {
            println!("    {}", desc.dimmed());
        }
        if let Some(loc) = &selected.creation_location {
            println!("    at {}", loc.dimmed());
        }
    }
    if !report.top_widgets.is_empty() {
        println!();
        println!("{}", "Most common widgets".bright_white().bold());
        for entry in &report.top_widgets {
            println!("  - {} × {}", entry.widget, entry.count);
        }
    }
    if !report.top_rebuilders.is_empty() {
        println!();
        println!("{}", "Top rebuilders".bright_white().bold());
        for entry in &report.top_rebuilders {
            println!("  - {} × {}", entry.widget, entry.count);
        }
    }
}

pub fn print_reload_report(report: &ReloadToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}", "Mode:".bright_cyan(), report.mode);
    if report.success {
        println!(
            "{} {} in {} ms",
            "Result:".bright_cyan(),
            "success".green().bold(),
            report.elapsed_ms
        );
    } else {
        println!(
            "{} {} in {} ms",
            "Result:".bright_cyan(),
            "failed".red().bold(),
            report.elapsed_ms
        );
    }
    if let Some(reason) = &report.reason {
        println!("{} {}", "Reason:".bright_cyan(), reason);
    }
    if let Some(libs) = report.reloaded_libraries {
        println!("{} {}", "Libraries reloaded:".bright_cyan(), libs);
    }
    println!(
        "{} {}",
        "Widgets reassembled:".bright_cyan(),
        report.reassembled
    );
    if report.mode == "restart" {
        println!(
            "{}",
            "  Note: full hot restart (state reset) requires `flutter run` to be the controlling process. \
This forces a reload of all sources and reassembles the widget tree, but constructor state is preserved.".dimmed()
        );
    }
}

pub fn print_logging_report(report: &LoggingToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Duration:".bright_cyan(), report.duration_secs);
    println!("{} {}", "Total events:".bright_cyan(), report.total_events);
    if !report.stream_counts.is_empty() {
        println!();
        println!("{}", "Stream counts".bright_white().bold());
        for count in &report.stream_counts {
            println!("  - {}: {}", count.name, count.count);
        }
    }
    if !report.entries.is_empty() {
        println!();
        println!("{}", "Recent log entries".bright_white().bold());
        for entry in &report.entries {
            println!(
                "  - [{}] {}",
                entry.stream,
                entry.message.as_deref().unwrap_or("<no message>")
            );
        }
    }
}

// ── Route log ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct RouteEvent {
    pub timestamp_micros: Option<i64>,
    pub kind: String,
    pub route: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RouteLogToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub duration_secs: u64,
    pub total_events: usize,
    pub events: Vec<RouteEvent>,
}

/// True when an `Extension` event kind reports a navigation/route change.
/// Flutter emits `Flutter.Navigation`; other routers use similar names.
pub fn is_navigation_kind(kind: &str) -> bool {
    kind.contains("Navigation") || kind.contains("Route")
}

/// Parse a single VM Service `streamNotify` payload into a `RouteEvent` if it is
/// a navigation extension event; otherwise `None`.
pub fn parse_route_event(params: &Value) -> Option<RouteEvent> {
    let event = &params["event"];
    let kind = event["extensionKind"].as_str()?;
    if !is_navigation_kind(kind) {
        return None;
    }
    let data = &event["extensionData"];
    let route = data["route"]["settings"]["name"]
        .as_str()
        .or_else(|| data["route"]["description"].as_str())
        .or_else(|| data["routeName"].as_str())
        .or_else(|| data["new"]["description"].as_str())
        .map(ToString::to_string);
    let timestamp_micros = event["timestamp"]
        .as_i64()
        .or_else(|| event["timestamp"].as_u64().map(|v| v as i64));
    Some(RouteEvent {
        timestamp_micros,
        kind: kind.to_string(),
        route,
    })
}

pub async fn collect_route_log(
    client: &VmServiceClient,
    vm_service_uri: &str,
    duration: Duration,
) -> Result<RouteLogToolReport> {
    let raw = client
        .collect_stream_events(&["Extension"], duration, DEFAULT_LOG_EVENT_LIMIT, |event| {
            parse_route_event(event).is_some()
        })
        .await?;

    let mut events: Vec<RouteEvent> = raw.iter().filter_map(parse_route_event).collect();
    events.sort_by_key(|e| e.timestamp_micros.unwrap_or_default());

    Ok(RouteLogToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        duration_secs: duration.as_secs(),
        total_events: events.len(),
        events,
    })
}

pub fn print_route_log(report: &RouteLogToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Duration:".bright_cyan(), report.duration_secs);
    println!(
        "{} {}",
        "Navigation events:".bright_cyan(),
        report.total_events
    );
    if report.events.is_empty() {
        println!(
            "{}",
            "  No navigation events captured. Drive the app during the window; \
             route reporting requires the app to emit Flutter.Navigation events."
                .yellow()
        );
        return;
    }
    println!();
    println!("{}", "Route timeline".bright_white().bold());
    for event in &report.events {
        println!(
            "  - [{}] {}",
            event.kind,
            event.route.as_deref().unwrap_or("<unnamed route>")
        );
    }
}

// ── Interaction trace (frames ↔ rebuilds) ───────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct FrameTraceSummary {
    pub total_frames: usize,
    pub jank_frames: usize,
    pub worst_frame_ms: f64,
    pub avg_frame_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub duration_secs: u64,
    pub jank_threshold_ms: f64,
    pub frames: FrameTraceSummary,
    pub top_rebuilders: Vec<RebuildEntry>,
}

/// Summarize frame timing from a VM timeline. A frame is a `traceEvent` named
/// `Frame` carrying a `dur` (microseconds); it is "jank" when its build time
/// exceeds `jank_threshold_ms`.
/// A request failed when it got a 4xx/5xx status, or finished without a
/// response (connection refused, DNS failure, TLS error, ...).
fn request_failed(request: &Value) -> bool {
    if let Some(status) = request["response"]["statusCode"].as_i64() {
        return status >= 400;
    }
    let has_error = !request["error"].is_null()
        || !request["response"]["error"].is_null()
        || !request["request"]["error"].is_null();
    let finished = !request["endTime"].is_null();
    has_error || finished
}

pub fn summarize_frame_timeline(timeline: &Value, jank_threshold_ms: f64) -> FrameTraceSummary {
    let trace_events = timeline["traceEvents"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut durations_ms: Vec<f64> = Vec::new();
    for event in &trace_events {
        if event["name"].as_str() != Some("Frame") {
            continue;
        }
        if let Some(dur) = event["dur"]
            .as_i64()
            .or_else(|| event["dur"].as_u64().map(|v| v as i64))
        {
            durations_ms.push(dur as f64 / 1000.0);
        }
    }

    let total_frames = durations_ms.len();
    let jank_frames = durations_ms
        .iter()
        .filter(|d| **d > jank_threshold_ms)
        .count();
    let worst_frame_ms = durations_ms.iter().cloned().fold(0.0f64, f64::max);
    let avg_frame_ms = if total_frames == 0 {
        0.0
    } else {
        durations_ms.iter().sum::<f64>() / total_frames as f64
    };

    FrameTraceSummary {
        total_frames,
        jank_frames,
        worst_frame_ms,
        avg_frame_ms,
    }
}

/// Summarize `Flutter.Frame` timings. A frame is janky when its build or
/// raster phase exceeds the threshold; its duration is the frame's total span.
pub fn summarize_flutter_frames(
    frames: &[crate::runtime::vm_events::FrameTiming],
    jank_threshold_ms: f64,
) -> FrameTraceSummary {
    let threshold_us = jank_threshold_ms * 1000.0;
    let durations_ms: Vec<f64> = frames
        .iter()
        .map(|f| f.elapsed_us as f64 / 1000.0)
        .collect();
    let total_frames = frames.len();
    let jank_frames = frames
        .iter()
        .filter(|f| f.build_us as f64 > threshold_us || f.raster_us as f64 > threshold_us)
        .count();
    let worst_frame_ms = durations_ms.iter().cloned().fold(0.0f64, f64::max);
    let avg_frame_ms = if total_frames == 0 {
        0.0
    } else {
        durations_ms.iter().sum::<f64>() / total_frames as f64
    };
    FrameTraceSummary {
        total_frames,
        jank_frames,
        worst_frame_ms,
        avg_frame_ms,
    }
}

pub async fn collect_trace_report(
    client: &VmServiceClient,
    vm_service_uri: &str,
    duration: Duration,
    jank_threshold_ms: f64,
) -> Result<TraceToolReport> {
    // Start listening for `Flutter.Frame` / rebuild events, drop anything
    // from before the window, then measure the window itself.
    client.take_frame_timings().await?;
    let _ = client.get_rebuild_counts().await;
    tokio::time::sleep(duration).await;
    let timings = client.take_frame_timings().await?;
    let frames = summarize_flutter_frames(&timings, jank_threshold_ms);

    let rebuilds = client.get_rebuild_counts().await.unwrap_or(Value::Null);
    let rebuild_summary = summarize_rebuilds(&rebuilds);

    Ok(TraceToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        duration_secs: duration.as_secs(),
        jank_threshold_ms,
        frames,
        top_rebuilders: rebuild_summary.top_widgets,
    })
}

pub fn print_trace_report(report: &TraceToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Window:".bright_cyan(), report.duration_secs);
    println!(
        "{} {} ({} janky > {:.0} ms)",
        "Frames:".bright_cyan(),
        report.frames.total_frames,
        report.frames.jank_frames,
        report.jank_threshold_ms
    );
    println!(
        "{} avg {:.1} ms · worst {:.1} ms",
        "Frame build:".bright_cyan(),
        report.frames.avg_frame_ms,
        report.frames.worst_frame_ms
    );
    if !report.top_rebuilders.is_empty() {
        println!();
        println!(
            "{}",
            "Likely jank contributors (hottest rebuilders)"
                .bright_white()
                .bold()
        );
        for entry in &report.top_rebuilders {
            match &entry.location {
                Some(loc) => println!("  - {} × {}  ({})", entry.widget, entry.count, loc),
                None => println!("  - {} × {}", entry.widget, entry.count),
            }
        }
    }
}

// ── Widget tree diff ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct TreeDiffEntry {
    pub signature: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TreeDiffToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub settle_secs: u64,
    pub before_nodes: usize,
    pub after_nodes: usize,
    pub added: Vec<TreeDiffEntry>,
    pub removed: Vec<TreeDiffEntry>,
}

/// Stable signature for a widget node: its type plus creation location when
/// available (so identical widget types at different call sites diff
/// independently).
fn tree_node_signature(node: &Value) -> String {
    let ty = inspector_widget_name(node).unwrap_or("<unknown>");
    let loc = node["creationLocation"]["file"].as_str().map(|file| {
        let line = node["creationLocation"]["line"].as_i64().unwrap_or(0);
        format!("{file}:{line}")
    });
    let mut signature = match loc {
        Some(loc) => format!("{ty} @ {loc}"),
        None => ty.to_string(),
    };
    // With previews on, text widgets carry their rendered text, so a label or
    // display change (`0` → `Error`) diffs even when no widget type changes.
    if let Some(text) = node["textPreview"].as_str() {
        let mut preview: String = text.chars().take(TEXT_PREVIEW_CHARS).collect();
        if text.chars().count() > TEXT_PREVIEW_CHARS {
            preview.push('…');
        }
        signature.push_str(&format!(" {preview:?}"));
    }
    signature
}

const TEXT_PREVIEW_CHARS: usize = 80;

/// The widget name of an inspector node. Real inspector nodes carry the
/// widget in `widgetRuntimeType` and the diagnostics class (for example
/// `_ElementDiagnosticableTreeNode`) in `type`, so a private `type` is skipped.
pub fn inspector_widget_name(node: &Value) -> Option<&str> {
    let ty = node["type"].as_str().filter(|t| !t.starts_with('_'));
    node["widgetRuntimeType"]
        .as_str()
        .or(ty)
        .or_else(|| node["description"].as_str())
        .or_else(|| node["type"].as_str())
}

/// The root node of an inspector reply. The VM Service wraps extension
/// results as `{"type": "_extensionType", "method": ..., "result": {...}}`,
/// so a top-level `type` is not proof that `tree` is itself a node.
pub fn inspector_root(tree: &Value) -> &Value {
    let wrapped = tree.get("type").and_then(Value::as_str) == Some("_extensionType");
    let is_node = !wrapped && (tree.get("type").is_some() || tree.get("children").is_some());
    match tree.get("result") {
        Some(result) if !is_node => result,
        _ => tree,
    }
}

/// Walk a widget-tree summary and count each node signature.
pub fn collect_tree_signatures(tree: &Value) -> std::collections::BTreeMap<String, i64> {
    let root = inspector_root(tree);
    let mut counts = std::collections::BTreeMap::new();
    walk_signatures(root, &mut counts);
    counts
}

fn walk_signatures(node: &Value, counts: &mut std::collections::BTreeMap<String, i64>) {
    if !node.is_object() {
        return;
    }
    *counts.entry(tree_node_signature(node)).or_insert(0) += 1;
    if let Some(children) = node["children"].as_array() {
        for child in children {
            walk_signatures(child, counts);
        }
    }
}

/// Diff two signature multisets into added / removed entries (sorted, descending
/// by magnitude). `added` = present-more-after; `removed` = present-more-before.
pub fn diff_tree_signatures(
    before: &std::collections::BTreeMap<String, i64>,
    after: &std::collections::BTreeMap<String, i64>,
) -> (Vec<TreeDiffEntry>, Vec<TreeDiffEntry>) {
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut keys: Vec<&String> = before.keys().chain(after.keys()).collect();
    keys.sort();
    keys.dedup();
    for key in keys {
        let delta = after.get(key).copied().unwrap_or(0) - before.get(key).copied().unwrap_or(0);
        if delta > 0 {
            added.push(TreeDiffEntry {
                signature: key.clone(),
                count: delta,
            });
        } else if delta < 0 {
            removed.push(TreeDiffEntry {
                signature: key.clone(),
                count: -delta,
            });
        }
    }
    added.sort_by_key(|e| std::cmp::Reverse(e.count));
    removed.sort_by_key(|e| std::cmp::Reverse(e.count));
    (added, removed)
}

pub async fn collect_tree_diff(
    client: &VmServiceClient,
    vm_service_uri: &str,
    settle: Duration,
) -> Result<TreeDiffToolReport> {
    let wait = async {
        tokio::time::sleep(settle).await;
        Ok(())
    };
    Ok(
        collect_tree_diff_around(client, vm_service_uri, settle, wait)
            .await?
            .0,
    )
}

/// [`collect_tree_diff`] with `between` run after the first snapshot and
/// before the second, e.g. steps that act in the app. Returns its output too.
pub async fn collect_tree_diff_around<T>(
    client: &VmServiceClient,
    vm_service_uri: &str,
    settle: Duration,
    between: impl std::future::Future<Output = Result<T>>,
) -> Result<(TreeDiffToolReport, T)> {
    let before = client
        .get_root_widget_tree_with_text()
        .await
        .unwrap_or(Value::Null);
    let before_counts = collect_tree_signatures(&before);
    let between = between.await?;
    let after = client
        .get_root_widget_tree_with_text()
        .await
        .unwrap_or(Value::Null);
    let after_counts = collect_tree_signatures(&after);

    let before_nodes = before_counts.values().map(|v| *v as usize).sum();
    let after_nodes = after_counts.values().map(|v| *v as usize).sum();
    let (added, removed) = diff_tree_signatures(&before_counts, &after_counts);

    let report = TreeDiffToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        settle_secs: settle.as_secs(),
        before_nodes,
        after_nodes,
        added,
        removed,
    };
    Ok((report, between))
}

pub fn print_tree_diff(report: &TreeDiffToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Settle window:".bright_cyan(), report.settle_secs);
    println!(
        "{} {} → {}",
        "Tree nodes:".bright_cyan(),
        report.before_nodes,
        report.after_nodes
    );
    if report.added.is_empty() && report.removed.is_empty() {
        println!("{}", "  No structural change between snapshots.".dimmed());
        return;
    }
    if !report.added.is_empty() {
        println!();
        println!("{}", "Added".green().bold());
        for entry in &report.added {
            println!("  + {} × {}", entry.signature, entry.count);
        }
    }
    if !report.removed.is_empty() {
        println!();
        println!("{}", "Removed".red().bold());
        for entry in &report.removed {
            println!("  - {} × {}", entry.signature, entry.count);
        }
    }
}

#[derive(Debug)]
struct NetworkSummaryData {
    total_requests: usize,
    failed_requests: usize,
    total_bytes_received: u64,
    max_latency_ms: f64,
    socket_count: usize,
    total_socket_read_bytes: u64,
    total_socket_write_bytes: u64,
    requests: Vec<NetworkRequestSummary>,
    sockets: Vec<SocketSummary>,
}

#[derive(Debug)]
struct PerformanceSummaryData {
    timeline_event_count: usize,
    top_event_counts: Vec<TimelineCount>,
    top_duration_events: Vec<TimelineDuration>,
}

#[derive(Debug)]
struct CpuSummaryData {
    sample_count: u64,
    sample_period_micros: Option<u64>,
    max_stack_depth: Option<u64>,
    hot_functions: Vec<HotFunction>,
}

#[derive(Debug)]
struct DebuggerSummaryData {
    isolate_name: Option<String>,
    is_system_isolate: bool,
    pause_event_kind: Option<String>,
    exception_pause_mode: Option<String>,
    frame_count: usize,
    frames: Vec<DebuggerFrame>,
}

#[derive(Debug)]
struct LoggingSummaryData {
    total_events: usize,
    stream_counts: Vec<TimelineCount>,
    entries: Vec<LogEntry>,
}

fn extract_process_buckets(process_memory: &Value, limit: usize) -> Vec<ProcessBucketEntry> {
    let mut buckets = process_memory["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some(ProcessBucketEntry {
                name: item["name"].as_str()?.to_string(),
                description: item["description"].as_str().map(ToString::to_string),
                size_mb: bytes_to_mb(item["size"].as_u64().unwrap_or(0)),
            })
        })
        .collect::<Vec<_>>();

    buckets.sort_by(|a, b| b.size_mb.partial_cmp(&a.size_mb).unwrap_or(Ordering::Equal));
    buckets.truncate(limit);
    buckets
}

fn extract_allocations(allocation_profile: &Value, limit: usize) -> Vec<AllocationEntry> {
    let mut allocations = allocation_profile["members"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| AllocationEntry {
            class: item["class"]["name"]
                .as_str()
                .unwrap_or("unknown")
                .to_string(),
            instances_current: item["instancesCurrent"].as_u64().unwrap_or(0),
            bytes_current_mb: bytes_to_mb(item["bytesCurrent"].as_u64().unwrap_or(0)),
            accumulated_size_mb: bytes_to_mb(item["accumulatedSize"].as_u64().unwrap_or(0)),
        })
        .filter(|entry| entry.bytes_current_mb > 0.0)
        .collect::<Vec<_>>();

    allocations.sort_by(|a, b| {
        b.bytes_current_mb
            .partial_cmp(&a.bytes_current_mb)
            .unwrap_or(Ordering::Equal)
    });
    allocations.truncate(limit);
    allocations
}

fn summarize_network(http_profile: &Value, socket_profile: &Value) -> NetworkSummaryData {
    let requests = http_profile["requests"]
        .as_array()
        .cloned()
        .unwrap_or_default();

    let mut request_summaries = requests
        .iter()
        .map(|request| NetworkRequestSummary {
            method: request["method"].as_str().map(ToString::to_string),
            uri: request["uri"].as_str().map(ToString::to_string),
            status: request["response"]["statusCode"]
                .as_i64()
                .or_else(|| request["response"]["statusCode"].as_u64().map(|s| s as i64)),
            duration_ms: duration_ms(request),
            content_length: request["response"]["contentLength"].as_u64(),
        })
        .collect::<Vec<_>>();

    request_summaries.sort_by(|a, b| {
        b.duration_ms
            .unwrap_or_default()
            .partial_cmp(&a.duration_ms.unwrap_or_default())
            .unwrap_or(Ordering::Equal)
    });
    request_summaries.truncate(DEFAULT_TOP_REQUESTS_LIMIT);

    let failed_requests = requests.iter().filter(|r| request_failed(r)).count();
    let total_bytes_received = requests
        .iter()
        .filter_map(|request| request["response"]["contentLength"].as_u64())
        .sum();
    let max_latency_ms = request_summaries
        .iter()
        .filter_map(|request| request.duration_ms)
        .fold(0.0f64, f64::max);

    let socket_values = socket_profile["sockets"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut sockets = socket_values
        .iter()
        .map(|socket| SocketSummary {
            id: socket["id"].as_str().map(ToString::to_string),
            address: socket["address"].as_str().map(ToString::to_string),
            port: socket["port"].as_u64(),
            socket_type: socket["socketType"].as_str().map(ToString::to_string),
            status: Some(
                if socket["endTime"].is_null() {
                    "Open"
                } else {
                    "Closed"
                }
                .to_string(),
            ),
            read_bytes: socket["readBytes"].as_u64().unwrap_or(0),
            write_bytes: socket["writeBytes"].as_u64().unwrap_or(0),
            last_read_time: socket["lastReadTime"]
                .as_i64()
                .or_else(|| socket["lastReadTime"].as_u64().map(|v| v as i64)),
            last_write_time: socket["lastWriteTime"]
                .as_i64()
                .or_else(|| socket["lastWriteTime"].as_u64().map(|v| v as i64)),
        })
        .collect::<Vec<_>>();
    sockets.sort_by(|a, b| {
        let a_bytes = a.read_bytes + a.write_bytes;
        let b_bytes = b.read_bytes + b.write_bytes;
        b_bytes.cmp(&a_bytes)
    });
    sockets.truncate(DEFAULT_TOP_SOCKETS_LIMIT);

    let total_socket_read_bytes = socket_values
        .iter()
        .filter_map(|socket| socket["readBytes"].as_u64())
        .sum();
    let total_socket_write_bytes = socket_values
        .iter()
        .filter_map(|socket| socket["writeBytes"].as_u64())
        .sum();

    NetworkSummaryData {
        total_requests: requests.len(),
        failed_requests,
        total_bytes_received,
        max_latency_ms,
        socket_count: socket_values.len(),
        total_socket_read_bytes,
        total_socket_write_bytes,
        requests: request_summaries,
        sockets,
    }
}

fn summarize_performance(timeline: &Value) -> PerformanceSummaryData {
    let trace_events = timeline["traceEvents"]
        .as_array()
        .cloned()
        .unwrap_or_default();

    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut durations = Vec::new();
    // Open `B` (begin) events per thread; the engine and framework emit
    // begin/end pairs rather than complete (`X`) events with a `dur`.
    let mut open: HashMap<String, Vec<(String, f64)>> = HashMap::new();
    for event in &trace_events {
        let phase = event["ph"].as_str().unwrap_or("");
        let tid = event["tid"].to_string();
        let ts = event["ts"].as_f64();
        if phase == "E" {
            if let (Some((name, begin)), Some(end)) = (open.get_mut(&tid).and_then(Vec::pop), ts) {
                durations.push(TimelineDuration {
                    name,
                    duration_ms: (end - begin).max(0.0) / 1000.0,
                });
            }
            continue;
        }
        let name = event["name"].as_str().unwrap_or("unknown").to_string();
        *counts.entry(name.clone()).or_insert(0) += 1;
        if phase == "B" {
            if let Some(ts) = ts {
                open.entry(tid).or_default().push((name, ts));
            }
            continue;
        }
        if let Some(dur) = event["dur"]
            .as_i64()
            .or_else(|| event["dur"].as_u64().map(|v| v as i64))
        {
            durations.push(TimelineDuration {
                name,
                duration_ms: dur as f64 / 1000.0,
            });
        }
    }

    let mut top_event_counts = counts
        .into_iter()
        .map(|(name, count)| TimelineCount { name, count })
        .collect::<Vec<_>>();
    top_event_counts.sort_by_key(|e| std::cmp::Reverse(e.count));
    top_event_counts.truncate(DEFAULT_TOP_TIMELINE_COUNTS_LIMIT);

    durations.sort_by(|a, b| {
        b.duration_ms
            .partial_cmp(&a.duration_ms)
            .unwrap_or(Ordering::Equal)
    });
    durations.truncate(DEFAULT_TOP_TIMELINE_DURATIONS_LIMIT);

    PerformanceSummaryData {
        timeline_event_count: trace_events.len(),
        top_event_counts,
        top_duration_events: durations,
    }
}

/// Hot functions from a `getCpuSamples` response, ranked by top-of-stack samples.
pub(crate) fn hot_functions_from_cpu_samples(cpu_samples: &Value) -> Vec<HotFunction> {
    summarize_cpu_samples(cpu_samples).hot_functions
}

fn summarize_cpu_samples(cpu_samples: &Value) -> CpuSummaryData {
    let functions = cpu_samples["functions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut function_counts: HashMap<String, u64> = HashMap::new();
    if let Some(samples) = cpu_samples["samples"].as_array() {
        for sample in samples {
            let resolved_name = sample["stack"]
                .as_array()
                .and_then(|stack| stack.first())
                .and_then(|top_frame| {
                    frame_index_from_value(top_frame)
                        .and_then(|index| resolve_profile_function_name(&functions, index))
                        .or_else(|| {
                            top_frame["function"]["name"]
                                .as_str()
                                .or_else(|| top_frame["name"].as_str())
                                .map(ToString::to_string)
                        })
                })
                .or_else(|| sample["vmTag"].as_str().map(ToString::to_string));
            // Skip samples with neither a resolvable top frame nor a vmTag —
            // counting them as "<unknown>" pollutes hot-function rankings and
            // makes ordering non-deterministic when ties form.
            let Some(name) = resolved_name else { continue };
            *function_counts.entry(name).or_insert(0) += 1;
        }
    }

    let mut hot_functions = function_counts
        .into_iter()
        .map(|(name, samples)| HotFunction { name, samples })
        .collect::<Vec<_>>();
    hot_functions.sort_by_key(|e| std::cmp::Reverse(e.samples));
    hot_functions.truncate(DEFAULT_TOP_HOT_FUNCTIONS_LIMIT);

    CpuSummaryData {
        sample_count: cpu_samples["sampleCount"].as_u64().unwrap_or_else(|| {
            cpu_samples["samples"]
                .as_array()
                .map_or(0, |samples| samples.len() as u64)
        }),
        sample_period_micros: cpu_samples["samplePeriod"].as_u64(),
        max_stack_depth: cpu_samples["maxStackDepth"].as_u64().or_else(|| {
            cpu_samples["samples"].as_array().and_then(|samples| {
                samples
                    .iter()
                    .filter_map(|sample| sample["stack"].as_array().map(|stack| stack.len() as u64))
                    .max()
            })
        }),
        hot_functions,
    }
}

fn frame_index_from_value(value: &Value) -> Option<usize> {
    value
        .as_u64()
        .map(|index| index as usize)
        .or_else(|| value.as_i64().map(|index| index as usize))
}

fn resolve_profile_function_name(functions: &[Value], index: usize) -> Option<String> {
    let function = functions.get(index)?;
    function["function"]["name"]
        .as_str()
        .or_else(|| function["name"].as_str())
        .map(ToString::to_string)
}

fn summarize_debugger(isolate: &Value, stack: Option<&Value>) -> DebuggerSummaryData {
    let frames = stack
        .and_then(|stack| stack["frames"].as_array())
        .into_iter()
        .flatten()
        .map(|frame| DebuggerFrame {
            function: frame["function"]["name"].as_str().map(ToString::to_string),
            code: frame["code"]["name"].as_str().map(ToString::to_string),
            script_uri: frame["location"]["script"]["uri"]
                .as_str()
                .map(ToString::to_string),
            token_pos: frame["location"]["tokenPos"]
                .as_i64()
                .or_else(|| frame["location"]["tokenPos"].as_u64().map(|v| v as i64)),
        })
        .collect::<Vec<_>>();

    DebuggerSummaryData {
        isolate_name: isolate["name"].as_str().map(ToString::to_string),
        is_system_isolate: isolate["isSystemIsolate"].as_bool().unwrap_or(false),
        pause_event_kind: isolate["pauseEvent"]["kind"]
            .as_str()
            .map(ToString::to_string),
        exception_pause_mode: isolate["exceptionPauseMode"]
            .as_str()
            .map(ToString::to_string),
        frame_count: frames.len(),
        frames,
    }
}

fn summarize_logging(events: &[Value]) -> LoggingSummaryData {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut entries = events.iter().map(extract_log_entry).collect::<Vec<_>>();

    for entry in &entries {
        *counts.entry(entry.stream.clone()).or_insert(0) += 1;
    }

    entries.sort_by(|a, b| {
        b.timestamp_micros
            .unwrap_or_default()
            .cmp(&a.timestamp_micros.unwrap_or_default())
    });

    let mut stream_counts = counts
        .into_iter()
        .map(|(name, count)| TimelineCount { name, count })
        .collect::<Vec<_>>();
    stream_counts.sort_by_key(|e| std::cmp::Reverse(e.count));

    LoggingSummaryData {
        total_events: events.len(),
        stream_counts,
        entries,
    }
}

fn extract_log_entry(params: &Value) -> LogEntry {
    let stream = params["streamId"].as_str().unwrap_or("unknown").to_string();
    let event = &params["event"];
    let timestamp_micros = event["timestamp"]
        .as_i64()
        .or_else(|| event["timestamp"].as_u64().map(|v| v as i64));

    let (kind, message, logger_name, level) = match stream.as_str() {
        "Stdout" | "Stderr" => (
            stream.to_lowercase(),
            decode_event_bytes(event["bytes"].as_str()),
            None,
            None,
        ),
        "Logging" => (
            event["kind"].as_str().unwrap_or("logging").to_string(),
            event["logRecord"]["message"]["valueAsString"]
                .as_str()
                .map(ToString::to_string)
                .or_else(|| {
                    event["logRecord"]["message"]
                        .as_str()
                        .map(ToString::to_string)
                }),
            event["logRecord"]["loggerName"]
                .as_str()
                .map(ToString::to_string),
            event["logRecord"]["level"]
                .as_i64()
                .or_else(|| event["logRecord"]["level"].as_u64().map(|v| v as i64)),
        ),
        _ => (
            event["kind"].as_str().unwrap_or(&stream).to_string(),
            event["extensionData"]["data"]
                .as_str()
                .map(ToString::to_string)
                .or_else(|| Some(event.to_string())),
            None,
            None,
        ),
    };

    LogEntry {
        stream,
        kind,
        timestamp_micros,
        message,
        logger_name,
        level,
    }
}

fn decode_event_bytes(bytes: Option<&str>) -> Option<String> {
    let bytes = bytes?;
    match STANDARD.decode(bytes) {
        Ok(decoded) => Some(String::from_utf8_lossy(&decoded).to_string()),
        Err(_) => Some(bytes.to_string()),
    }
}

fn duration_ms(request: &Value) -> Option<f64> {
    match (
        request["startTime"]
            .as_i64()
            .or_else(|| request["startTime"].as_u64().map(|v| v as i64)),
        request["endTime"]
            .as_i64()
            .or_else(|| request["endTime"].as_u64().map(|v| v as i64)),
    ) {
        (Some(start), Some(end)) if end >= start => Some((end - start) as f64 / 1000.0),
        _ => None,
    }
}

fn bytes_to_mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

#[derive(Debug)]
struct RebuildSummary {
    total_widgets: usize,
    total_rebuilds: u64,
    top_widgets: Vec<RebuildEntry>,
    stats_enabled: bool,
}

fn summarize_rebuilds(raw: &Value) -> RebuildSummary {
    // The inspector returns either {"events": [{"name", "count", "location"}, ...]}
    // or {"data": [...]} depending on Flutter version. Be lenient about shape.
    let entries_array = raw["events"]
        .as_array()
        .or_else(|| raw["data"].as_array())
        .or_else(|| raw["counts"].as_array());

    let mut entries: Vec<RebuildEntry> = Vec::new();
    let mut stats_enabled = false;
    let mut total_rebuilds: u64 = 0;

    if let Some(arr) = entries_array {
        stats_enabled = !arr.is_empty();
        for item in arr {
            let widget = item["name"]
                .as_str()
                .or_else(|| item["widget"].as_str())
                .unwrap_or("<unknown>")
                .to_string();
            let count = item["count"].as_u64().unwrap_or(0);
            total_rebuilds += count;
            let location = item["location"]["file"]
                .as_str()
                .map(|f| {
                    let line = item["location"]["line"].as_i64().unwrap_or(0);
                    format!("{}:{}", f, line)
                })
                .or_else(|| item["location"].as_str().map(String::from));
            entries.push(RebuildEntry {
                widget,
                count,
                location,
            });
        }
    } else if raw.is_object() && raw.get("enabled").is_none() {
        // Fallback: object keyed by widget name → count
        if let Some(obj) = raw.as_object() {
            stats_enabled = !obj.is_empty();
            for (k, v) in obj {
                let count = v.as_u64().unwrap_or(0);
                total_rebuilds += count;
                entries.push(RebuildEntry {
                    widget: k.clone(),
                    count,
                    location: None,
                });
            }
        }
    }

    // Live tracking reports `enabled` explicitly: no rebuilds is not "disabled".
    if let Some(enabled) = raw["enabled"].as_bool() {
        stats_enabled = enabled;
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.count));
    let total_widgets = entries.len();
    entries.truncate(DEFAULT_TOP_HOT_FUNCTIONS_LIMIT);

    RebuildSummary {
        total_widgets,
        total_rebuilds,
        top_widgets: entries,
        stats_enabled,
    }
}

#[derive(Debug)]
struct InspectorTreeSummary {
    total_nodes: usize,
    max_depth: usize,
    root: Option<InspectorNode>,
    top_widgets: Vec<RebuildEntry>,
}

const INSPECTOR_TOP_WIDGETS: usize = 15;

#[derive(Default)]
struct InspectorWalk {
    total: usize,
    max_depth: usize,
    /// widget -> (instances, first creation location)
    counts: HashMap<String, (u64, Option<String>)>,
}

fn summarize_inspector_tree(tree: &Value) -> InspectorTreeSummary {
    let root_value = inspector_root(tree);

    if root_value.is_null() || !root_value.is_object() {
        return InspectorTreeSummary {
            total_nodes: 0,
            max_depth: 0,
            root: None,
            top_widgets: Vec::new(),
        };
    }

    let mut walk = InspectorWalk::default();
    walk_inspector(root_value, 1, &mut walk);

    let mut top_widgets: Vec<RebuildEntry> = walk
        .counts
        .into_iter()
        .map(|(widget, (count, location))| RebuildEntry {
            widget,
            count,
            location,
        })
        .collect();
    top_widgets.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.widget.cmp(&b.widget)));
    top_widgets.truncate(INSPECTOR_TOP_WIDGETS);

    InspectorTreeSummary {
        total_nodes: walk.total,
        max_depth: walk.max_depth,
        root: summarize_inspector_node(root_value),
        top_widgets,
    }
}

fn walk_inspector(node: &Value, depth: usize, walk: &mut InspectorWalk) {
    if !node.is_object() {
        return;
    }
    walk.total += 1;
    if depth > walk.max_depth {
        walk.max_depth = depth;
    }
    if let Some(name) = inspector_widget_name(node) {
        let location = node["creationLocation"]["file"].as_str().map(|file| {
            let line = node["creationLocation"]["line"].as_i64().unwrap_or(0);
            format!("{}:{}", file, line)
        });
        let entry = walk.counts.entry(name.to_string()).or_insert((0, None));
        entry.0 += 1;
        if entry.1.is_none() {
            entry.1 = location;
        }
    }
    if let Some(children) = node["children"].as_array() {
        for child in children {
            walk_inspector(child, depth + 1, walk);
        }
    }
}

fn summarize_inspector_node(node: &Value) -> Option<InspectorNode> {
    // Unwrap `{"type": "_extensionType", "result": ...}`; with nothing selected
    // the inner result is null.
    let wrapped = node.get("type").and_then(Value::as_str) == Some("_extensionType");
    let node = if wrapped { &node["result"] } else { node };
    if node.is_null() || !node.is_object() {
        return None;
    }
    let widget = inspector_widget_name(node)
        .unwrap_or("<unknown>")
        .to_string();
    let description = node["description"].as_str().map(String::from);
    let creation_location = node["creationLocation"]["file"]
        .as_str()
        .map(|file| {
            let line = node["creationLocation"]["line"].as_i64().unwrap_or(0);
            format!("{}:{}", file, line)
        })
        .or_else(|| {
            node["createdByLocalProject"]
                .as_bool()
                .filter(|b| *b)
                .and_then(|_| node["creationLocation"].as_str().map(String::from))
        });
    let child_count = node["children"].as_array().map(|c| c.len()).unwrap_or(0);
    Some(InspectorNode {
        widget,
        description,
        creation_location,
        child_count,
    })
}

#[cfg(test)]
mod tests {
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
}

//! Report types returned by the runtime tools.

use super::*;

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
pub(super) const PERFORMANCE_JANK_MS: f64 = 16.0;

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

//! Network measurement for `falcon runtime-check`.
//!
//! Dart's `HttpClient` records nothing in `ext.dart.io.getHttpProfile` until
//! `ext.dart.io.httpEnableTimelineLogging` is on, so an empty profile only
//! means "no traffic" when profiling was enabled and the profile could be
//! read. [`NetworkCapture`] keeps track of both, and [`analyze_network_with`]
//! turns it and the sampled profiles into a [`NetworkSummary`] that says
//! whether the network was measured at all.

use super::connection::VmServiceClient;
use super::diagnostics::RuntimeSnapshot;
use anyhow::Result;
use serde_json::Value;

/// What the network output tells the reader about its blind spot.
pub const DART_ONLY_NOTE: &str =
    "Only Dart-side traffic (dart:io HttpClient and sockets) is visible; \
     native plugin traffic is not.";

/// What runtime-check managed to switch on and read for network traffic.
#[derive(Debug, Clone, Default)]
pub struct NetworkCapture {
    /// `ext.dart.io.httpEnableTimelineLogging` accepted `enabled: true`.
    pub http_logging_enabled: bool,
    /// `ext.dart.io.socketProfilingEnabled` accepted `enabled: true`.
    pub socket_profiling_enabled: bool,
    /// Why HTTP profiling could not be enabled, when it wasn't.
    pub enable_error: Option<String>,
    /// HTTP profile reads that returned a profile.
    pub http_reads_ok: u32,
    /// HTTP profile reads that failed or returned something else.
    pub http_read_failures: u32,
    /// The error from the most recent failed HTTP profile read.
    pub last_read_error: Option<String>,
    /// The most recent socket profile that could be read.
    pub socket_profile: Option<Value>,
}

impl NetworkCapture {
    /// Measured means profiling was on and at least one profile was read.
    pub fn measured(&self) -> bool {
        self.http_logging_enabled && self.http_reads_ok > 0
    }

    /// Why the network was not measured; `None` when it was.
    pub fn not_measured_reason(&self) -> Option<String> {
        if !self.http_logging_enabled {
            return Some(match &self.enable_error {
                Some(err) => format!("HTTP profiling could not be enabled ({err})."),
                None => "HTTP profiling was not enabled for this run.".to_string(),
            });
        }
        if self.http_reads_ok == 0 {
            let reads = self.http_read_failures;
            return Some(match &self.last_read_error {
                Some(err) => format!(
                    "The HTTP profile could not be read ({reads} of {reads} reads failed; last error: {err})."
                ),
                None => "The HTTP profile was never read.".to_string(),
            });
        }
        None
    }

    /// Record one HTTP profile read. Returns the profile, or `Value::Null`
    /// when the read failed, so a failure never looks like an empty profile.
    pub fn record_http_read(&mut self, read: Result<Value>) -> Value {
        match read {
            Ok(profile) if profile["requests"].is_array() => {
                self.http_reads_ok += 1;
                profile
            }
            Ok(other) => {
                self.http_read_failures += 1;
                self.last_read_error = Some(unexpected_response(&other));
                Value::Null
            }
            Err(err) => {
                self.http_read_failures += 1;
                self.last_read_error = Some(err.to_string());
                Value::Null
            }
        }
    }

    /// Record a socket profile read; keeps the profile when it is one.
    pub fn record_socket_read(&mut self, read: Result<Value>) {
        if let Ok(profile) = read {
            if profile["sockets"].is_array() {
                self.socket_profile = Some(profile);
            }
        }
    }

    /// Sockets in the last socket profile, when socket profiling worked.
    pub fn socket_count(&self) -> Option<u64> {
        if !self.socket_profiling_enabled {
            return None;
        }
        self.socket_profile
            .as_ref()
            .and_then(|p| p["sockets"].as_array())
            .map(|sockets| sockets.len() as u64)
    }

    /// One line for the console saying what network profiling is on.
    pub fn status_line(&self) -> String {
        match (self.http_logging_enabled, self.socket_profiling_enabled) {
            (true, true) => "Enabled HTTP and socket profiling (old profiles cleared)".to_string(),
            (true, false) => {
                "Enabled HTTP profiling (old profile cleared); socket profiling unavailable"
                    .to_string()
            }
            (false, _) => self
                .not_measured_reason()
                .unwrap_or_default()
                .trim_end_matches('.')
                .to_string(),
        }
    }
}

fn unexpected_response(value: &Value) -> String {
    match value["type"].as_str() {
        Some(kind) => format!("VM Service returned `{kind}` instead of an HTTP profile"),
        None => "VM Service returned no `requests` list".to_string(),
    }
}

/// Turn on HTTP and socket profiling and clear what was recorded before.
///
/// A paused isolate does not answer service extensions, so nothing is tried.
pub async fn enable_network_profiling(
    client: &VmServiceClient,
    isolate_paused: bool,
) -> NetworkCapture {
    let mut capture = NetworkCapture::default();
    if isolate_paused {
        capture.enable_error = Some("the isolate is paused".to_string());
        return capture;
    }
    match client.enable_http_timeline_logging(true).await {
        Ok(_) => capture.http_logging_enabled = true,
        Err(err) => capture.enable_error = Some(err.to_string()),
    }
    capture.socket_profiling_enabled = client.enable_socket_profiling(true).await.is_ok();
    if capture.http_logging_enabled {
        let _ = client.clear_http_profile().await;
    }
    if capture.socket_profiling_enabled {
        let _ = client.clear_socket_profile().await;
    }
    capture
}

// ──────────────────────────────────────────────────────────────────────
// Analysis
// ──────────────────────────────────────────────────────────────────────

/// Computed network summary.
#[derive(Debug, Clone)]
pub struct NetworkSummary {
    /// Profiling was enabled and at least one HTTP profile read succeeded.
    pub measured: bool,
    /// Why the network was not measured; `None` when it was.
    pub not_measured_reason: Option<String>,
    pub total_requests: u64,
    pub failed_requests: u64,
    pub avg_latency_ms: f64,
    pub max_latency_ms: f64,
    pub total_bytes_received: u64,
    /// Sockets seen by dart:io socket profiling; `None` when it was off.
    pub socket_count: Option<u64>,
    /// HTTP profile reads that succeeded and failed.
    pub profile_reads_ok: u32,
    pub profile_read_failures: u32,
}

/// Summarise snapshots without knowing whether profiling was on, so the
/// result is reported as not measured.
pub fn analyze_network(snapshots: &[RuntimeSnapshot]) -> NetworkSummary {
    analyze_network_with(snapshots, &NetworkCapture::default())
}

/// Summarise the last readable HTTP profile in `snapshots`, together with
/// what `capture` says about whether the network was measured.
pub fn analyze_network_with(
    snapshots: &[RuntimeSnapshot],
    capture: &NetworkCapture,
) -> NetworkSummary {
    // The profile is cumulative, so the latest one that could be read holds
    // every request; failed reads are stored as `Value::Null`.
    let requests: &[Value] = snapshots
        .iter()
        .rev()
        .find_map(|s| s.http_profile["requests"].as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let failed = requests
        .iter()
        .filter(|r| {
            r["response"]["statusCode"]
                .as_u64()
                .is_none_or(|c| c >= 400)
        })
        .count() as u64;

    let latencies: Vec<f64> = requests
        .iter()
        .filter_map(|r| r["endTime"].as_f64().zip(r["startTime"].as_f64()))
        .map(|(end, start)| (end - start) / 1000.0) // micros → ms
        .collect();
    let avg_latency_ms = if latencies.is_empty() {
        0.0
    } else {
        latencies.iter().sum::<f64>() / latencies.len() as f64
    };
    let max_latency_ms = latencies.iter().cloned().fold(0.0f64, f64::max);

    let total_bytes_received = requests
        .iter()
        .filter_map(|r| r["response"]["contentLength"].as_u64())
        .sum();

    NetworkSummary {
        measured: capture.measured(),
        not_measured_reason: capture.not_measured_reason(),
        total_requests: requests.len() as u64,
        failed_requests: failed,
        avg_latency_ms,
        max_latency_ms,
        total_bytes_received,
        socket_count: capture.socket_count(),
        profile_reads_ok: capture.http_reads_ok,
        profile_read_failures: capture.http_read_failures,
    }
}

/// A byte count for people: `26 B`, `1.5 KB`, `3.2 MB`.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{:.1} MB", b / (KB * KB))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn small_byte_counts_are_shown_in_bytes() {
        assert_eq!(super::format_bytes(26), "26 B");
        assert_eq!(super::format_bytes(1536), "1.5 KB");
        assert_eq!(super::format_bytes(3 * 1024 * 1024), "3.0 MB");
    }

    use super::*;
    use crate::runtime::connection::{MemoryUsage, RenderingStats};
    use anyhow::anyhow;
    use serde_json::json;

    fn snap(http_profile: Value) -> RuntimeSnapshot {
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
            cpu_samples: Value::Null,
            http_profile,
            timeline_events: Value::Null,
            allocation_profile: Value::Null,
            rebuild_counts: Value::Null,
        }
    }

    fn enabled() -> NetworkCapture {
        NetworkCapture {
            http_logging_enabled: true,
            socket_profiling_enabled: true,
            ..NetworkCapture::default()
        }
    }

    #[test]
    fn failed_read_is_null_not_empty_profile() {
        let mut capture = enabled();
        let value = capture.record_http_read(Err(anyhow!("VM Service did not answer")));
        assert!(value.is_null());
        assert_eq!(capture.http_read_failures, 1);
        assert!(!capture.measured());
        let reason = capture.not_measured_reason().unwrap();
        assert!(reason.contains("could not be read"), "{reason}");
        assert!(reason.contains("VM Service did not answer"), "{reason}");
    }

    #[test]
    fn response_without_requests_counts_as_failed_read() {
        let mut capture = enabled();
        let value = capture.record_http_read(Ok(json!({"type": "Sentinel"})));
        assert!(value.is_null());
        assert_eq!(capture.http_reads_ok, 0);
        assert!(capture.last_read_error.unwrap().contains("Sentinel"));
    }

    #[test]
    fn empty_profile_read_is_measured() {
        let mut capture = enabled();
        let value = capture.record_http_read(Ok(json!({"type": "HttpProfile", "requests": []})));
        assert_eq!(value["requests"], json!([]));
        assert!(capture.measured());
        assert_eq!(capture.not_measured_reason(), None);
    }

    #[test]
    fn profiling_not_enabled_is_not_measured_even_with_reads() {
        let mut capture = NetworkCapture {
            enable_error: Some("Unknown method".to_string()),
            ..NetworkCapture::default()
        };
        capture.record_http_read(Ok(json!({"requests": []})));
        assert!(!capture.measured());
        assert_eq!(
            capture.not_measured_reason().unwrap(),
            "HTTP profiling could not be enabled (Unknown method)."
        );
        assert!(capture
            .status_line()
            .starts_with("HTTP profiling could not"));
    }

    #[test]
    fn socket_count_needs_socket_profiling() {
        let mut capture = enabled();
        capture.record_socket_read(Ok(json!({"sockets": [{"id": "1"}, {"id": "2"}]})));
        assert_eq!(capture.socket_count(), Some(2));
        capture.socket_profiling_enabled = false;
        assert_eq!(capture.socket_count(), None);
    }

    #[test]
    fn failed_socket_read_keeps_previous_profile() {
        let mut capture = enabled();
        capture.record_socket_read(Ok(json!({"sockets": [{"id": "1"}]})));
        capture.record_socket_read(Err(anyhow!("timeout")));
        assert_eq!(capture.socket_count(), Some(1));
    }

    #[test]
    fn analysis_uses_last_readable_profile() {
        let mut capture = enabled();
        let first = capture.record_http_read(Ok(json!({"requests": [
            {"startTime": 0, "endTime": 2000, "response": {"statusCode": 200, "contentLength": 10}},
            {"startTime": 0, "endTime": 1000, "response": {"statusCode": 503}}
        ]})));
        let second = capture.record_http_read(Err(anyhow!("timeout")));
        capture.record_socket_read(Ok(json!({"sockets": [{"id": "1"}]})));

        let summary = analyze_network_with(&[snap(first), snap(second)], &capture);
        assert!(summary.measured);
        assert_eq!(summary.total_requests, 2);
        assert_eq!(summary.failed_requests, 1);
        assert_eq!(summary.total_bytes_received, 10);
        assert_eq!(summary.max_latency_ms, 2.0);
        assert_eq!(summary.socket_count, Some(1));
        assert_eq!(summary.profile_reads_ok, 1);
        assert_eq!(summary.profile_read_failures, 1);
    }

    #[test]
    fn analysis_without_capture_is_not_measured() {
        let summary = analyze_network(&[snap(json!({"requests": []}))]);
        assert!(!summary.measured);
        assert_eq!(summary.total_requests, 0);
        assert!(summary.not_measured_reason.is_some());
    }
}

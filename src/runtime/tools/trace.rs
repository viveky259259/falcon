//! Interaction trace: frames and rebuilds.

use super::*;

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
pub(super) fn request_failed(request: &Value) -> bool {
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

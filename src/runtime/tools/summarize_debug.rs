//! Raw VM Service payloads reduced to report data: debugger and logging.

use super::*;

pub(super) fn frame_index_from_value(value: &Value) -> Option<usize> {
    value
        .as_u64()
        .map(|index| index as usize)
        .or_else(|| value.as_i64().map(|index| index as usize))
}

pub(super) fn resolve_profile_function_name(functions: &[Value], index: usize) -> Option<String> {
    let function = functions.get(index)?;
    function["function"]["name"]
        .as_str()
        .or_else(|| function["name"].as_str())
        .map(ToString::to_string)
}

pub(super) fn summarize_debugger(isolate: &Value, stack: Option<&Value>) -> DebuggerSummaryData {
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

pub(super) fn summarize_logging(events: &[Value]) -> LoggingSummaryData {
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

pub(super) fn extract_log_entry(params: &Value) -> LogEntry {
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

pub(super) fn decode_event_bytes(bytes: Option<&str>) -> Option<String> {
    let bytes = bytes?;
    match STANDARD.decode(bytes) {
        Ok(decoded) => Some(String::from_utf8_lossy(&decoded).to_string()),
        Err(_) => Some(bytes.to_string()),
    }
}

pub(super) fn duration_ms(request: &Value) -> Option<f64> {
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

pub(super) fn bytes_to_mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

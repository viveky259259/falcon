//! Raw VM Service payloads reduced to report data: memory, network, performance, CPU.

use super::*;

#[derive(Debug)]
pub(super) struct NetworkSummaryData {
    pub(super) total_requests: usize,
    pub(super) failed_requests: usize,
    pub(super) total_bytes_received: u64,
    pub(super) max_latency_ms: f64,
    pub(super) socket_count: usize,
    pub(super) total_socket_read_bytes: u64,
    pub(super) total_socket_write_bytes: u64,
    pub(super) requests: Vec<NetworkRequestSummary>,
    pub(super) sockets: Vec<SocketSummary>,
}

#[derive(Debug)]
pub(super) struct PerformanceSummaryData {
    pub(super) timeline_event_count: usize,
    pub(super) top_event_counts: Vec<TimelineCount>,
    pub(super) top_duration_events: Vec<TimelineDuration>,
}

#[derive(Debug)]
pub(super) struct CpuSummaryData {
    pub(super) sample_count: u64,
    pub(super) sample_period_micros: Option<u64>,
    pub(super) max_stack_depth: Option<u64>,
    pub(super) hot_functions: Vec<HotFunction>,
}

#[derive(Debug)]
pub(super) struct DebuggerSummaryData {
    pub(super) isolate_name: Option<String>,
    pub(super) is_system_isolate: bool,
    pub(super) pause_event_kind: Option<String>,
    pub(super) exception_pause_mode: Option<String>,
    pub(super) frame_count: usize,
    pub(super) frames: Vec<DebuggerFrame>,
}

#[derive(Debug)]
pub(super) struct LoggingSummaryData {
    pub(super) total_events: usize,
    pub(super) stream_counts: Vec<TimelineCount>,
    pub(super) entries: Vec<LogEntry>,
}

pub(super) fn extract_process_buckets(
    process_memory: &Value,
    limit: usize,
) -> Vec<ProcessBucketEntry> {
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

pub(super) fn extract_allocations(
    allocation_profile: &Value,
    limit: usize,
) -> Vec<AllocationEntry> {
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

pub(super) fn summarize_network(
    http_profile: &Value,
    socket_profile: &Value,
) -> NetworkSummaryData {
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

pub(super) fn summarize_performance(timeline: &Value) -> PerformanceSummaryData {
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

pub(super) fn summarize_cpu_samples(cpu_samples: &Value) -> CpuSummaryData {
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

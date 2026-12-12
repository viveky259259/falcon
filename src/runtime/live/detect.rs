//! Turning memory, network and log reports into live issues with fixes.

use super::*;

pub(super) fn detect_issues(
    project_path: &Path,
    memory: &MemoryToolReport,
    network: &NetworkToolReport,
    logging: &LoggingToolReport,
    memory_warn_mb: f64,
    memory_error_mb: f64,
    slow_request_ms: f64,
) -> Vec<LiveIssue> {
    let mut issues = Vec::new();
    issues.extend(detect_layout_and_runtime_issues(logging));
    issues.extend(detect_network_issues(network, slow_request_ms));
    issues.extend(detect_memory_issues(
        memory,
        memory_warn_mb,
        memory_error_mb,
    ));

    for issue in &mut issues {
        if issue.source_hint.is_none() {
            issue.source_hint = infer_project_source_hint(project_path, &issue.summary);
        }
    }

    issues
}

pub(super) fn detect_layout_and_runtime_issues(logging: &LoggingToolReport) -> Vec<LiveIssue> {
    let non_empty_messages = logging
        .entries
        .iter()
        .filter_map(|entry| {
            let message = entry.message.as_deref()?.trim();
            (!message.is_empty()).then_some(message.to_string())
        })
        .collect::<Vec<_>>();

    if non_empty_messages.is_empty() {
        return Vec::new();
    }

    let mut issues = Vec::new();
    let source_hint = find_dart_source_hint(&non_empty_messages);

    if let Some(message) = non_empty_messages.iter().find(|message| {
        message.contains("RenderFlex overflow") || message.contains("A RenderFlex overflowed")
    }) {
        issues.push(LiveIssue {
            fingerprint: format!("layout:overflow:{}", source_hint.clone().unwrap_or_default()),
            severity: LiveIssueSeverity::Error,
            category: LiveIssueCategory::Layout,
            title: "RenderFlex overflow detected".to_string(),
            summary: message.clone(),
            evidence: collect_matching_evidence(
                &non_empty_messages,
                &["RenderFlex", "overflow", "Row:", "Column:", ".dart:"],
                6,
            ),
            suggested_fix: "Check the overflowing Row/Column and apply tighter constraints: prefer Expanded/Flexible for dynamic children, wrap long content, or move the content into a scrollable container when overflow is expected.".to_string(),
            source_hint,
        });
    }

    if let Some(message) = non_empty_messages.iter().find_map(|message| {
        let normalized = summarize_runtime_message(message);
        (normalized.contains("EXCEPTION CAUGHT BY")
            || normalized.contains("Another exception was thrown")
            || normalized.contains("Exception caught by"))
        .then_some(normalized)
    }) {
        issues.push(LiveIssue {
            fingerprint: format!("runtime:exception:{}", message),
            severity: LiveIssueSeverity::Error,
            category: LiveIssueCategory::Runtime,
            title: "Flutter runtime exception detected".to_string(),
            summary: message,
            evidence: collect_matching_evidence(
                &non_empty_messages,
                &["EXCEPTION CAUGHT BY", "Another exception was thrown", ".dart:"],
                6,
            ),
            suggested_fix: "Inspect the captured exception and source hint first. Reproduce the failing UI path, then fix the underlying widget or state transition before treating this as a rendering symptom.".to_string(),
            source_hint: find_dart_source_hint(&non_empty_messages),
        });
    }

    issues
}

pub(super) fn detect_network_issues(
    network: &NetworkToolReport,
    slow_request_ms: f64,
) -> Vec<LiveIssue> {
    let mut issues = Vec::new();
    for request in &network.requests {
        let uri = request
            .uri
            .clone()
            .unwrap_or_else(|| "<unknown>".to_string());
        if let Some(status) = request.status {
            if status >= 400 {
                let severity = if status >= 500 || matches!(status, 401 | 403 | 429) {
                    LiveIssueSeverity::Error
                } else {
                    LiveIssueSeverity::Warning
                };
                issues.push(LiveIssue {
                    fingerprint: format!("network:http:{}:{}", status, uri),
                    severity,
                    category: LiveIssueCategory::Network,
                    title: format!(
                        "HTTP {} for {}",
                        status,
                        request.method.as_deref().unwrap_or("request")
                    ),
                    summary: format!(
                        "{} returned status {} for {}",
                        request.method.as_deref().unwrap_or("HTTP request"),
                        status,
                        uri
                    ),
                    evidence: vec![
                        format!("status={status}"),
                        format!("uri={uri}"),
                        format!("duration_ms={:.2}", request.duration_ms.unwrap_or_default()),
                    ],
                    suggested_fix: suggested_fix_for_status(status),
                    source_hint: None,
                });
            }
        }

        if let Some(duration_ms) = request.duration_ms {
            if duration_ms >= slow_request_ms {
                issues.push(LiveIssue {
                    fingerprint: format!("network:slow:{}:{}", request.method.as_deref().unwrap_or("request"), uri),
                    severity: LiveIssueSeverity::Warning,
                    category: LiveIssueCategory::Network,
                    title: "Slow HTTP request detected".to_string(),
                    summary: format!(
                        "{} took {:.2} ms for {}",
                        request.method.as_deref().unwrap_or("HTTP request"),
                        duration_ms,
                        uri
                    ),
                    evidence: vec![
                        format!("uri={uri}"),
                        format!("duration_ms={duration_ms:.2}"),
                        format!("status={}", request.status.unwrap_or_default()),
                    ],
                    suggested_fix: "Inspect this request path for redundant refetches, missing caching, expensive response parsing, or work being done synchronously on the UI isolate.".to_string(),
                    source_hint: None,
                });
            }
        }
    }
    issues
}

pub(super) fn detect_memory_issues(
    memory: &MemoryToolReport,
    memory_warn_mb: f64,
    memory_error_mb: f64,
) -> Vec<LiveIssue> {
    let mut issues = Vec::new();
    let severity = if memory.heap_usage_mb >= memory_error_mb {
        Some(LiveIssueSeverity::Error)
    } else if memory.heap_usage_mb >= memory_warn_mb {
        Some(LiveIssueSeverity::Warning)
    } else {
        None
    };

    if let Some(severity) = severity {
        let top_bucket =
            memory
                .top_process_buckets
                .first()
                .map(|bucket| match &bucket.description {
                    Some(description) => {
                        format!("{} ({}) {:.2} MB", bucket.name, description, bucket.size_mb)
                    }
                    None => format!("{} {:.2} MB", bucket.name, bucket.size_mb),
                });

        let mut evidence = vec![
            format!("heap_usage_mb={:.2}", memory.heap_usage_mb),
            format!("heap_capacity_mb={:.2}", memory.heap_capacity_mb),
            format!("external_usage_mb={:.2}", memory.external_usage_mb),
        ];
        if let Some(bucket) = top_bucket {
            evidence.push(format!("top_process_bucket={bucket}"));
        }

        issues.push(LiveIssue {
            fingerprint: format!("memory:heap:{:.0}", memory.heap_usage_mb.floor()),
            severity,
            category: LiveIssueCategory::Memory,
            title: "High heap usage detected".to_string(),
            summary: format!(
                "Heap usage is {:.2} MB with {:.2} MB external usage",
                memory.heap_usage_mb, memory.external_usage_mb
            ),
            evidence,
            suggested_fix: "Inspect allocation-heavy classes and process buckets first. In Flutter apps this usually points to retained controllers, subscriptions, caches, or large response payloads kept in UI state.".to_string(),
            source_hint: None,
        });
    }

    issues
}

pub(super) fn suggested_fix_for_status(status: i64) -> String {
    match status {
        401 | 403 => "This looks like an authentication or authorization failure. Verify tokens, headers, and whether the UI handles expired credentials or API permission mismatches.".to_string(),
        404 => "This usually means the endpoint, route parameter, or environment configuration is wrong. Verify the request URL and any dynamic path construction.".to_string(),
        429 => "The app is being rate-limited. Add backoff, caching, or authenticated requests and avoid repeated retries from the UI.".to_string(),
        500..=599 => "This is a server-side failure. Add resilient error handling in the app, log the failing request context, and verify whether the request payload is still valid.".to_string(),
        _ => "Inspect the failing request and the code path that builds it. The fix is usually around request construction, auth state, or missing UI error handling.".to_string(),
    }
}

pub(super) fn collect_matching_evidence(
    messages: &[String],
    needles: &[&str],
    limit: usize,
) -> Vec<String> {
    messages
        .iter()
        .filter(|message| needles.iter().any(|needle| message.contains(needle)))
        .take(limit)
        .cloned()
        .collect()
}

pub(super) fn find_dart_source_hint(messages: &[String]) -> Option<String> {
    let regex = Regex::new(r"((?:package:[^:\s]+|/[^:\s]+)\.dart:\d+(?::\d+)?)").ok()?;
    messages.iter().find_map(|message| {
        regex
            .captures(message)
            .and_then(|captures| captures.get(1).map(|m| normalize_source_hint(m.as_str())))
    })
}

pub(super) fn normalize_source_hint(value: &str) -> String {
    value.replacen("///", "/", 1)
}

pub(super) fn summarize_runtime_message(message: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(message) else {
        return message.to_string();
    };

    value["extensionData"]["renderedErrorText"]
        .as_str()
        .map(ToString::to_string)
        .or_else(|| {
            value["extensionData"]["description"]
                .as_str()
                .map(ToString::to_string)
        })
        .unwrap_or_else(|| message.to_string())
}

pub(super) fn infer_project_source_hint(project_path: &Path, summary: &str) -> Option<String> {
    let regex =
        Regex::new(r"([A-Za-z0-9_]+Service|[A-Za-z0-9_]+Controller|[A-Za-z0-9_]+ViewModel)")
            .ok()?;
    let type_name = regex.captures(summary)?.get(1)?.as_str();
    let output = std::process::Command::new("rg")
        .args(["-n", type_name, "--glob", "*.dart", "."])
        .current_dir(project_path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()?
        .to_string();
    let mut parts = line.splitn(2, ':');
    let path = parts.next()?;
    Some(project_path.join(path).display().to_string())
}

//! Route log: navigation events from the running app.

use super::*;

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

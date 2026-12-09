//! The app's route and visible screen at one moment, read over the VM
//! Service with Falcon's in-app helper, and waiting for the route to change.
//!
//! The route is read two ways. The helper walks the widget tree for the
//! navigators' current routes (`ModalRoute`s, which `MaterialApp.routes`,
//! `go_router` and `auto_route` all build), so it works on an app Falcon
//! attached to after it started. While waiting for a link to land, Falcon
//! also listens for the `Flutter.Navigation` events `preflight` reads; they
//! only exist from the moment Falcon subscribes, so a cold start has none.

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;
use std::time::{Duration, Instant};

use crate::runtime::connection::VmServiceClient;
use crate::runtime::interact::{self, dart};

/// How many on-screen elements a snapshot lists.
pub const SCREEN_LIMIT: usize = 60;
const POLL: Duration = Duration::from_millis(150);
/// Time for a page transition to finish after the route changed.
const SETTLE: Duration = Duration::from_millis(700);

/// A text field's key (its own or its `TextField`'s) and contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldValue {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub value: String,
}

/// Route and screen at one moment.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Snapshot {
    /// The innermost navigator's current route; `None` when no navigator
    /// route could be read.
    pub route: Option<String>,
    /// Every navigator's current route, outermost first, when there are
    /// nested navigators.
    #[serde(skip_serializing_if = "routes_is_trivial")]
    pub routes: Vec<String>,
    /// Visible elements, compact: `Text "Details"`, `TextField "Name" key=name`.
    pub screen: Vec<String>,
    /// Text fields on the current route(s) and what they contain.
    pub fields: Vec<FieldValue>,
}

#[allow(clippy::ptr_arg)] // serde passes `&Vec`
fn routes_is_trivial(routes: &Vec<String>) -> bool {
    routes.len() <= 1
}

/// `(routes, fields)` from the helper's `route` step.
pub fn parse_route_records(raw: &str) -> (Vec<String>, Vec<FieldValue>) {
    let mut routes = Vec::new();
    let mut fields = Vec::new();
    for rec in raw.split(dart::RECORD_SEP) {
        let parts: Vec<&str> = rec.split(dart::FIELD_SEP).collect();
        match parts.first().copied() {
            Some("ROUTE") => routes = parts[1..].iter().map(|s| s.to_string()).collect(),
            Some("FIELD") => fields.push(FieldValue {
                key: parts
                    .get(1)
                    .filter(|k| !k.is_empty())
                    .map(|k| k.to_string()),
                value: parts.get(2).unwrap_or(&"").to_string(),
            }),
            _ => {}
        }
    }
    (routes, fields)
}

/// One `widget_tree` element as a short line.
pub fn compact_element(e: &Value) -> String {
    let kind = e["type"].as_str().unwrap_or("?");
    let label = e["label"].as_str().unwrap_or("");
    let mut out = if label.is_empty() {
        kind.to_string()
    } else {
        format!("{kind} {label:?}")
    };
    if let Some(key) = e["key"].as_str() {
        out.push_str(&format!(" key={key}"));
    }
    out
}

/// The routes and text fields right now.
pub async fn read_routes(client: &VmServiceClient) -> Result<(Vec<String>, Vec<FieldValue>)> {
    let raw = interact::call(client, dart::route()).await?;
    Ok(parse_route_records(&raw))
}

impl Snapshot {
    /// Read route, fields and visible screen.
    pub async fn read(client: &VmServiceClient) -> Result<Snapshot> {
        let (routes, fields) = read_routes(client).await?;
        let screen = interact::describe(client, SCREEN_LIMIT).await?;
        Ok(Snapshot {
            route: routes.last().cloned(),
            routes,
            screen: screen["elements"]
                .as_array()
                .map(|els| els.iter().map(compact_element).collect())
                .unwrap_or_default(),
            fields,
        })
    }

    /// Visible labels, for comparing screens when no route can be read.
    pub fn labels(&self) -> Vec<&str> {
        self.screen.iter().map(String::as_str).collect()
    }
}

/// How the wait for a link to land ended.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WaitOutcome {
    /// The route changed (or, with `expect_route`, became the expected one).
    pub changed: bool,
    pub waited_ms: u64,
    /// The route of the first `Flutter.Navigation` event seen while
    /// waiting, if the app posted one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub navigation_event: Option<String>,
}

/// Whether polling can stop: the route is the expected one, or (without an
/// expectation) differs from `before`.
pub fn route_settled(before: Option<&str>, now: Option<&str>, expect: Option<&str>) -> bool {
    match (expect, now) {
        (Some(want), Some(now)) => super::route_matches(want, now),
        (Some(_), None) => false,
        (None, now) => now.is_some() && now != before,
    }
}

/// Wait up to `timeout` for the route to change after a link was sent,
/// polling the helper on `client` and listening for `Flutter.Navigation` on
/// `events` (a second connection, so the two don't wait on each other).
/// `send` runs once both are listening.
pub async fn wait_for_route<F>(
    client: &VmServiceClient,
    events: Option<&VmServiceClient>,
    before: Option<&str>,
    expect: Option<&str>,
    timeout: Duration,
    send: F,
) -> Result<WaitOutcome>
where
    F: std::future::Future<Output = Result<()>>,
{
    let started = Instant::now();
    let listen = async {
        let got = events?
            .collect_stream_events(&["Extension"], timeout, 1, |e| {
                crate::runtime::tools::parse_route_event(e).is_some()
            })
            .await
            .ok()?;
        crate::runtime::preflight::summarize_vm_events(&got).0
    };
    let poll = async {
        // Let the listener subscribe before the link goes out.
        tokio::time::sleep(Duration::from_millis(100)).await;
        send.await?;
        loop {
            let now = read_routes(client)
                .await
                .ok()
                .and_then(|(r, _)| r.last().cloned());
            if route_settled(before, now.as_deref(), expect) {
                return anyhow::Ok(true);
            }
            if started.elapsed() >= timeout {
                return Ok(false);
            }
            tokio::time::sleep(POLL).await;
        }
    };
    tokio::pin!(listen);
    tokio::pin!(poll);
    let mut heard: Option<Option<String>> = None;
    let changed = loop {
        tokio::select! {
            biased;
            got = &mut listen, if heard.is_none() => heard = Some(got),
            changed = &mut poll => break changed?,
        }
    };
    let waited_ms = started.elapsed().as_millis() as u64;
    // The event is posted when the navigator changes, before the helper can
    // see the new route, so it has normally arrived by now.
    let navigation_event = match heard {
        Some(got) => got,
        None => tokio::time::timeout(Duration::from_millis(300), &mut listen)
            .await
            .ok()
            .flatten(),
    };
    if changed {
        tokio::time::sleep(SETTLE).await;
    }
    Ok(WaitOutcome {
        changed,
        waited_ms,
        navigation_event,
    })
}

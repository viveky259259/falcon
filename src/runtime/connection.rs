//! Flutter daemon connection and Dart VM Service client.
//!
//! Provides:
//! - `launch_flutter_run` — starts `flutter run` and extracts the VM Service URI.
//! - `VmServiceClient` — a lightweight JSON-RPC client for the Dart VM Service Protocol.

use anyhow::{bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use percent_encoding::percent_decode_str;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::{protocol::WebSocketConfig, Message};
use tokio_tungstenite::{connect_async_with_config, MaybeTlsStream, WebSocketStream};
use url::Url;

use super::vm_events::{
    self, FrameAccumulator, FrameTiming, RebuildTracker, MAX_BUFFERED_NOTIFICATIONS,
};
use super::vm_message;

type WsStream = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;
const VM_SERVICE_MAX_MESSAGE_SIZE: usize = 256 << 20;
const VM_SERVICE_MAX_FRAME_SIZE: usize = 64 << 20;
/// Largest inspector screenshot, in pixels per side. Kept at a texture size
/// every GPU supports: asked for more, the iOS simulator returned an image
/// cut off on the right. A larger painted area is captured scaled down.
pub const INSPECTOR_CAPTURE_LIMIT: u32 = 4_096;
/// A size limit no painted area reaches, so the scale asked for is the scale used.
const UNLIMITED: f64 = 1e9;
/// Scale of the small image used to measure the painted area.
const PROBE_SCALE: f64 = 0.05;

/// The scale that makes a painted area fit `limit` pixels per side, given the
/// size of a probe image taken at `probe_scale`. A little under the exact
/// figure, because the probe's size is rounded.
pub fn scale_to_fit(probe: (u32, u32), probe_scale: f64, limit: u32) -> f64 {
    let longest = f64::from(probe.0.max(probe.1).max(1)) / probe_scale;
    (0.98 * f64::from(limit) / longest).clamp(0.01, 1.0)
}

/// Width and height of a base64-encoded PNG, read from its header.
fn base64_png_dimensions(base64_png: &str) -> Option<(u32, u32)> {
    use base64::Engine;
    let header = base64_png.trim().get(..32)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(header)
        .ok()?;
    super::png_crop::dimensions(&bytes)
}

/// Inspector object group for the references Falcon asks the app to hold.
const INSPECTOR_GROUP: &str = "falcon";

/// How long Falcon waits for the VM service to answer one request. A request
/// the app never answers (a wedged isolate, an engine RPC the embedder
/// ignores) fails after this instead of hanging the command.
pub const DEFAULT_RPC_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a hot reload may take: large apps recompile for a while.
pub const RELOAD_TIMEOUT: Duration = Duration::from_secs(120);
/// How long the websocket handshake with the VM service may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

// ──────────────────────────────────────────────────────────────────────
// Launch helpers
// ──────────────────────────────────────────────────────────────────────

/// Launch `flutter run` in the given project directory and return the
/// Observatory / VM Service URI once it becomes available.
pub async fn launch_flutter_run(project_path: &Path) -> Result<String> {
    if !project_path.is_dir() {
        bail!(
            "Flutter project directory does not exist: {}",
            project_path.display()
        );
    }

    let mut child = Command::new(crate::program::flutter())
        .args(flutter_run_args())
        .current_dir(project_path)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .context("Failed to launch `flutter run`. Is Flutter on PATH?")?;

    let stdout = child.stdout.take().context("No stdout from flutter run")?;
    let mut reader = BufReader::new(stdout).lines();
    // Drain stderr so a chatty build can't fill the pipe, and keep its tail
    // for the error message when flutter run fails before the app starts.
    let stderr_tail = child.stderr.take().map(|stderr| {
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            let mut tail = Vec::new();
            while let Ok(Some(line)) = lines.next_line().await {
                push_tail(&mut tail, line);
            }
            tail
        })
    });

    let mut stdout_tail = Vec::new();
    let found = tokio::time::timeout(std::time::Duration::from_secs(120), async {
        while let Some(line) = reader.next_line().await? {
            if let Some(uri) = extract_vm_service_uri(&line) {
                return Ok::<_, anyhow::Error>(Some(uri));
            }
            push_tail(&mut stdout_tail, line);
        }
        Ok(None)
    })
    .await
    .context("Timed out waiting for flutter run to start (120s)")??;

    if let Some(uri) = found {
        return Ok(uri);
    }
    let mut output = stdout_tail;
    if let Some(task) = stderr_tail {
        output.extend(task.await.unwrap_or_default());
    }
    bail!("{}", launch_failure_message(&output))
}

/// Arguments for the `flutter run` launch. The VM Service port is left to
/// Flutter: `--observatory-port` no longer exists in current Flutter releases,
/// and port 0 (any free port) is already the default.
fn flutter_run_args() -> Vec<&'static str> {
    vec!["run"]
}

const LAUNCH_OUTPUT_TAIL_LINES: usize = 15;

fn push_tail(tail: &mut Vec<String>, line: String) {
    if line.trim().is_empty() {
        return;
    }
    if tail.len() == LAUNCH_OUTPUT_TAIL_LINES {
        tail.remove(0);
    }
    tail.push(line);
}

fn launch_failure_message(output: &[String]) -> String {
    let mut message = String::from("flutter run exited without printing a VM Service URI");
    if !output.is_empty() {
        message.push_str("; flutter output:\n");
        message.push_str(&output.join("\n"));
    }
    message
}

fn extract_vm_service_uri(line: &str) -> Option<String> {
    [
        "http://127.0.0.1",
        "http://localhost",
        "https://127.0.0.1",
        "https://localhost",
    ]
    .iter()
    .find_map(|prefix| {
        line.find(prefix).map(|idx| {
            line[idx..]
                .split_whitespace()
                .next()
                .unwrap_or(&line[idx..])
                .trim_end_matches('/')
                .to_string()
        })
    })
}

// ──────────────────────────────────────────────────────────────────────
// URI normalization
// ──────────────────────────────────────────────────────────────────────

fn sanitize_input(input: &str) -> String {
    input
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .replace(r"\?", "?")
        .replace(r"\=", "=")
        .replace(r"\&", "&")
}

pub fn normalize_vm_service_uri(input: &str) -> Result<Url> {
    let mut value = sanitize_input(input);

    if let Ok(parsed) = Url::parse(&value) {
        if let Some(uri_value) = parsed
            .query_pairs()
            .find(|(key, _)| key == "uri")
            .map(|(_, value)| value.into_owned())
        {
            value = uri_value;
        }
    }

    if value.contains("%3A%2F%2F") || value.contains("%3a%2f%2f") {
        value = percent_decode_str(&value)
            .decode_utf8()
            .context("Failed to decode percent-encoded VM service URI")?
            .into_owned();
    }

    let mut uri =
        Url::parse(value.trim()).with_context(|| format!("Invalid VM Service URI: {value}"))?;
    uri.set_fragment(None);

    Ok(uri)
}

pub fn convert_to_websocket_url(service_protocol_url: &Url) -> Url {
    let mut url = service_protocol_url.clone();
    let secure = matches!(url.scheme(), "https" | "wss");
    let scheme = if secure { "wss" } else { "ws" };
    let path = if url.path().ends_with("/ws") {
        url.path().to_string()
    } else if url.path().ends_with('/') {
        format!("{}ws", url.path())
    } else {
        format!("{}/ws", url.path())
    };

    url.set_scheme(scheme).expect("valid websocket scheme");
    url.set_path(&path);
    url
}

// ──────────────────────────────────────────────────────────────────────
// VM Service client
// ──────────────────────────────────────────────────────────────────────

pub struct VmServiceClient {
    socket: Mutex<WsStream>,
    notification_buffer: Mutex<Vec<Value>>,
    next_id: AtomicU64,
    /// Stream subscriptions and the frame/rebuild/service state built from them.
    events: Mutex<EventState>,
    /// Deadline for each request; see [`DEFAULT_RPC_TIMEOUT`].
    rpc_timeout: Duration,
    /// The main isolate ID discovered at connect time.
    pub isolate_id: String,
}

/// State derived from VM Service stream notifications.
#[derive(Default)]
struct EventState {
    extension_listening: bool,
    service_listening: bool,
    frames: FrameAccumulator,
    rebuilds: RebuildTracker,
    /// Service name → registered method (e.g. `reloadSources` → `s1.reloadSources`).
    services: HashMap<String, String>,
}

impl VmServiceClient {
    /// Connect to the Dart VM Service at the given URI (http://, ws://, or a
    /// DevTools-prefixed URL containing `?uri=`).
    pub async fn connect(uri: &str) -> Result<Self> {
        Self::connect_with_timeout(uri, DEFAULT_RPC_TIMEOUT).await
    }

    /// [`connect`](Self::connect), failing any request the VM service doesn't
    /// answer within `rpc_timeout`.
    pub async fn connect_with_timeout(uri: &str, rpc_timeout: Duration) -> Result<Self> {
        let normalized_uri = normalize_vm_service_uri(uri)?;
        let websocket_uri = convert_to_websocket_url(&normalized_uri);

        let config = WebSocketConfig {
            max_message_size: Some(VM_SERVICE_MAX_MESSAGE_SIZE),
            max_frame_size: Some(VM_SERVICE_MAX_FRAME_SIZE),
            ..WebSocketConfig::default()
        };

        let handshake = connect_async_with_config(websocket_uri.as_str(), Some(config), false);
        let connect_timeout = CONNECT_TIMEOUT.min(rpc_timeout);
        let (socket, _) = tokio::time::timeout(connect_timeout, handshake)
            .await
            .map_err(|_| {
                anyhow::anyhow!(
                    "VM Service at {websocket_uri} did not accept a connection within {}",
                    seconds(connect_timeout)
                )
            })?
            .with_context(|| format!("Cannot connect to VM Service at {}", websocket_uri))?;

        let client = Self {
            socket: Mutex::new(socket),
            notification_buffer: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            events: Mutex::new(EventState::default()),
            rpc_timeout,
            isolate_id: String::new(),
        };

        client.call("getVersion", json!({})).await.map_err(|err| {
            // Inline the cause: the CLI prints only the outermost message.
            anyhow::anyhow!("Connected to the VM Service, but `getVersion` failed: {err:#}")
        })?;

        let vm_info = client.call("getVM", json!({})).await?;
        let isolate_id = client.detect_main_isolate(&vm_info).await?;

        Ok(Self {
            socket: client.socket,
            notification_buffer: client.notification_buffer,
            next_id: client.next_id,
            events: client.events,
            rpc_timeout,
            isolate_id,
        })
    }

    async fn detect_main_isolate(&self, vm_info: &Value) -> Result<String> {
        let isolates = vm_info["isolates"]
            .as_array()
            .context("getVM response did not contain isolates")?;

        let first_isolate_id = isolates
            .first()
            .and_then(|iso| iso["id"].as_str())
            .unwrap_or("isolates/0")
            .to_string();

        for isolate in isolates {
            let Some(isolate_id) = isolate["id"].as_str() else {
                continue;
            };
            if let Ok(details) = self
                .call("getIsolate", json!({ "isolateId": isolate_id }))
                .await
            {
                let flutter_isolate = details["extensionRPCs"]
                    .as_array()
                    .map(|exts| {
                        exts.iter().any(|ext| {
                            ext.as_str()
                                .map(|ext| ext.starts_with("ext.flutter"))
                                .unwrap_or(false)
                        })
                    })
                    .unwrap_or(false);
                if flutter_isolate {
                    return Ok(isolate_id.to_string());
                }
            }
        }

        if let Some(main_named) = isolates.iter().find_map(|iso| {
            let name = iso["name"].as_str()?;
            let id = iso["id"].as_str()?;
            name.contains(":main(").then_some(id.to_string())
        }) {
            return Ok(main_named);
        }

        Ok(first_isolate_id)
    }

    /// Enable Flutter-specific service extensions required for diagnostics.
    pub async fn enable_extensions(&self) -> Result<()> {
        self.enable_extensions_with_status().await;
        Ok(())
    }

    /// Like [`Self::enable_extensions`], but says which settings took effect.
    pub async fn enable_extensions_with_status(&self) -> ExtensionStatus {
        // A paused isolate does not answer service extensions until it is
        // resumed, so calling one would hang every command, including
        // `devtools debugger --action resume`.
        let isolate_paused = self.isolate_paused().await;
        let mut debug_banner_hidden = false;
        if !isolate_paused {
            debug_banner_hidden = self
                .call(
                    "ext.flutter.debugAllowBanner",
                    json!({"isolateId": self.isolate_id, "enabled": "false"}),
                )
                .await
                .is_ok();
        }

        let vm_timeline = self
            .call(
                "setVMTimelineFlags",
                json!({"recordedStreams": ["Dart", "Embedder", "GC"]}),
            )
            .await
            .is_ok();

        ExtensionStatus {
            isolate_paused,
            debug_banner_hidden,
            vm_timeline,
        }
    }

    /// Whether the isolate is paused, and so won't answer service extensions.
    pub async fn isolate_paused(&self) -> bool {
        self.get_isolate()
            .await
            .map(|isolate| isolate_is_paused(&isolate))
            .unwrap_or(false)
    }

    // ── Memory diagnostics ──────────────────────────────────────────

    pub async fn get_memory_usage(&self) -> Result<MemoryUsage> {
        let resp = self
            .call("getMemoryUsage", json!({"isolateId": self.isolate_id}))
            .await?;

        Ok(MemoryUsage {
            heap_usage_bytes: resp["heapUsage"].as_u64().unwrap_or(0),
            heap_capacity_bytes: resp["heapCapacity"].as_u64().unwrap_or(0),
            external_usage_bytes: resp["externalUsage"].as_u64().unwrap_or(0),
        })
    }

    pub async fn get_allocation_profile(&self) -> Result<Value> {
        self.call(
            "getAllocationProfile",
            json!({"isolateId": self.isolate_id}),
        )
        .await
    }

    /// The allocation profile after a full garbage collection, so it counts
    /// only objects still reachable.
    pub async fn get_allocation_profile_after_gc(&self) -> Result<Value> {
        self.call(
            "getAllocationProfile",
            json!({"isolateId": self.isolate_id, "gc": true}),
        )
        .await
    }

    pub async fn get_process_memory_usage(&self) -> Result<Value> {
        self.call("getProcessMemoryUsage", json!({})).await
    }

    pub async fn get_isolate(&self) -> Result<Value> {
        self.call("getIsolate", json!({ "isolateId": self.isolate_id }))
            .await
    }

    // ── Rendering diagnostics ───────────────────────────────────────

    /// Subscribe to the Extension stream once, so `Flutter.Frame` and
    /// `Flutter.RebuiltWidgets` events start arriving.
    async fn ensure_extension_stream(&self) -> Result<()> {
        if self.events.lock().await.extension_listening {
            return Ok(());
        }
        // "Stream already subscribed" is fine: another tool may have listened.
        let _ = self.stream_listen("Extension").await;
        self.events.lock().await.extension_listening = true;
        // DDS replays its recent Extension history (thousands of old frames)
        // to a new subscriber. Those arrive with the reply; drop them so the
        // counts start now.
        self.pump_notifications().await;
        self.take_buffered(|e| e["streamId"].as_str() == Some("Extension"))
            .await;
        Ok(())
    }

    /// Read any notifications already sent by the VM. Notifications are only
    /// read from the socket while waiting for an RPC reply, so a cheap call
    /// moves them into the buffer.
    async fn pump_notifications(&self) {
        let _ = self.call("getVersion", json!({})).await;
    }

    /// Remove and return buffered notifications that match `keep`.
    async fn take_buffered(&self, keep: impl Fn(&Value) -> bool) -> Vec<Value> {
        let mut buffered = self.notification_buffer.lock().await;
        let mut taken = Vec::new();
        buffered.retain(|event| {
            if keep(event) {
                taken.push(event.clone());
                false
            } else {
                true
            }
        });
        taken
    }

    /// Frames rendered since the previous call (the first call starts tracking
    /// and returns what has arrived so far, usually nothing). Also folds them
    /// into the running totals reported by `get_rendering_stats`.
    pub async fn take_frame_timings(&self) -> Result<Vec<FrameTiming>> {
        self.ensure_extension_stream().await?;
        self.pump_notifications().await;
        let frames: Vec<FrameTiming> = self
            .take_buffered(|e| vm_events::extension_kind(e) == Some("Flutter.Frame"))
            .await
            .iter()
            .filter_map(vm_events::parse_frame_event)
            .collect();
        let mut state = self.events.lock().await;
        for frame in &frames {
            state.frames.add(frame);
        }
        Ok(frames)
    }

    /// Cumulative frame statistics from `Flutter.Frame` events since this
    /// client first asked. An idle app renders no frames, so zero is real.
    pub async fn get_rendering_stats(&self) -> Result<RenderingStats> {
        self.take_frame_timings().await?;
        let state = self.events.lock().await;
        let acc = &state.frames;
        Ok(RenderingStats {
            total_frames: acc.total,
            dropped_frames: acc.dropped,
            avg_frame_build_time_ms: acc.avg_build_ms(),
            max_frame_build_time_ms: acc.build_max_us as f64 / 1000.0,
            avg_frame_raster_time_ms: acc.avg_raster_ms(),
            max_frame_raster_time_ms: acc.raster_max_us as f64 / 1000.0,
        })
    }

    /// Widget rebuild counts since this client first asked, from
    /// `Flutter.RebuiltWidgets` events. The first call turns on
    /// `trackRebuildDirtyWidgets`; returns `{}` when the app can't track them
    /// (release builds, or widget-creation tracking disabled).
    pub async fn get_rebuild_counts(&self) -> Result<Value> {
        if !self.events.lock().await.rebuilds.enabled {
            let enabled = self
                .call(
                    "ext.flutter.inspector.trackRebuildDirtyWidgets",
                    json!({"isolateId": self.isolate_id, "enabled": "true"}),
                )
                .await;
            if enabled.is_err() {
                return Ok(json!({}));
            }
            self.events.lock().await.rebuilds.enabled = true;
        }
        self.ensure_extension_stream().await?;
        self.pump_notifications().await;
        let events = self
            .take_buffered(|e| vm_events::extension_kind(e) == Some("Flutter.RebuiltWidgets"))
            .await;
        let need_names = {
            let mut state = self.events.lock().await;
            for event in &events {
                state.rebuilds.add_event(event);
            }
            state.rebuilds.unknown_ids()
        };
        if need_names {
            if let Ok(map) = self
                .call(
                    "ext.flutter.inspector.widgetLocationIdMap",
                    json!({"isolateId": self.isolate_id}),
                )
                .await
            {
                let locations = vm_events::parse_location_map(&map);
                self.events.lock().await.rebuilds.add_locations(locations);
            }
        }
        Ok(self.events.lock().await.rebuilds.to_json())
    }

    /// Fetch the root widget tree from the Flutter inspector.
    /// Tries the new `getRootWidgetTree` first, falling back to `getRootWidgetSummaryTree`
    /// for older Flutter SDKs.
    pub async fn get_root_widget_tree(&self) -> Result<Value> {
        self.root_widget_tree(false).await
    }

    /// Like [`Self::get_root_widget_tree`], but asks Flutter to attach a
    /// `textPreview` (the rendered text) to each text widget, so text changes
    /// show up in diffs. Older SDKs fall back to the summary tree without text.
    pub async fn get_root_widget_tree_with_text(&self) -> Result<Value> {
        self.root_widget_tree(true).await
    }

    async fn root_widget_tree(&self, with_previews: bool) -> Result<Value> {
        if let Ok(value) = self
            .call(
                "ext.flutter.inspector.getRootWidgetTree",
                json!({
                    "isolateId": self.isolate_id,
                    "groupName": INSPECTOR_GROUP,
                    // Service extension parameters are strings; the
                    // inspector compares them with 'true'.
                    "isSummaryTree": "true",
                    "withPreviews": if with_previews { "true" } else { "false" },
                }),
            )
            .await
        {
            return Ok(value);
        }
        self.call(
            "ext.flutter.inspector.getRootWidgetSummaryTree",
            json!({"isolateId": self.isolate_id, "groupName": INSPECTOR_GROUP}),
        )
        .await
        .or_else(|_| Ok(json!({})))
    }

    /// Release the inspector references Falcon holds in the app.
    pub async fn dispose_inspector_group(&self) {
        let _ = self
            .call(
                "ext.flutter.inspector.disposeGroup",
                json!({"isolateId": self.isolate_id, "objectGroup": INSPECTOR_GROUP}),
            )
            .await;
    }

    /// The method `flutter run` registered for `service` (e.g. `reloadSources`
    /// → `s1.reloadSources`), if the app was started by a `flutter run`
    /// session that is still attached. The VM replays existing registrations
    /// when a client subscribes to the Service stream.
    pub async fn registered_service(&self, service: &str) -> Option<String> {
        if !self.events.lock().await.service_listening {
            let _ = self.stream_listen("Service").await;
            self.events.lock().await.service_listening = true;
            self.pump_notifications().await;
        }
        self.events.lock().await.services.get(service).cloned()
    }

    /// Call a registered service method with a deadline: a service whose owner
    /// has gone away never answers.
    pub async fn call_service(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value> {
        self.call_with_timeout(method, params, timeout).await
    }

    /// Fetch the currently-selected widget node from the inspector, if any.
    pub async fn get_selected_widget(&self) -> Result<Value> {
        self.call(
            "ext.flutter.inspector.getSelectedWidget",
            json!({
                "isolateId": self.isolate_id,
                "objectGroup": INSPECTOR_GROUP,
                "groupName": INSPECTOR_GROUP,
            }),
        )
        .await
        .or_else(|_| Ok(json!({})))
    }

    /// Trigger a hot reload via `reloadSources`. When `force` is true, the VM reloads
    /// even if no source changes are detected; `pause` keeps execution paused after reload.
    pub async fn reload_sources(&self, force: bool, pause: bool) -> Result<Value> {
        self.call_with_timeout(
            "reloadSources",
            json!({
                "isolateId": self.isolate_id,
                "force": force,
                "pause": pause,
            }),
            RELOAD_TIMEOUT,
        )
        .await
    }

    /// Re-runs `build` for every dirty widget — call after `reload_sources` for a
    /// real hot reload. Implemented as the standard Flutter `ext.flutter.reassemble` extension.
    pub async fn flutter_reassemble(&self) -> Result<Value> {
        self.call(
            "ext.flutter.reassemble",
            json!({"isolateId": self.isolate_id}),
        )
        .await
        .or_else(|_| Ok(json!({})))
    }

    // ── Screenshot ──────────────────────────────────────────────────

    /// Capture a screenshot of the running app via the engine RPC
    /// `_flutter.screenshot`, which renders the current layer tree to a PNG and
    /// returns it base64-encoded under the `screenshot` field. Not every
    /// embedder registers this RPC (e.g. some headless/test modes), so callers
    /// should treat an error as "unsupported on this device".
    pub async fn capture_screenshot(&self) -> Result<String> {
        let resp = self
            .call("_flutter.screenshot", json!({}))
            .await
            .context("Engine RPC `_flutter.screenshot` failed — the running device may not support screenshots")?;

        resp["screenshot"]
            .as_str()
            .map(ToString::to_string)
            .context("`_flutter.screenshot` response did not contain a `screenshot` field")
    }

    /// Render the root widget to a PNG with the framework's
    /// `ext.flutter.inspector.screenshot`. Unlike `_flutter.screenshot`, this
    /// works under Impeller, but it only shows Flutter content (no OS chrome).
    ///
    /// The image covers everything the widgets paint, so content that
    /// overflows the screen makes it larger than the screen; see `png_crop`.
    /// Returns base64-encoded PNG data and its scale in image pixels per
    /// physical pixel: 1 unless the painted area is larger than
    /// [`INSPECTOR_CAPTURE_LIMIT`].
    pub async fn capture_inspector_screenshot(&self) -> Result<(String, f64)> {
        let tree = self
            .call(
                "ext.flutter.inspector.getRootWidgetTree",
                json!({
                    "isolateId": self.isolate_id,
                    "groupName": INSPECTOR_GROUP,
                    "isSummaryTree": "true",
                    "withPreviews": "false",
                }),
            )
            .await
            .context("`ext.flutter.inspector.getRootWidgetTree` failed")?;
        let root = tree
            .get("result")
            .filter(|r| r.is_object())
            .unwrap_or(&tree);
        let id = root["valueId"]
            .as_str()
            .context("The inspector did not return a root widget id")?;
        let result = self.inspector_screenshot_at_known_scale(id).await;
        self.dispose_inspector_group().await;
        result
    }

    /// The inspector scales its image to fit the size asked for, by a factor
    /// it doesn't report. Ask for full size first; if the painted area was too
    /// large for that, measure it with a small probe and ask again at a scale
    /// chosen here.
    async fn inspector_screenshot_at_known_scale(&self, id: &str) -> Result<(String, f64)> {
        let limit = f64::from(INSPECTOR_CAPTURE_LIMIT);
        let full = self.inspector_screenshot(id, limit, 1.0).await?;
        let fits = base64_png_dimensions(&full)
            .is_some_and(|(w, h)| w.max(h) + 2 < INSPECTOR_CAPTURE_LIMIT);
        if fits {
            return Ok((full, 1.0));
        }
        let probe = self
            .inspector_screenshot(id, UNLIMITED, PROBE_SCALE)
            .await?;
        let probe_size = base64_png_dimensions(&probe)
            .context("`ext.flutter.inspector.screenshot` returned an unreadable image")?;
        let scale = scale_to_fit(probe_size, PROBE_SCALE, INSPECTOR_CAPTURE_LIMIT);
        let scaled = self.inspector_screenshot(id, UNLIMITED, scale).await?;
        Ok((scaled, scale))
    }

    /// One `ext.flutter.inspector.screenshot` call. The image scale is the
    /// smaller of `max_scale` and what fits `limit` pixels per side.
    async fn inspector_screenshot(&self, id: &str, limit: f64, max_scale: f64) -> Result<String> {
        let resp = self
            .call(
                "ext.flutter.inspector.screenshot",
                json!({
                    "isolateId": self.isolate_id,
                    "id": id,
                    "width": limit.to_string(),
                    "height": limit.to_string(),
                    "margin": "0",
                    "maxPixelRatio": max_scale.to_string(),
                    "debugPaint": "false",
                }),
            )
            .await
            .context("`ext.flutter.inspector.screenshot` failed")?;
        resp.get("result")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .context("`ext.flutter.inspector.screenshot` returned no image")
    }

    // ── CPU / timeline diagnostics ──────────────────────────────────

    pub async fn get_cpu_samples(&self) -> Result<Value> {
        self.call(
            "getCpuSamples",
            json!({
                "isolateId": self.isolate_id,
                "timeOriginMicros": 0,
                "timeExtentMicros": 999_999_999_999i64,
            }),
        )
        .await
    }

    pub async fn clear_cpu_samples(&self) -> Result<Value> {
        self.call("clearCpuSamples", json!({"isolateId": self.isolate_id}))
            .await
    }

    pub async fn set_flag(&self, name: &str, value: &str) -> Result<Value> {
        self.call("setFlag", json!({ "name": name, "value": value }))
            .await
    }

    pub async fn get_vm_timeline_micros(&self) -> Result<i64> {
        let response = self.call("getVMTimelineMicros", json!({})).await?;
        response["timestamp"]
            .as_i64()
            .or_else(|| response["timestamp"].as_u64().map(|ts| ts as i64))
            .context("VM Service getVMTimelineMicros response missing timestamp")
    }

    pub async fn clear_vm_timeline(&self) -> Result<Value> {
        self.call("clearVMTimeline", json!({})).await
    }

    pub async fn set_vm_timeline_flags(&self, recorded_streams: &[&str]) -> Result<Value> {
        self.call(
            "setVMTimelineFlags",
            json!({ "recordedStreams": recorded_streams }),
        )
        .await
    }

    pub async fn get_vm_timeline_range(
        &self,
        start_micros: i64,
        extent_micros: i64,
    ) -> Result<Value> {
        self.call(
            "getVMTimeline",
            json!({
                "timeOriginMicros": start_micros,
                "timeExtentMicros": extent_micros,
            }),
        )
        .await
        .or_else(|_| Ok(json!({})))
    }

    pub async fn get_vm_timeline(&self) -> Result<Value> {
        self.call("getVMTimeline", json!({}))
            .await
            .or_else(|_| Ok(json!({})))
    }

    // ── Network diagnostics ─────────────────────────────────────────

    /// The HTTP profile, or `{}` when it can't be read. Use
    /// [`Self::try_get_http_profile`] to tell a failed read from an empty one.
    pub async fn get_http_timeline(&self) -> Result<Value> {
        self.try_get_http_profile().await.or_else(|_| Ok(json!({})))
    }

    /// The HTTP profile; an error when the VM Service call fails.
    pub async fn try_get_http_profile(&self) -> Result<Value> {
        self.call(
            "ext.dart.io.getHttpProfile",
            json!({"isolateId": self.isolate_id}),
        )
        .await
    }

    pub async fn clear_http_profile(&self) -> Result<Value> {
        self.call(
            "ext.dart.io.clearHttpProfile",
            json!({ "isolateId": self.isolate_id }),
        )
        .await
    }

    pub async fn enable_http_timeline_logging(&self, enabled: bool) -> Result<Value> {
        self.call(
            "ext.dart.io.httpEnableTimelineLogging",
            json!({
                "isolateId": self.isolate_id,
                "enabled": enabled.to_string(),
            }),
        )
        .await
    }

    /// The socket profile, or `{}` when it can't be read. Use
    /// [`Self::try_get_socket_profile`] to tell a failed read from an empty one.
    pub async fn get_socket_profile(&self) -> Result<Value> {
        self.try_get_socket_profile()
            .await
            .or_else(|_| Ok(json!({})))
    }

    /// The socket profile; an error when the VM Service call fails.
    pub async fn try_get_socket_profile(&self) -> Result<Value> {
        self.call(
            "ext.dart.io.getSocketProfile",
            json!({ "isolateId": self.isolate_id }),
        )
        .await
    }

    pub async fn clear_socket_profile(&self) -> Result<Value> {
        self.call(
            "ext.dart.io.clearSocketProfile",
            json!({ "isolateId": self.isolate_id }),
        )
        .await
    }

    pub async fn enable_socket_profiling(&self, enabled: bool) -> Result<Value> {
        self.call(
            "ext.dart.io.socketProfilingEnabled",
            json!({
                "isolateId": self.isolate_id,
                "enabled": enabled.to_string(),
            }),
        )
        .await
    }

    pub async fn get_stack(&self, limit: Option<usize>) -> Result<Value> {
        let mut params = json!({ "isolateId": self.isolate_id });
        if let Some(limit) = limit {
            params["limit"] = json!(limit);
        }
        self.call("getStack", params).await
    }

    pub async fn pause(&self) -> Result<Value> {
        self.call("pause", json!({ "isolateId": self.isolate_id }))
            .await
    }

    pub async fn resume(&self, step: Option<&str>) -> Result<Value> {
        let mut params = json!({ "isolateId": self.isolate_id });
        if let Some(step) = step {
            params["step"] = json!(step);
        }
        self.call("resume", params).await
    }

    pub async fn stream_listen(&self, stream_id: &str) -> Result<Value> {
        self.call("streamListen", json!({ "streamId": stream_id }))
            .await
    }

    /// Collect notifications from `stream_ids` for `duration`, keeping only
    /// events that match `keep` and stopping early once `max_events` match.
    pub async fn collect_stream_events(
        &self,
        stream_ids: &[&str],
        duration: Duration,
        max_events: usize,
        keep: impl Fn(&Value) -> bool,
    ) -> Result<Vec<Value>> {
        let deadline = Instant::now() + duration;
        let mut socket = self.socket.lock().await;

        let mut newly_subscribed = Vec::new();
        for stream_id in stream_ids {
            let listened = self
                .call_with_socket(
                    &mut socket,
                    "streamListen",
                    json!({ "streamId": stream_id }),
                    self.rpc_timeout,
                )
                .await;
            if listened.is_ok() {
                newly_subscribed.push(*stream_id);
            }
        }

        // DDS replays its stored history (up to thousands of old Stdout,
        // Logging and Extension events) to a new subscriber before it replies
        // to `streamListen`. Drop it so the window only holds events from now
        // on; otherwise stale history fills `max_events` and the window ends
        // at once.
        self.take_buffered(|event| is_replayed_history(event, &newly_subscribed))
            .await;

        let mut events = self.take_buffered(&keep).await;
        events.truncate(max_events);
        while Instant::now() < deadline && events.len() < max_events {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let next = match tokio::time::timeout(remaining, socket.next()).await {
                Ok(value) => value,
                Err(_) => break,
            };

            let Some(message) = next else {
                break;
            };

            let text = match message.context("Failed to read from VM Service websocket")? {
                Message::Text(text) => text,
                Message::Binary(bytes) => match String::from_utf8(bytes.to_vec()) {
                    Ok(text) => text,
                    Err(_) => continue,
                },
                Message::Close(frame) => {
                    if let Some(frame) = frame {
                        bail!("VM Service connection closed: {}", frame.reason);
                    }
                    bail!("VM Service connection closed");
                }
                Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
            };
            if let Some(event) = parse_stream_notification(&text)? {
                if keep(&event) {
                    events.push(event);
                }
            }
        }

        Ok(events)
    }

    // ── Low-level RPC ───────────────────────────────────────────────

    /// Keep a notification for later readers. Service registrations update the
    /// service registry instead; the buffer is capped so a long session with
    /// the Extension stream on doesn't grow without bound.
    async fn buffer_notification(&self, event: Value) {
        if vm_events::apply_service_event(&mut self.events.lock().await.services, &event) {
            return;
        }
        let mut buffered = self.notification_buffer.lock().await;
        if buffered.len() >= MAX_BUFFERED_NOTIFICATIONS {
            buffered.remove(0);
        }
        buffered.push(event);
    }

    /// Send one request and wait for its answer, for at most the client's
    /// request timeout.
    pub(crate) async fn call(&self, method: &str, params: Value) -> Result<Value> {
        self.call_with_timeout(method, params, self.rpc_timeout)
            .await
    }

    async fn call_with_timeout(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value> {
        let mut socket = self.socket.lock().await;
        self.call_with_socket(&mut socket, method, params, timeout)
            .await
    }

    /// Send one request on `socket` and wait up to `timeout` for its answer,
    /// buffering the stream notifications that arrive meanwhile. An answer
    /// that comes after the timeout is skipped by later calls, which each wait
    /// for their own id.
    async fn call_with_socket(
        &self,
        socket: &mut WsStream,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let payload = serde_json::to_string(&request)?;
        let mut unreadable = None;
        let exchange = self.exchange(socket, payload, id, &mut unreadable);
        let Ok(answer) = tokio::time::timeout(timeout, exchange).await else {
            let mut message = format!(
                "VM Service did not answer `{method}` within {}",
                seconds(timeout)
            );
            if let Some(err) = unreadable {
                message.push_str(&format!(
                    "; it sent a message Falcon could not read ({err})"
                ));
            }
            bail!(message);
        };
        answer
    }

    /// Write `payload`, then read messages until the answer to `id` arrives.
    /// The last message that could not be parsed is kept in `unreadable`, so a
    /// timeout can say why no answer was recognized.
    async fn exchange(
        &self,
        socket: &mut WsStream,
        payload: String,
        id: u64,
        unreadable: &mut Option<String>,
    ) -> Result<Value> {
        socket
            .send(Message::Text(payload))
            .await
            .context("Failed to write to VM Service websocket")?;

        while let Some(message) = socket.next().await {
            let text = match message.context("Failed to read from VM Service websocket")? {
                Message::Text(text) => text.to_string(),
                Message::Binary(bytes) => match String::from_utf8(bytes.to_vec()) {
                    Ok(text) => text,
                    Err(_) => continue,
                },
                Message::Close(frame) => {
                    if let Some(frame) = frame {
                        bail!("VM Service connection closed: {}", frame.reason);
                    }
                    bail!("VM Service connection closed");
                }
                Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
            };
            let value = match vm_message::parse(&text) {
                Ok(value) => value,
                Err(err) => {
                    *unreadable = Some(err);
                    continue;
                }
            };
            if let Some(result) = response_to(&value, id)? {
                return Ok(result);
            }
            if let Some(event) = stream_notification(&value) {
                self.buffer_notification(event).await;
            }
        }

        bail!("VM Service connection closed")
    }
}

/// A duration in whole seconds, or in milliseconds when under a second.
fn seconds(duration: Duration) -> String {
    if duration >= Duration::from_secs(1) {
        format!("{}s", duration.as_secs())
    } else {
        format!("{}ms", duration.as_millis())
    }
}

fn parse_response(message: &str, expected_id: u64) -> Result<Option<Value>> {
    match vm_message::parse(message) {
        Ok(resp) => response_to(&resp, expected_id),
        Err(_) => Ok(None),
    }
}

/// The result carried by `resp` if it answers request `expected_id`.
fn response_to(resp: &Value, expected_id: u64) -> Result<Option<Value>> {
    if resp.get("id").and_then(|id| id.as_u64()) != Some(expected_id) {
        return Ok(None);
    }

    if let Some(err) = resp.get("error") {
        bail!("VM Service error: {err}");
    }

    Ok(Some(resp["result"].clone()))
}

fn parse_stream_notification(message: &str) -> Result<Option<Value>> {
    Ok(vm_message::parse(message)
        .ok()
        .and_then(|resp| stream_notification(&resp)))
}

/// The event carried by `resp` if it is a stream notification.
fn stream_notification(resp: &Value) -> Option<Value> {
    if resp.get("method").and_then(|method| method.as_str()) != Some("streamNotify") {
        return None;
    }
    resp.get("params").cloned()
}

/// Whether a `getIsolate` response reports the isolate as paused
/// (`PauseInterrupted`, `PauseBreakpoint`, `PauseStart`, …).
fn isolate_is_paused(isolate: &Value) -> bool {
    isolate["pauseEvent"]["kind"]
        .as_str()
        .is_some_and(|kind| kind.starts_with("Pause"))
}

/// Whether a buffered notification belongs to a stream this client subscribed
/// to just now. Such events arrived with the `streamListen` reply, so they are
/// DDS history, not events from the collection window.
fn is_replayed_history(event: &Value, newly_subscribed: &[&str]) -> bool {
    event["streamId"]
        .as_str()
        .is_some_and(|stream| newly_subscribed.contains(&stream))
}

// ──────────────────────────────────────────────────────────────────────
// Data types returned by the VM Service helpers
// ──────────────────────────────────────────────────────────────────────

/// Which diagnostics settings [`VmServiceClient::enable_extensions_with_status`]
/// managed to turn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtensionStatus {
    /// The isolate was paused, so Flutter extensions were skipped.
    pub isolate_paused: bool,
    /// `ext.flutter.debugAllowBanner` accepted `enabled: false`.
    pub debug_banner_hidden: bool,
    /// `setVMTimelineFlags` recorded the Dart, Embedder and GC streams.
    pub vm_timeline: bool,
}

#[derive(Debug, Clone)]
pub struct MemoryUsage {
    pub heap_usage_bytes: u64,
    pub heap_capacity_bytes: u64,
    pub external_usage_bytes: u64,
}

impl MemoryUsage {
    pub fn heap_usage_mb(&self) -> f64 {
        self.heap_usage_bytes as f64 / (1024.0 * 1024.0)
    }
    pub fn heap_capacity_mb(&self) -> f64 {
        self.heap_capacity_bytes as f64 / (1024.0 * 1024.0)
    }
    pub fn external_usage_mb(&self) -> f64 {
        self.external_usage_bytes as f64 / (1024.0 * 1024.0)
    }
}

#[derive(Debug, Clone)]
pub struct RenderingStats {
    pub total_frames: u64,
    pub dropped_frames: u64,
    pub avg_frame_build_time_ms: f64,
    pub max_frame_build_time_ms: f64,
    pub avg_frame_raster_time_ms: f64,
    pub max_frame_raster_time_ms: f64,
}

impl RenderingStats {
    pub fn dropped_frame_pct(&self) -> f64 {
        if self.total_frames == 0 {
            0.0
        } else {
            (self.dropped_frames as f64 / self.total_frames as f64) * 100.0
        }
    }
}

#[cfg(test)]
mod tests {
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
}

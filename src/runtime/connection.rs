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

mod inspector;
mod launch;
mod profiling;
mod rpc;

#[cfg(test)]
use launch::*;
pub use launch::{convert_to_websocket_url, launch_flutter_run, normalize_vm_service_uri};
use rpc::*;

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

    // ── CPU / timeline diagnostics ──────────────────────────────────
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
mod tests;

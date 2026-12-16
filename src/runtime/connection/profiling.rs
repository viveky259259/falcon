//! CPU, timeline, network and debugger calls, plus raw stream collection.

use super::*;

impl VmServiceClient {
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
}

//! Low-level JSON-RPC exchange with the VM service and message parsing.

use super::*;

impl VmServiceClient {
    // ── Low-level RPC ───────────────────────────────────────────────

    /// Keep a notification for later readers. Service registrations update the
    /// service registry instead; the buffer is capped so a long session with
    /// the Extension stream on doesn't grow without bound.
    pub(super) async fn buffer_notification(&self, event: Value) {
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

    pub(super) async fn call_with_timeout(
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
    pub(super) async fn call_with_socket(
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
    pub(super) async fn exchange(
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
pub(super) fn seconds(duration: Duration) -> String {
    if duration >= Duration::from_secs(1) {
        format!("{}s", duration.as_secs())
    } else {
        format!("{}ms", duration.as_millis())
    }
}

pub(super) fn parse_response(message: &str, expected_id: u64) -> Result<Option<Value>> {
    match vm_message::parse(message) {
        Ok(resp) => response_to(&resp, expected_id),
        Err(_) => Ok(None),
    }
}

/// The result carried by `resp` if it answers request `expected_id`.
pub(super) fn response_to(resp: &Value, expected_id: u64) -> Result<Option<Value>> {
    if resp.get("id").and_then(|id| id.as_u64()) != Some(expected_id) {
        return Ok(None);
    }

    if let Some(err) = resp.get("error") {
        bail!("VM Service error: {err}");
    }

    Ok(Some(resp["result"].clone()))
}

pub(super) fn parse_stream_notification(message: &str) -> Result<Option<Value>> {
    Ok(vm_message::parse(message)
        .ok()
        .and_then(|resp| stream_notification(&resp)))
}

/// The event carried by `resp` if it is a stream notification.
pub(super) fn stream_notification(resp: &Value) -> Option<Value> {
    if resp.get("method").and_then(|method| method.as_str()) != Some("streamNotify") {
        return None;
    }
    resp.get("params").cloned()
}

/// Whether a `getIsolate` response reports the isolate as paused
/// (`PauseInterrupted`, `PauseBreakpoint`, `PauseStart`, …).
pub(super) fn isolate_is_paused(isolate: &Value) -> bool {
    isolate["pauseEvent"]["kind"]
        .as_str()
        .is_some_and(|kind| kind.starts_with("Pause"))
}

/// Whether a buffered notification belongs to a stream this client subscribed
/// to just now. Such events arrived with the `streamListen` reply, so they are
/// DDS history, not events from the collection window.
pub(super) fn is_replayed_history(event: &Value, newly_subscribed: &[&str]) -> bool {
    event["streamId"]
        .as_str()
        .is_some_and(|stream| newly_subscribed.contains(&stream))
}

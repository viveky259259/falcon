//! Flutter inspector calls: widget trees, selection, reloads and screenshots.

use super::*;

impl VmServiceClient {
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

    pub(super) async fn root_widget_tree(&self, with_previews: bool) -> Result<Value> {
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
    pub(super) async fn inspector_screenshot_at_known_scale(
        &self,
        id: &str,
    ) -> Result<(String, f64)> {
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
    pub(super) async fn inspector_screenshot(
        &self,
        id: &str,
        limit: f64,
        max_scale: f64,
    ) -> Result<String> {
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
}

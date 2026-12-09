//! Shared plumbing for MCP tools that act on a running Flutter app, plus the
//! `screenshot` tool.
//!
//! Every runtime tool targets the app started by `run_app`, or any debug app
//! whose VM Service URI the caller passes as `attach`. None of them launches
//! `flutter run` on its own, each call has a deadline, and all of them are
//! refused over `Trust::Remote` (the HTTP bridge): they write files and talk
//! to a local debug port.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::schema::JSON_SCHEMA_DRAFT_07;
use crate::doctor::Trust;
use crate::runtime::combined_capture::{self, CaptureSource, FlutterShot};
use crate::runtime::connection::VmServiceClient;
use crate::runtime::native::{SystemRunner, Tools};

/// Key under which a tool result carries images for the MCP server to turn
/// into `{"type":"image"}` content blocks. The server strips it from the text.
pub const MCP_IMAGES_KEY: &str = "_mcp_images";

/// Refuse a runtime tool over an untrusted transport.
pub fn refuse_remote(trust: Trust, tool: &str) -> Result<(), String> {
    if trust == Trust::Remote {
        return Err(format!(
            "{tool} is not permitted over this transport; call it from the MCP stdio server \
             (falcon-mcp)"
        ));
    }
    Ok(())
}

/// The VM Service URI and project directory a runtime call should use.
pub fn resolve_target(
    attach: Option<&str>,
    path: Option<&str>,
) -> Result<(String, PathBuf), String> {
    let project = path
        .map(PathBuf::from)
        .or_else(super::app_session::current_project)
        .unwrap_or_else(|| PathBuf::from("."));
    let uri = match attach.map(str::trim).filter(|a| !a.is_empty()) {
        Some(a) => a.to_string(),
        None => match super::app_session::current_uri(path.map(std::path::Path::new))? {
            Some(uri) => uri,
            // Another Falcon process may be running this project's app; the
            // project records how to reach it.
            None => crate::project_data::read_running_app(&project)
                .map(|app| app.vm_service_uri)
                .ok_or(
                    "No running app: call run_app first, or pass `attach` with the VM Service URI \
                     printed by `flutter run`",
                )?,
        },
    };
    Ok((uri, project))
}

/// Run `fut` on a fresh runtime with a deadline of `secs` seconds.
pub fn run_async<T, F>(what: &str, secs: u64, fut: F) -> Result<T, String>
where
    F: Future<Output = anyhow::Result<T>>,
{
    let rt = tokio::runtime::Runtime::new()
        .map_err(|e| format!("Failed to start async runtime: {}", e))?;
    match rt.block_on(async { tokio::time::timeout(Duration::from_secs(secs), fut).await }) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(format!("{what} failed: {:#}", e)),
        Err(_) => Err(format!(
            "{what} timed out after {secs}s; is the app still running?"
        )),
    }
}

/// Connect to the app's VM Service. With a URI, `connect_client` never
/// launches the app, so the project path is unused.
pub async fn connect(uri: &str) -> anyhow::Result<VmServiceClient> {
    let (_, client) = crate::runtime::tools::connect_client(Path::new("."), Some(uri)).await?;
    Ok(client)
}

/// Read PNG files into the value stored under [`MCP_IMAGES_KEY`].
pub fn png_images(paths: &[PathBuf]) -> Result<Value, String> {
    let mut images = Vec::new();
    for path in paths {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("Failed to read image {}: {}", path.display(), e))?;
        images.push(json!({ "data": STANDARD.encode(bytes), "mimeType": "image/png" }));
    }
    Ok(Value::Array(images))
}

/// Where an output of `kind` goes by default: the project's
/// `.falcon-data/outputs/<kind>/` when `project` is (inside) a Flutter
/// project, else a new path under the temp directory.
pub fn default_output(project: &std::path::Path, kind: &str, label: &str, ext: &str) -> PathBuf {
    crate::project_data::project_root(project)
        .and_then(|root| crate::project_data::output_path(&root, kind, label, ext).ok())
        .unwrap_or_else(|| temp_output(&format!("falcon-mcp-{kind}"), label, ext))
}

/// Pin a path the caller chose before writing to it (see
/// [`crate::project_data::pin_output_at`]); an error means don't write.
pub fn pin_output(path: &std::path::Path, kind: &str, tool: &str) -> Result<(), String> {
    crate::project_data::pin_output_at(path, kind, tool).map_err(|e| {
        format!(
            "Not writing to {}: it could not be recorded in the project's .falcon-data, \
             so it would not be protected from pruning ({e})",
            path.display()
        )
    })
}

/// Record an output Falcon placed itself (after writing it), so it can be
/// listed and later pruned.
pub fn record_managed(path: &std::path::Path, kind: &str, tool: &str) {
    if let Err(e) = crate::project_data::record_output_at(path, kind, tool, true) {
        eprintln!(
            "falcon-mcp: could not index {} ({e}); nothing was pruned",
            path.display()
        );
    }
}

/// A new file path under the temp directory, e.g. for a screenshot.
pub fn temp_output(dir: &str, prefix: &str, ext: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    let name = format!("{}-{}-{}", prefix, std::process::id(), stamp);
    let name = if ext.is_empty() {
        name
    } else {
        format!("{name}.{ext}")
    };
    std::env::temp_dir().join(dir).join(name)
}

/// Schema properties every runtime tool accepts.
pub fn target_properties() -> serde_json::Map<String, Value> {
    let mut props = serde_json::Map::new();
    props.insert(
        "attach".into(),
        json!({
            "type": "string",
            "description": "VM Service URI of a running debug app. Omit to use the app started by run_app."
        }),
    );
    props.insert(
        "path".into(),
        json!({
            "type": "string",
            "description": "Flutter project directory. Defaults to the run_app project, else '.'"
        }),
    );
    props
}

/// A strict object schema: the target properties plus `extra`.
pub fn runtime_schema(extra: Value, required: &[&str]) -> Value {
    let mut props = target_properties();
    if let Value::Object(extra) = extra {
        props.extend(extra);
    }
    json!({
        "$schema": JSON_SCHEMA_DRAFT_07,
        "type": "object",
        "additionalProperties": false,
        "properties": props,
        "required": required,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out: Option<String>,
    #[serde(default = "default_true")]
    pub include_image: bool,
    #[serde(default)]
    pub source: CaptureSource,
}

fn default_true() -> bool {
    true
}

pub fn screenshot_input_schema() -> Value {
    runtime_schema(
        json!({
            "device": { "type": "string", "description": "Device id from `flutter devices` for native capture and the OS-screenshot fallback. Defaults to the run_app device." },
            "out": { "type": "string", "description": "Where to write the PNG. Defaults to a new file in the system temp directory." },
            "include_image": { "type": "boolean", "default": true, "description": "Return the PNG inline so you can see it (default true)" },
            "source": {
                "type": "string",
                "enum": ["flutter", "native", "auto"],
                "default": "flutter",
                "description": "flutter: what Flutter draws (default). native: the device screen from adb (Android), simctl (iOS simulator) or the macOS window, including system dialogs and the status bar. auto: take both and return the device screen, with native_overlay.detected=true, when something native covers the app (e.g. a permission prompt); otherwise Flutter's image."
            }
        }),
        &[],
    )
}

pub const SCREENSHOT_DESCRIPTION: &str = "Capture a PNG of the running Flutter app and return it as an image, so you can see the screen you just changed. Uses the app started by run_app, or `attach`. Flutter's own capture misses what the OS draws (permission prompts, photo pickers, sign-in and share sheets, the status bar, platform views): after an action that may open one, use source=auto. Each image costs many tokens: to check what is on screen, call widget_tree first and screenshot only to judge visuals. Use this instead of adb, `xcrun simctl io screenshot` or `flutter screenshot`. Flutter web is not supported.";

/// The `screenshot` MCP tool.
pub fn execute_screenshot(args: &Value, trust: Trust) -> Result<Value, String> {
    refuse_remote(trust, "screenshot")?;
    let args: ScreenshotArgs = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid screenshot arguments: {}", e))?;
    // Native capture works without a VM Service, so only a Flutter capture
    // needs the app; the others fall back to `path` (or `.`) for the folder.
    let target = resolve_target(args.attach.as_deref(), args.path.as_deref());
    let project = match &target {
        Ok((_, project)) => project.clone(),
        Err(e) if matches!(args.source, CaptureSource::Flutter) => return Err(e.clone()),
        Err(_) => args
            .path
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    let managed = args.out.is_none();
    let out = args
        .out
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| default_output(&project, "screenshots", "screenshot", "png"));

    if !managed {
        pin_output(&out, "screenshots", "mcp:screenshot")?;
    }
    let mut result = match args.source {
        CaptureSource::Flutter => {
            let (uri, project) = target?;
            let device = args
                .device
                .clone()
                .or_else(super::app_session::current_device);
            let report = capture(&uri, &project, &out, device.as_deref())?;
            serde_json::to_value(&report)
        }
        CaptureSource::Native | CaptureSource::Auto => {
            let report = capture_with_native(&args, &out)?;
            serde_json::to_value(&report)
        }
    }
    .map_err(|e| format!("Failed to encode report: {}", e))?;
    if managed {
        record_managed(&out, "screenshots", "mcp:screenshot");
    }
    if args.include_image {
        result[MCP_IMAGES_KEY] = png_images(&[out])?;
    }
    Ok(result)
}

/// `source=native` or `source=auto`. The device defaults to the run_app
/// session's; `auto` without a Flutter target returns the device image.
fn capture_with_native(
    args: &ScreenshotArgs,
    out: &Path,
) -> Result<combined_capture::CombinedReport, String> {
    let device = args
        .device
        .clone()
        .or_else(super::app_session::current_device);
    let project = args
        .path
        .as_deref()
        .map(PathBuf::from)
        .or_else(super::app_session::current_project)
        .unwrap_or_else(|| PathBuf::from("."));
    let (runner, tools) = (SystemRunner, Tools::detect());
    if args.source == CaptureSource::Native {
        return combined_capture::capture_native(device.as_deref(), &project, out, &runner, &tools);
    }
    let target = resolve_target(args.attach.as_deref(), args.path.as_deref());
    let flutter = |path: &Path| -> Result<FlutterShot, String> {
        let (uri, project) = target?;
        capture(&uri, &project, path, device.as_deref()).map(FlutterShot::from)
    };
    let mut report =
        combined_capture::capture_auto(device.as_deref(), &project, out, flutter, &runner, &tools)?;
    let android = matches!(
        report.native_target.as_deref(),
        Some("android-emulator" | "android-device")
    );
    if report.returned == "native" && android {
        if let Some(note) = report.note.as_mut() {
            note.push_str(" Call widget_tree with native=true to read it as text.");
        }
    }
    Ok(report)
}

fn capture(
    uri: &str,
    project: &Path,
    out: &Path,
    device: Option<&str>,
) -> Result<crate::runtime::tools::ScreenshotToolReport, String> {
    run_async("Screenshot", 30, async {
        let client = connect(uri).await?;
        crate::runtime::tools::collect_screenshot(&client, uri, out, project, device).await
    })
}

/// Turn a tool result into MCP `content` blocks: the JSON as text, plus one
/// image block per entry under [`MCP_IMAGES_KEY`].
pub fn into_content_blocks(mut result: Value) -> Vec<Value> {
    let images = result
        .as_object_mut()
        .and_then(|obj| obj.remove(MCP_IMAGES_KEY));
    let mut blocks = vec![json!({
        "type": "text",
        "text": serde_json::to_string_pretty(&result).unwrap_or_default(),
    })];
    for image in images
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let (Some(data), Some(mime)) = (image.get("data"), image.get("mimeType")) {
            blocks.push(json!({ "type": "image", "data": data, "mimeType": mime }));
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_trust_is_refused_before_anything_runs() {
        let err = execute_screenshot(&json!({"attach": "http://127.0.0.1:1/x=/"}), Trust::Remote)
            .unwrap_err();
        assert!(err.contains("not permitted"), "{}", err);
    }

    #[test]
    fn without_attach_or_session_the_error_says_what_to_do() {
        let err = execute_screenshot(&json!({}), Trust::Local).unwrap_err();
        assert!(err.contains("run_app"), "{}", err);
    }

    #[test]
    fn unknown_args_are_rejected() {
        let err = execute_screenshot(
            &json!({"attach": "http://127.0.0.1:1/x=/", "launch": true}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.contains("unknown field"), "{}", err);
    }

    #[test]
    fn runtime_schema_is_strict_and_has_target_fields() {
        let schema = screenshot_input_schema();
        assert_eq!(schema["additionalProperties"], json!(false));
        assert!(schema["properties"]["attach"].is_object());
        assert!(schema["properties"]["out"].is_object());
    }

    #[test]
    fn source_is_in_the_schema_and_validated() {
        let schema = screenshot_input_schema();
        assert_eq!(
            schema["properties"]["source"]["enum"],
            json!(["flutter", "native", "auto"])
        );
        assert_eq!(schema["properties"]["source"]["default"], "flutter");
        let err = execute_screenshot(&json!({"source": "both"}), Trust::Local).unwrap_err();
        assert!(err.contains("unknown variant"), "{}", err);
        assert!(SCREENSHOT_DESCRIPTION.contains("source=auto"));
    }

    #[test]
    fn native_source_needs_a_device_and_refuses_unsupported_ones() {
        let err = execute_screenshot(&json!({"source": "native"}), Trust::Local).unwrap_err();
        assert!(err.contains("device id"), "{}", err);
        let err = execute_screenshot(
            &json!({"source": "native", "device": "chrome", "include_image": false}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.contains("not supported for web"), "{}", err);
    }

    #[test]
    fn auto_without_any_target_explains_both_failures() {
        let err = execute_screenshot(&json!({"source": "auto"}), Trust::Local).unwrap_err();
        assert!(
            err.contains("flutter:") && err.contains("native:"),
            "{}",
            err
        );
        assert!(err.contains("run_app"), "{}", err);
    }

    #[test]
    fn temp_output_is_under_temp() {
        let path = temp_output("falcon-mcp-screenshots", "screenshot", "png");
        assert!(path.starts_with(std::env::temp_dir()));
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("png"));
    }

    #[test]
    fn content_blocks_split_out_every_image() {
        let result = json!({
            "method": "rasterizer",
            MCP_IMAGES_KEY: [
                {"data": "aGk=", "mimeType": "image/png"},
                {"data": "aGo=", "mimeType": "image/png"}
            ]
        });
        let blocks = into_content_blocks(result);
        assert_eq!(blocks.len(), 3);
        let text = blocks[0]["text"].as_str().unwrap();
        assert!(text.contains("rasterizer") && !text.contains(MCP_IMAGES_KEY));
        assert_eq!(
            blocks[2],
            json!({"type": "image", "data": "aGo=", "mimeType": "image/png"})
        );
    }

    #[test]
    fn content_blocks_without_image_are_text_only() {
        let blocks = into_content_blocks(json!({"ok": true}));
        assert_eq!(blocks.len(), 1);
    }

    #[test]
    fn unreachable_app_fails_with_a_clear_error() {
        let out = std::env::temp_dir().join("falcon-mcp-screenshot-test-never-written.png");
        let err = execute_screenshot(
            &json!({"attach": "http://127.0.0.1:1/x=/", "out": out.to_string_lossy()}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.starts_with("Screenshot failed"), "{}", err);
        assert!(!out.exists());
    }
}

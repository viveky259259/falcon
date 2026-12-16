//! Screenshot capture: VM Service, device and `flutter screenshot` fallbacks.

use super::*;

/// What a capture made by `method` shows, when it is not the whole device
/// screen. `rasterizer` and `inspector` render only Flutter's own surface.
pub fn screenshot_note(method: &str) -> Option<&'static str> {
    match method {
        "rasterizer" | "inspector" => Some(
            "Flutter-rendered app surface only: no status bar, notch or system UI. Good for checking layout; not a device screenshot.",
        ),
        _ => None,
    }
}

/// Decode a base64-encoded PNG returned by `_flutter.screenshot` into raw bytes.
pub(super) fn decode_screenshot(base64_png: &str) -> Result<Vec<u8>> {
    STANDARD
        .decode(base64_png.trim())
        .map_err(|e| anyhow::anyhow!("Failed to decode base64 screenshot payload: {e}"))
}

pub async fn connect_client(
    project_path: &Path,
    attach_uri: Option<&str>,
) -> Result<(String, VmServiceClient)> {
    let vm_uri = match attach_uri {
        Some(uri) => uri.to_string(),
        None => launch_flutter_run(project_path).await?,
    };
    let client = VmServiceClient::connect(&vm_uri).await?;
    client.enable_extensions().await?;
    Ok((vm_uri, client))
}

/// Capture a screenshot of the running app, writing a PNG to `output_path`.
///
/// Cross-platform strategy so every target Flutter supports is covered:
///  1. **rasterizer** — VM Service `_flutter.screenshot` renders the layer tree
///     to a PNG. Works on Android, iOS, macOS, Windows, and Linux.
///  2. **device** — fall back to the `flutter screenshot` CLI, which captures the
///     OS framebuffer (e.g. `adb screencap` on Android) when the rasterizer path
///     is unavailable.
///  3. **web** — neither path applies (Flutter web runs on DWDS, not the Dart VM
///     rasterizer); the returned error explains this rather than crashing.
pub async fn collect_screenshot(
    client: &VmServiceClient,
    vm_service_uri: &str,
    output_path: &Path,
    project_path: &Path,
    device: Option<&str>,
) -> Result<ScreenshotToolReport> {
    let method = capture_screenshot_file(client, output_path, project_path, device).await?;
    let byte_count = std::fs::metadata(output_path)
        .map(|m| m.len() as usize)
        .unwrap_or(0);

    Ok(ScreenshotToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        output_path: output_path.display().to_string(),
        byte_count,
        note: screenshot_note(&method),
        method,
    })
}

/// Capture a single PNG to `output_path` using the cross-platform strategy and
/// return which method succeeded (`"rasterizer"`, `"inspector"` or `"device"`). Shared by the
/// one-shot `screenshot` command and the `journey` recorder. The order comes
/// from [`super::super::capture_order::capture_order`]: Android never uses the engine
/// rasterizer, which crashes apps under Impeller on OpenGLES.
pub async fn capture_screenshot_file(
    client: &VmServiceClient,
    output_path: &Path,
    project_path: &Path,
    device: Option<&str>,
) -> Result<String> {
    use super::super::capture_order::{capture_order, CapturePath};
    ensure_parent_dir(output_path);
    let operating_system = client
        .call("getVM", serde_json::json!({}))
        .await
        .ok()
        .and_then(|vm| vm["operatingSystem"].as_str().map(str::to_string))
        .unwrap_or_default();
    let write = |bytes: &[u8]| {
        std::fs::write(output_path, bytes).map_err(|e| {
            anyhow::anyhow!(
                "Failed to write screenshot to {}: {e}",
                output_path.display()
            )
        })
    };
    let mut failures: Vec<String> = Vec::new();
    for path in capture_order(&operating_system) {
        match path {
            CapturePath::Rasterizer => match client.capture_screenshot().await {
                Ok(base64_png) => {
                    write(&decode_screenshot(&base64_png)?)?;
                    return Ok("rasterizer".to_string());
                }
                Err(e) => failures.push(format!("rasterizer (VM Service): {e:#}")),
            },
            // `ext.flutter.inspector.screenshot` renders the root widget and,
            // unlike `_flutter.screenshot`, works under Impeller.
            CapturePath::Inspector => match client.capture_inspector_screenshot().await {
                Ok((base64_png, scale)) => {
                    let bytes = decode_screenshot(&base64_png)?;
                    write(&crop_to_screen(client, bytes, scale).await)?;
                    return Ok("inspector".to_string());
                }
                Err(e) => failures.push(format!(
                    "inspector (ext.flutter.inspector.screenshot): {e:#}"
                )),
            },
            CapturePath::Device => {
                match capture_device(output_path, project_path, device, &operating_system).await {
                    Ok(()) => return Ok("device".to_string()),
                    Err(e) => failures.push(format!("device: {e:#}")),
                }
            }
        }
    }
    anyhow::bail!(
        "Screenshot capture failed on all paths.\n  - {}\n\
         Note: Flutter web targets cannot be captured this way — run on a mobile or desktop device.",
        failures.join("\n  - ")
    )
}

/// The OS screenshot: `adb exec-out screencap -p` for a known Android
/// device, else `flutter screenshot`.
pub(super) async fn capture_device(
    output_path: &Path,
    project_path: &Path,
    device: Option<&str>,
    operating_system: &str,
) -> Result<()> {
    if let (Some(device), "android") = (device, operating_system) {
        use super::super::native::{android, detect_target, SystemRunner, Tools};
        let (runner, tools) = (SystemRunner, Tools::detect());
        if let Some(serial) = detect_target(device, &runner, &tools).android_serial() {
            return android::screencap(serial, output_path, &runner, &tools)
                .map_err(anyhow::Error::msg);
        }
    }
    capture_via_flutter_cli(output_path, project_path, device).await
}

/// Cut an inspector screenshot down to the screen. The inspector paints
/// everything the widgets draw, so a widget that overflows makes the image
/// taller or wider than the screen. `scale` is the image's pixels per
/// physical pixel. The image is returned unchanged when the screen size
/// can't be read or the image already fits.
pub(super) async fn crop_to_screen(client: &VmServiceClient, png: Vec<u8>, scale: f64) -> Vec<u8> {
    let Some(image) = super::super::png_crop::dimensions(&png) else {
        return png;
    };
    let Ok(screen) = super::super::interact::describe(client, 1).await else {
        return png;
    };
    let size = &screen["screen"];
    let number = |key: &str| size[key].as_f64().unwrap_or(0.0);
    let target = super::super::png_crop::screen_crop(
        (
            number("width"),
            number("height"),
            number("device_pixel_ratio"),
        ),
        image,
        scale,
    );
    match target.map(|(w, h)| super::super::png_crop::crop_top_left(&png, w, h)) {
        Some(Ok(Some(cropped))) => cropped,
        _ => png,
    }
}

pub(super) fn ensure_parent_dir(output_path: &Path) {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).ok();
        }
    }
}

/// Fall back to `flutter screenshot` for OS-level device capture.
pub(super) async fn capture_via_flutter_cli(
    output_path: &Path,
    project_path: &Path,
    device: Option<&str>,
) -> Result<()> {
    let mut command = tokio::process::Command::new(crate::program::flutter());
    command.arg("screenshot").current_dir(project_path);
    command.arg(format!("--out={}", output_path.display()));
    if let Some(device) = device {
        command.arg("-d").arg(device);
    }

    let output = output_within(command, FLUTTER_SCREENSHOT_TIMEOUT)
        .await
        .map_err(|e| anyhow::anyhow!("`flutter screenshot` {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(
            "`flutter screenshot` exited with {}: {}",
            output.status,
            stderr.trim()
        );
    }
    if !output_path.exists() {
        anyhow::bail!("`flutter screenshot` reported success but no file was written");
    }
    Ok(())
}

/// Run `command` to completion with captured output, killing it if it runs
/// longer than `timeout`. Errors read as a predicate of the command's name.
pub(super) async fn output_within(
    mut command: tokio::process::Command,
    timeout: Duration,
) -> Result<std::process::Output> {
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let child = command
        .spawn()
        .map_err(|e| anyhow::anyhow!("could not be started (is Flutter on PATH?): {e}"))?;
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(output) => output.map_err(|e| anyhow::anyhow!("failed while running: {e}")),
        // Dropping the timed-out future drops the child, which kills it.
        Err(_) => anyhow::bail!(
            "did not finish within {}s and was stopped",
            timeout.as_secs_f32()
        ),
    }
}

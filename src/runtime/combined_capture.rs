//! Screenshots from a chosen source: Flutter's render, the device screen, or
//! both compared (`auto`), so system dialogs drawn over the app are seen.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::native::{self, NativeCapture, NativeTarget, Runner, Tools};
use super::overlay_compare::{self, Outcome};

/// Where a screenshot comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum CaptureSource {
    /// What Flutter draws, through the VM Service.
    #[default]
    Flutter,
    /// The device screen, through adb, simctl or the macOS window capture.
    Native,
    /// Both, compared: the device image when something native covers the app.
    Auto,
}

/// What the Flutter capture produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlutterShot {
    pub vm_service_uri: String,
    pub isolate_id: String,
    /// `rasterizer`, `inspector` or `device`.
    pub method: String,
}

impl From<super::tools::ScreenshotToolReport> for FlutterShot {
    fn from(r: super::tools::ScreenshotToolReport) -> Self {
        FlutterShot {
            vm_service_uri: r.vm_service_uri,
            isolate_id: r.isolate_id,
            method: r.method,
        }
    }
}

/// `auto`'s verdict on whether something native covers the app.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct NativeOverlay {
    pub detected: bool,
    pub covered_fraction: f64,
}

/// The result of a `native` or `auto` capture.
#[derive(Debug, Clone, Serialize)]
pub struct CombinedReport {
    pub source: CaptureSource,
    /// Which image is at `output_path`: `flutter` or `native`.
    pub returned: String,
    pub output_path: String,
    pub byte_count: usize,
    /// How the returned image was taken, e.g. `rasterizer` or `simctl io screenshot`.
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vm_service_uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isolate_id: Option<String>,
    /// The native target, e.g. `ios-simulator`, when one was captured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_overlay: Option<NativeOverlay>,
    /// The image that was not returned, kept for comparison.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_image_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub elapsed_ms: u64,
}

const NO_DEVICE: &str = "native capture needs a device id: pass `device` (from `flutter devices`) \
                         or start the app with run_app";

/// Capture only the device screen.
pub fn capture_native(
    device: Option<&str>,
    project: &Path,
    out: &Path,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<CombinedReport, String> {
    let started = Instant::now();
    let device = device
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .ok_or_else(|| capitalise(NO_DEVICE))?;
    let target = native::detect_target(device, runner, tools);
    let shot = native::capture(&target, device, project, out, runner, tools)?;
    Ok(CombinedReport {
        source: CaptureSource::Native,
        returned: "native".into(),
        output_path: shot.output_path,
        byte_count: shot.byte_count,
        method: shot.method,
        vm_service_uri: None,
        isolate_id: None,
        native_target: Some(shot.target),
        device: Some(shot.device),
        native_overlay: None,
        other_image_path: None,
        note: None,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

fn capitalise(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// `<dir>/<stem>.<tag>.png` next to `out`.
pub fn sibling(out: &Path, tag: &str) -> PathBuf {
    let stem = out
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "screenshot".into());
    out.with_file_name(format!("{stem}.{tag}.png"))
}

/// The native half of `auto`: refuses targets `auto` should not touch.
fn native_for_auto(
    device: Option<&str>,
    project: &Path,
    out: &Path,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<NativeCapture, String> {
    let device = device
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .ok_or(NO_DEVICE)?;
    let target = native::detect_target(device, runner, tools);
    if target == NativeTarget::MacOs {
        return Err(
            "auto does not use the macOS window capture, which needs Screen Recording \
                    permission and captures whatever overlaps the window; pass source=native to \
                    use it"
                .into(),
        );
    }
    if let Some(err) = native::unsupported_error(&target) {
        return Err(err);
    }
    native::capture(&target, device, project, out, runner, tools)
}

/// Capture both Flutter's render and the device screen at the same time,
/// compare them and return the device image when something native covers
/// the app. `flutter` writes Flutter's PNG to the path it is given.
pub fn capture_auto(
    device: Option<&str>,
    project: &Path,
    out: &Path,
    flutter: impl FnOnce(&Path) -> Result<FlutterShot, String>,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<CombinedReport, String> {
    let started = Instant::now();
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
    }
    let flutter_path = sibling(out, "flutter");
    let native_path = sibling(out, "native");
    let (flutter_result, native_result) = std::thread::scope(|scope| {
        let native = scope.spawn(|| native_for_auto(device, project, &native_path, runner, tools));
        let flutter_result = flutter(&flutter_path);
        let native_result = native
            .join()
            .unwrap_or_else(|_| Err("native capture panicked".to_string()));
        (flutter_result, native_result)
    });

    let mut report = CombinedReport {
        source: CaptureSource::Auto,
        returned: "flutter".into(),
        output_path: out.display().to_string(),
        byte_count: 0,
        method: String::new(),
        vm_service_uri: None,
        isolate_id: None,
        native_target: None,
        device: device.map(str::to_string),
        native_overlay: None,
        other_image_path: None,
        note: None,
        elapsed_ms: 0,
    };
    let chosen = match (flutter_result, native_result) {
        (Ok(f), Ok(n)) => {
            report.vm_service_uri = Some(f.vm_service_uri);
            report.isolate_id = Some(f.isolate_id);
            report.native_target = Some(n.target.clone());
            decide(&mut report, &flutter_path, &native_path, f.method, n.method)
        }
        (Ok(f), Err(native_error)) => {
            report.vm_service_uri = Some(f.vm_service_uri);
            report.isolate_id = Some(f.isolate_id);
            report.method = f.method;
            report.note = Some(format!(
                "Native capture unavailable ({native_error}); returned Flutter's image, which \
                 does not show system dialogs or the status bar."
            ));
            Chosen::Flutter
        }
        (Err(flutter_error), Ok(n)) => {
            report.native_target = Some(n.target);
            report.method = n.method;
            report.note = Some(format!(
                "Flutter capture failed ({flutter_error}); returned the device screenshot."
            ));
            Chosen::Native
        }
        (Err(flutter_error), Err(native_error)) => {
            return Err(format!(
                "Screenshot failed on both sources.\n  - flutter: {flutter_error}\n  - native: \
                 {native_error}"
            ))
        }
    };
    let (keep, other) = match chosen {
        Chosen::Flutter => (&flutter_path, &native_path),
        Chosen::Native => (&native_path, &flutter_path),
    };
    report.returned = match chosen {
        Chosen::Flutter => "flutter".into(),
        Chosen::Native => "native".into(),
    };
    std::fs::rename(keep, out)
        .map_err(|e| format!("Could not move the screenshot to {}: {e}", out.display()))?;
    report.byte_count = std::fs::metadata(out)
        .map(|m| m.len() as usize)
        .unwrap_or(0);
    report.other_image_path = other.exists().then(|| other.display().to_string());
    report.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(report)
}

#[derive(Clone, Copy)]
enum Chosen {
    Flutter,
    Native,
}

/// Compare the two captured images and pick one.
fn decide(
    report: &mut CombinedReport,
    flutter_path: &Path,
    native_path: &Path,
    flutter_method: String,
    native_method: String,
) -> Chosen {
    let outcome = std::fs::read(flutter_path)
        .and_then(|f| std::fs::read(native_path).map(|n| (f, n)))
        .map_err(|e| e.to_string())
        .and_then(|(f, n)| overlay_compare::compare_png(&f, &n).map_err(|e| format!("{e:#}")));
    match outcome {
        Ok(Outcome::Compared(c)) => {
            report.native_overlay = Some(NativeOverlay {
                detected: c.detected,
                covered_fraction: c.covered_fraction,
            });
            if c.detected {
                report.method = native_method;
                report.note = Some(format!(
                    "{:.0}% of the screen differs from what Flutter drew: a system dialog, sheet \
                     or platform view is probably on top (or the screen changed between the two \
                     captures). Returned the device screenshot.",
                    c.covered_fraction * 100.0
                ));
                Chosen::Native
            } else {
                report.method = flutter_method;
                Chosen::Flutter
            }
        }
        Ok(Outcome::Incomparable(why)) => {
            report.method = flutter_method;
            report.note = Some(format!(
                "Could not compare the two images ({why}); returned Flutter's image. The device \
                 screenshot is at other_image_path."
            ));
            Chosen::Flutter
        }
        Err(e) => {
            report.method = flutter_method;
            report.note = Some(format!(
                "Could not compare the two images ({e}); returned Flutter's image."
            ));
            Chosen::Flutter
        }
    }
}

#[cfg(test)]
mod tests;

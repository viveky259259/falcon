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
mod tests {
    use super::*;
    use crate::runtime::native::command::fake::{tools, FakeRunner};

    const ADB: &[u8] = b"List of devices attached\nemulator-5554\tdevice\n";

    /// A `w`x`h` greyscale PNG; `dialog` paints a dimmed screen with a
    /// light box in the middle.
    fn png(w: u32, h: u32, dialog: bool) -> Vec<u8> {
        let mut data = vec![230u8; (w * h) as usize];
        if dialog {
            for y in 0..h {
                for x in 0..w {
                    let (fx, fy) = (x as f64 / w as f64, y as f64 / h as f64);
                    let inside = (0.15..0.85).contains(&fx) && (0.4..0.6).contains(&fy);
                    data[(y * w + x) as usize] = if inside { 250 } else { 150 };
                }
            }
        }
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Grayscale);
        e.set_depth(png::BitDepth::Eight);
        let mut writer = e.write_header().unwrap();
        writer.write_image_data(&data).unwrap();
        writer.finish().unwrap();
        out
    }

    fn flutter_ok(bytes: Vec<u8>) -> impl FnOnce(&Path) -> Result<FlutterShot, String> {
        move |path: &Path| {
            std::fs::write(path, bytes).unwrap();
            Ok(FlutterShot {
                vm_service_uri: "ws://x".into(),
                isolate_id: "isolates/1".into(),
                method: "rasterizer".into(),
            })
        }
    }

    fn android(native_png: Vec<u8>) -> FakeRunner {
        FakeRunner::new().on("adb devices", 0, ADB, "").on(
            "exec-out screencap -p",
            0,
            &native_png,
            "",
        )
    }

    #[test]
    fn auto_returns_flutter_when_the_screens_match() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("shot.png");
        let runner = android(png(108, 240, false));
        let r = capture_auto(
            Some("emulator-5554"),
            dir.path(),
            &out,
            flutter_ok(png(54, 120, false)),
            &runner,
            &tools(),
        )
        .unwrap();
        assert_eq!(r.returned, "flutter");
        assert_eq!(r.method, "rasterizer");
        assert!(!r.native_overlay.unwrap().detected);
        assert_eq!(
            crate::runtime::png_crop::dimensions(&std::fs::read(&out).unwrap()),
            Some((54, 120))
        );
        assert_eq!(
            r.other_image_path.as_deref(),
            Some(sibling(&out, "native").to_string_lossy().as_ref())
        );
        assert!(r.note.is_none());
    }

    #[test]
    fn auto_returns_the_device_image_when_a_dialog_covers_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("shot.png");
        let runner = android(png(108, 240, true));
        let r = capture_auto(
            Some("emulator-5554"),
            dir.path(),
            &out,
            flutter_ok(png(54, 120, false)),
            &runner,
            &tools(),
        )
        .unwrap();
        assert_eq!(r.returned, "native");
        assert_eq!(r.method, "adb screencap");
        assert_eq!(r.native_target.as_deref(), Some("android-emulator"));
        let overlay = r.native_overlay.unwrap();
        assert!(
            overlay.detected && overlay.covered_fraction > 0.5,
            "{overlay:?}"
        );
        assert!(r.note.unwrap().contains("system dialog"));
        assert_eq!(
            crate::runtime::png_crop::dimensions(&std::fs::read(&out).unwrap()),
            Some((108, 240))
        );
    }

    #[test]
    fn auto_falls_back_to_flutter_without_a_device_or_on_unsupported_targets() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("shot.png");
        let runner = FakeRunner::new();
        let r = capture_auto(
            None,
            dir.path(),
            &out,
            flutter_ok(png(10, 20, false)),
            &runner,
            &tools(),
        )
        .unwrap();
        assert_eq!(r.returned, "flutter");
        assert!(r.note.unwrap().contains("device id"));
        assert!(r.other_image_path.is_none());

        let r = capture_auto(
            Some("chrome"),
            dir.path(),
            &out,
            flutter_ok(png(10, 20, false)),
            &runner,
            &tools(),
        )
        .unwrap();
        assert!(r.note.unwrap().contains("not supported for web"));
        let r = capture_auto(
            Some("macos"),
            dir.path(),
            &out,
            flutter_ok(png(10, 20, false)),
            &runner,
            &tools(),
        )
        .unwrap();
        assert!(r.note.unwrap().contains("source=native"));
        assert!(runner.calls().is_empty(), "{:?}", runner.calls());
    }

    #[test]
    fn auto_returns_the_device_image_when_flutter_fails() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("shot.png");
        let runner = android(png(108, 240, false));
        let r = capture_auto(
            Some("emulator-5554"),
            dir.path(),
            &out,
            |_: &Path| Err("VM Service gone".to_string()),
            &runner,
            &tools(),
        )
        .unwrap();
        assert_eq!(r.returned, "native");
        assert!(r.note.unwrap().contains("VM Service gone"));
        assert!(r.native_overlay.is_none());
    }

    #[test]
    fn auto_fails_when_both_sources_fail() {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new().fail("adb devices", "`adb` was not found");
        let err = capture_auto(
            Some("emulator-5554"),
            dir.path(),
            &dir.path().join("s.png"),
            |_: &Path| Err("no app".to_string()),
            &runner,
            &tools(),
        )
        .unwrap_err();
        assert!(err.contains("no app") && err.contains("adb"), "{err}");
    }

    #[test]
    fn auto_does_not_compare_rotated_images() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("shot.png");
        let runner = android(png(240, 108, true));
        let r = capture_auto(
            Some("emulator-5554"),
            dir.path(),
            &out,
            flutter_ok(png(54, 120, false)),
            &runner,
            &tools(),
        )
        .unwrap();
        assert_eq!(r.returned, "flutter");
        assert!(r.native_overlay.is_none());
        assert!(r.note.unwrap().contains("Could not compare"));
    }

    #[test]
    fn native_needs_a_device_and_reports_the_target() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("n.png");
        let err = capture_native(None, dir.path(), &out, &FakeRunner::new(), &tools()).unwrap_err();
        assert!(err.starts_with("Native capture needs a device id"), "{err}");
        let r = capture_native(
            Some("emulator-5554"),
            dir.path(),
            &out,
            &android(png(4, 8, false)),
            &tools(),
        )
        .unwrap();
        assert_eq!(r.returned, "native");
        assert_eq!(r.native_target.as_deref(), Some("android-emulator"));
        assert!(out.exists());
        let err = capture_native(
            Some("windows"),
            dir.path(),
            &out,
            &FakeRunner::new(),
            &tools(),
        )
        .unwrap_err();
        assert!(err.contains("not supported for windows"), "{err}");
    }

    #[test]
    fn sources_parse_from_lowercase_names() {
        let s: CaptureSource = serde_json::from_str("\"auto\"").unwrap();
        assert_eq!(s, CaptureSource::Auto);
        assert_eq!(CaptureSource::default(), CaptureSource::Flutter);
        assert!(serde_json::from_str::<CaptureSource>("\"both\"").is_err());
    }
}

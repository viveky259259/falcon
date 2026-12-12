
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
    FakeRunner::new()
        .on("adb devices", 0, ADB, "")
        .on("exec-out screencap -p", 0, &native_png, "")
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

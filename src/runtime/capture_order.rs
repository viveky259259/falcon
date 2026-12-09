//! Which ways of capturing Flutter's screen to try, in order, per platform.
//!
//! The engine RPC `_flutter.screenshot` (the rasterizer path) must never run
//! on Android: under Impeller on OpenGLES it crashes the app's raster thread
//! (SIGSEGV after "Last layer tree was null when screenshotting"), which
//! kills the app and its VM Service. Android uses the framework capture
//! (`ext.flutter.inspector.screenshot`) and then the device's own screenshot
//! (`adb exec-out screencap -p`).

/// One way of capturing the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapturePath {
    /// The engine RPC `_flutter.screenshot`.
    Rasterizer,
    /// `ext.flutter.inspector.screenshot`, rendered by the framework.
    Inspector,
    /// The OS screenshot: adb on Android when the device is known, else
    /// `flutter screenshot`.
    Device,
}

/// The paths to try for an app whose Dart VM reports `operating_system`
/// (`getVM`'s `operatingSystem`: android, ios, macos, linux, windows, ...).
pub fn capture_order(operating_system: &str) -> &'static [CapturePath] {
    use CapturePath::*;
    match operating_system {
        "android" => &[Inspector, Device],
        _ => &[Rasterizer, Inspector, Device],
    }
}

#[cfg(test)]
mod tests {
    use super::CapturePath::*;
    use super::*;

    #[test]
    fn android_never_uses_the_engine_rasterizer() {
        assert_eq!(capture_order("android"), &[Inspector, Device]);
        assert!(!capture_order("android").contains(&Rasterizer));
    }

    #[test]
    fn other_platforms_keep_the_rasterizer_first() {
        for os in ["ios", "macos", "linux", "windows", ""] {
            assert_eq!(capture_order(os), &[Rasterizer, Inspector, Device], "{os}");
        }
    }
}

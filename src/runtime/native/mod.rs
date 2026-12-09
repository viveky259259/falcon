//! Native (operating-system) capture of a device's screen, and the other
//! things Falcon does to a device without going through Flutter: granting
//! permissions and reading native UI.
//!
//! Flutter's own screenshot shows only what Flutter draws. System permission
//! prompts, photo pickers, sign-in and share sheets, the status bar and
//! platform views are drawn by the OS, so only a native capture shows them.
//!
//! Supported targets: Android (`adb exec-out screencap -p`), the iOS
//! simulator (`xcrun simctl io <udid> screenshot`) and the macOS desktop (the
//! existing window capture). Everything else is refused with a clear error.

pub mod android;
pub mod app_id;
pub mod command;
pub mod ios;
pub mod lifecycle;
pub mod permissions;
pub mod ui_dump;

use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::time::{Duration, Instant};

pub use command::{CmdOutput, Runner, SystemRunner, Tools};

/// Deadline for listing devices (`adb devices`, `simctl list`).
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// Deadline for one native screenshot.
pub const CAPTURE_TIMEOUT: Duration = Duration::from_secs(20);

/// What kind of device a Flutter device id names, as far as native capture
/// is concerned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeTarget {
    /// An Android emulator (`emulator-5554`).
    AndroidEmulator { serial: String },
    /// A physical Android device connected over adb.
    AndroidDevice { serial: String },
    /// An iOS simulator, by UDID.
    IosSimulator {
        udid: String,
        name: String,
        booted: bool,
    },
    /// The macOS desktop app.
    MacOs,
    /// No native capture: `kind` names the target, `reason` says why.
    Unsupported { kind: String, reason: String },
}

impl NativeTarget {
    /// Short label used in reports, e.g. `ios-simulator`.
    pub fn kind(&self) -> &str {
        match self {
            NativeTarget::AndroidEmulator { .. } => "android-emulator",
            NativeTarget::AndroidDevice { .. } => "android-device",
            NativeTarget::IosSimulator { .. } => "ios-simulator",
            NativeTarget::MacOs => "macos",
            NativeTarget::Unsupported { kind, .. } => kind,
        }
    }

    pub fn android_serial(&self) -> Option<&str> {
        match self {
            NativeTarget::AndroidEmulator { serial } | NativeTarget::AndroidDevice { serial } => {
                Some(serial)
            }
            _ => None,
        }
    }
}

/// A UUID such as an iOS simulator UDID: 8-4-4-4-12 hex digits.
fn is_uuid(id: &str) -> bool {
    let parts: Vec<&str> = id.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// A physical iPhone/iPad UDID: `00008030-001A2B3C4D5E6F70` or 40 hex digits.
fn is_apple_device_udid(id: &str) -> bool {
    let hex = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit());
    match id.split_once('-') {
        Some((a, b)) => a.len() == 8 && b.len() == 16 && hex(a) && hex(b),
        None => id.len() == 40 && hex(id),
    }
}

fn unsupported(kind: &str, reason: impl Into<String>) -> NativeTarget {
    NativeTarget::Unsupported {
        kind: kind.to_string(),
        reason: reason.into(),
    }
}

/// Work out what `device` is from the device lists. `simctl_json` is the
/// output of `xcrun simctl list devices --json` and `adb_devices` of
/// `adb devices`; either is `None` when the tool is unavailable.
pub fn classify(
    device: &str,
    simctl_json: Option<&str>,
    adb_devices: Option<&str>,
) -> NativeTarget {
    let id = device.trim();
    match id {
        "macos" => return NativeTarget::MacOs,
        "windows" | "linux" => {
            return unsupported(
                id,
                format!("Falcon has no native screen capture for the {id} desktop"),
            )
        }
        "chrome" | "edge" | "web-server" => {
            return unsupported(
                "web",
                "a browser page has no native device screen to capture",
            )
        }
        "flutter-tester" => {
            return unsupported("flutter-tester", "the headless test device has no screen")
        }
        _ => {}
    }
    if let Some(sim) = simctl_json.and_then(|json| ios::find_simulator(json, id)) {
        return sim;
    }
    if let Some(state) = adb_devices.and_then(|text| android::device_state(text, id)) {
        return match state.as_str() {
            "device" if id.starts_with("emulator-") => NativeTarget::AndroidEmulator {
                serial: id.to_string(),
            },
            "device" => NativeTarget::AndroidDevice {
                serial: id.to_string(),
            },
            other => unsupported(
                "android",
                format!("adb lists {id} as `{other}`, not ready (`device`)"),
            ),
        };
    }
    if is_apple_device_udid(id) {
        return unsupported(
            "ios-device",
            "physical iPhones and iPads have no command-line screenshot Falcon can rely on; \
             use an iOS simulator",
        );
    }
    let mut looked = Vec::new();
    if adb_devices.is_some() {
        looked.push("`adb devices`");
    }
    if simctl_json.is_some() {
        looked.push("the iOS simulator list");
    }
    let looked = if looked.is_empty() {
        "neither adb nor xcrun is available".to_string()
    } else {
        format!("it is not in {}", looked.join(" or "))
    };
    unsupported(
        "unknown",
        format!("device `{id}` is not a running Android device, iOS simulator or macOS ({looked})"),
    )
}

/// Classify `device` by asking adb and simctl (only what is needed).
pub fn detect_target(device: &str, runner: &dyn Runner, tools: &Tools) -> NativeTarget {
    let id = device.trim();
    let quick = classify(id, None, None);
    if !matches!(&quick, NativeTarget::Unsupported { kind, .. } if kind == "unknown" || kind == "ios-device")
    {
        return quick;
    }
    let simctl = if cfg!(target_os = "macos") && is_uuid(id) {
        ios::list_devices(runner, tools).ok()
    } else {
        None
    };
    if let Some(json) = &simctl {
        if let Some(sim) = ios::find_simulator(json, id) {
            return sim;
        }
    }
    let adb = android::list_devices(runner, tools).ok();
    classify(id, simctl.as_deref(), adb.as_deref())
}

/// One native screenshot.
#[derive(Debug, Clone, Serialize)]
pub struct NativeCapture {
    pub target: String,
    pub device: String,
    /// Which tool took it, e.g. `adb screencap`.
    pub method: String,
    pub output_path: String,
    pub byte_count: usize,
    pub elapsed_ms: u64,
}

/// The `native capture not supported` error for `target`, if it has none.
pub fn unsupported_error(target: &NativeTarget) -> Option<String> {
    match target {
        NativeTarget::Unsupported { kind, reason } => Some(format!(
            "Native capture is not supported for {kind}: {reason}"
        )),
        _ => None,
    }
}

/// Capture the device screen to `out` as a PNG.
pub fn capture(
    target: &NativeTarget,
    device: &str,
    project: &Path,
    out: &Path,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<NativeCapture, String> {
    if let Some(err) = unsupported_error(target) {
        return Err(err);
    }
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
    }
    let started = Instant::now();
    let method = match target {
        NativeTarget::AndroidEmulator { serial } | NativeTarget::AndroidDevice { serial } => {
            android::screencap(serial, out, runner, tools)?;
            "adb screencap"
        }
        NativeTarget::IosSimulator { udid, name, booted } => {
            if !booted {
                return Err(format!(
                    "The iOS simulator {name} ({udid}) is not booted; boot it or pick another device"
                ));
            }
            ios::screenshot(udid, out, runner, tools)?;
            "simctl io screenshot"
        }
        NativeTarget::MacOs => {
            crate::runtime::screenshot::capture_current_app(project, out)
                .map_err(|e| format!("{e:#}"))?;
            "macos window"
        }
        NativeTarget::Unsupported { .. } => unreachable!("handled above"),
    };
    let byte_count = std::fs::metadata(out)
        .map(|m| m.len() as usize)
        .unwrap_or(0);
    Ok(NativeCapture {
        target: target.kind().to_string(),
        device: device.to_string(),
        method: method.to_string(),
        output_path: out.display().to_string(),
        byte_count,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

/// True when `bytes` start with the PNG signature.
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// `value[key]` as a string, or "".
pub(crate) fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::command::fake::{tools, FakeRunner};
    use super::*;

    const SIMCTL: &str = r#"{"devices":{"com.apple.CoreSimulator.SimRuntime.iOS-27-2":[
        {"udid":"88683786-C106-4AF8-8456-76B854769612","state":"Booted","name":"falcon-capture-test","isAvailable":true},
        {"udid":"F743C9D5-9B65-4A75-B5BB-4BF25C388F4C","state":"Shutdown","name":"iPhone 18 Pro","isAvailable":true}]}}"#;
    const ADB: &str = "List of devices attached\nemulator-5554\tdevice\nR58M123ABC\tdevice\n0123456789\tunauthorized\n\n";

    #[test]
    fn names_flutter_gives_desktop_and_web_devices_are_classified() {
        assert_eq!(classify("macos", None, None), NativeTarget::MacOs);
        for (id, kind) in [
            ("windows", "windows"),
            ("linux", "linux"),
            ("chrome", "web"),
            ("web-server", "web"),
            ("flutter-tester", "flutter-tester"),
        ] {
            let target = classify(id, None, None);
            assert_eq!(target.kind(), kind, "{id}");
            assert!(unsupported_error(&target)
                .unwrap()
                .contains("not supported"));
        }
    }

    #[test]
    fn simulators_and_android_devices_come_from_the_device_lists() {
        let booted = classify(
            "88683786-C106-4AF8-8456-76B854769612",
            Some(SIMCTL),
            Some(ADB),
        );
        assert_eq!(
            booted,
            NativeTarget::IosSimulator {
                udid: "88683786-C106-4AF8-8456-76B854769612".into(),
                name: "falcon-capture-test".into(),
                booted: true,
            }
        );
        let shutdown = classify("F743C9D5-9B65-4A75-B5BB-4BF25C388F4C", Some(SIMCTL), None);
        assert!(matches!(
            shutdown,
            NativeTarget::IosSimulator { booted: false, .. }
        ));
        assert_eq!(
            classify("emulator-5554", Some(SIMCTL), Some(ADB)).kind(),
            "android-emulator"
        );
        assert_eq!(
            classify("R58M123ABC", None, Some(ADB)).kind(),
            "android-device"
        );
        let unauthorized = classify("0123456789", None, Some(ADB));
        assert!(unsupported_error(&unauthorized)
            .unwrap()
            .contains("unauthorized"));
    }

    #[test]
    fn physical_iphones_and_unknown_ids_are_refused_without_guessing() {
        let phone = classify("00008030-001A2B3C4D5E6F70", Some(SIMCTL), Some(ADB));
        assert_eq!(phone.kind(), "ios-device");
        let unknown = classify("pixel-9", Some(SIMCTL), Some(ADB));
        assert_eq!(unknown.kind(), "unknown");
        let err = unsupported_error(&unknown).unwrap();
        assert!(
            err.contains("adb devices") && err.contains("simulator"),
            "{err}"
        );
        let no_tools = classify("pixel-9", None, None);
        assert!(unsupported_error(&no_tools)
            .unwrap()
            .contains("neither adb nor xcrun"));
    }

    #[test]
    fn detect_target_skips_probes_for_known_names() {
        let runner = FakeRunner::new();
        assert_eq!(
            detect_target("macos", &runner, &tools()),
            NativeTarget::MacOs
        );
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn detect_target_asks_adb_for_serials() {
        let runner = FakeRunner::new().on("adb devices", 0, ADB.as_bytes(), "");
        assert_eq!(
            detect_target("emulator-5554", &runner, &tools()).kind(),
            "android-emulator"
        );
        // A serial that is not a UUID never asks simctl.
        assert!(runner.calls().iter().all(|c| !c.contains("simctl")));
    }

    #[test]
    fn detect_target_reports_missing_adb() {
        let runner = FakeRunner::new().fail("adb devices", "`adb` was not found");
        let target = detect_target("emulator-5554", &runner, &tools());
        assert!(unsupported_error(&target).unwrap().contains("neither adb"));
    }

    #[test]
    fn capture_refuses_unsupported_targets_and_shutdown_simulators() {
        let runner = FakeRunner::new();
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("x.png");
        let err = capture(
            &classify("chrome", None, None),
            "chrome",
            dir.path(),
            &out,
            &runner,
            &tools(),
        )
        .unwrap_err();
        assert!(err.contains("not supported for web"), "{err}");
        let sim = NativeTarget::IosSimulator {
            udid: "U".into(),
            name: "iPhone".into(),
            booted: false,
        };
        let err = capture(&sim, "U", dir.path(), &out, &runner, &tools()).unwrap_err();
        assert!(err.contains("not booted"), "{err}");
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn uuid_shapes() {
        assert!(is_uuid("88683786-C106-4AF8-8456-76B854769612"));
        assert!(!is_uuid("emulator-5554"));
        assert!(is_apple_device_udid("00008030-001A2B3C4D5E6F70"));
        assert!(is_apple_device_udid(&"a".repeat(40)));
        assert!(!is_apple_device_udid(
            "88683786-C106-4AF8-8456-76B854769612"
        ));
    }
}

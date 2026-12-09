//! Android device access through `adb`.

use std::path::Path;
use std::time::Duration;

use super::command::{Runner, Tools};
use super::{CAPTURE_TIMEOUT, PROBE_TIMEOUT};

const SHELL_TIMEOUT: Duration = Duration::from_secs(15);

fn adb_missing(err: String) -> String {
    if err.contains("not found") {
        format!(
            "{err}: install the Android SDK platform-tools, or set ANDROID_HOME to the SDK \
             that contains platform-tools/adb"
        )
    } else {
        err
    }
}

/// `adb devices`.
pub fn list_devices(runner: &dyn Runner, tools: &Tools) -> Result<String, String> {
    let out = runner
        .run(&tools.adb, &["devices"], PROBE_TIMEOUT)
        .map_err(adb_missing)?;
    if !out.success() {
        return Err(format!("`adb devices` failed: {}", out.message()));
    }
    Ok(out.stdout_text())
}

/// The state (`device`, `offline`, `unauthorized`, ...) `adb devices` lists
/// for `serial`, if it lists it.
pub fn device_state(adb_devices: &str, serial: &str) -> Option<String> {
    adb_devices
        .lines()
        .filter(|l| !l.starts_with("List of devices") && !l.starts_with('*'))
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            Some((parts.next()?, parts.next()?))
        })
        .find(|(s, _)| *s == serial)
        .map(|(_, state)| state.to_string())
}

/// Run `adb -s <serial> <args>`.
pub(crate) fn adb(
    serial: &str,
    args: &[&str],
    timeout: Duration,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<super::CmdOutput, String> {
    let mut full = vec!["-s", serial];
    full.extend_from_slice(args);
    runner.run(&tools.adb, &full, timeout).map_err(adb_missing)
}

/// `adb -s <serial> exec-out screencap -p`, written to `out`.
pub fn screencap(
    serial: &str,
    out: &Path,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<(), String> {
    let result = adb(
        serial,
        &["exec-out", "screencap", "-p"],
        CAPTURE_TIMEOUT,
        runner,
        tools,
    )?;
    if !result.success() {
        return Err(format!(
            "`adb -s {serial} exec-out screencap -p` failed: {}",
            result.message()
        ));
    }
    if !super::is_png(&result.stdout) {
        let detail = result.message();
        return Err(format!(
            "`adb exec-out screencap -p` did not return a PNG{}",
            if detail.is_empty() {
                String::new()
            } else {
                format!(": {}", detail.chars().take(300).collect::<String>())
            }
        ));
    }
    std::fs::write(out, &result.stdout)
        .map_err(|e| format!("Could not write {}: {e}", out.display()))
}

/// The device's API level (`ro.build.version.sdk`).
pub fn sdk_level(serial: &str, runner: &dyn Runner, tools: &Tools) -> Result<u32, String> {
    let out = adb(
        serial,
        &["shell", "getprop", "ro.build.version.sdk"],
        SHELL_TIMEOUT,
        runner,
        tools,
    )?;
    out.stdout_text()
        .trim()
        .parse()
        .map_err(|_| format!("Could not read the Android API level: {}", out.message()))
}

/// Whether `package` is installed (`pm path` prints `package:/data/...`).
pub fn is_installed(serial: &str, package: &str, runner: &dyn Runner, tools: &Tools) -> bool {
    adb(
        serial,
        &["shell", "pm", "path", package],
        SHELL_TIMEOUT,
        runner,
        tools,
    )
    .map(|o| o.success() && o.stdout_text().contains("package:"))
    .unwrap_or(false)
}

/// Why `pm grant` failed, or `None` when it worked. `pm` exits non-zero on
/// failure on current Android, but older releases print the exception and
/// exit 0, so the text is checked too.
pub fn grant_failure(out: &super::CmdOutput) -> Option<String> {
    let text = format!("{}\n{}", out.stdout_text(), out.stderr);
    let failed = !out.success() || text.contains("Exception") || text.contains("Error:");
    if !failed {
        return None;
    }
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| l.contains("Exception:") || l.starts_with("Error"))
        .or_else(|| text.lines().map(str::trim).find(|l| !l.is_empty()))
        .unwrap_or("pm grant failed");
    Some(line.to_string())
}

/// True when `pm grant` failed because the manifest does not declare the
/// permission (`has not requested permission`).
pub fn not_declared(error: &str) -> bool {
    error.contains("has not requested permission")
}

/// `adb shell pm grant <package> <permission>`.
pub fn grant(
    serial: &str,
    package: &str,
    permission: &str,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<(), String> {
    let out = adb(
        serial,
        &["shell", "pm", "grant", package, permission],
        SHELL_TIMEOUT,
        runner,
        tools,
    )?;
    match grant_failure(&out) {
        None => Ok(()),
        Some(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::super::command::fake::{tools, FakeRunner};
    use super::*;

    #[test]
    fn device_state_reads_adb_devices() {
        let text = "* daemon started successfully\nList of devices attached\nemulator-5554\tdevice\n192.168.1.5:5555\toffline\n";
        assert_eq!(
            device_state(text, "emulator-5554").as_deref(),
            Some("device")
        );
        assert_eq!(
            device_state(text, "192.168.1.5:5555").as_deref(),
            Some("offline")
        );
        assert_eq!(device_state(text, "emulator-5556"), None);
    }

    #[test]
    fn screencap_writes_the_png_from_stdout() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("a.png");
        let png = b"\x89PNG\r\n\x1a\npixels";
        let runner = FakeRunner::new().on("-s emulator-5554 exec-out screencap -p", 0, png, "");
        screencap("emulator-5554", &out, &runner, &tools()).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), png);
    }

    #[test]
    fn screencap_errors_are_clear() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("a.png");
        let gone = FakeRunner::new().on(
            "screencap",
            1,
            b"",
            "error: device 'emulator-5554' not found",
        );
        let err = screencap("emulator-5554", &out, &gone, &tools()).unwrap_err();
        assert!(err.contains("not found"), "{err}");
        let garbage = FakeRunner::new().on("screencap", 0, b"", "");
        let err = screencap("emulator-5554", &out, &garbage, &tools()).unwrap_err();
        assert!(err.contains("did not return a PNG"), "{err}");
        let missing = FakeRunner::new().fail("screencap", "`adb` was not found");
        let err = screencap("emulator-5554", &out, &missing, &tools()).unwrap_err();
        assert!(err.contains("platform-tools"), "{err}");
        let slow = FakeRunner::new().fail("screencap", "`adb ...` did not finish within 20s");
        let err = screencap("emulator-5554", &out, &slow, &tools()).unwrap_err();
        assert!(err.contains("did not finish"), "{err}");
        assert!(!out.exists());
    }

    #[test]
    fn sdk_level_and_install_check() {
        let runner = FakeRunner::new()
            .on("getprop ro.build.version.sdk", 0, b"34\n", "")
            .on(
                "pm path com.example.app",
                0,
                b"package:/data/app/base.apk\n",
                "",
            )
            .on("pm path com.example.other", 1, b"", "");
        assert_eq!(sdk_level("e", &runner, &tools()).unwrap(), 34);
        assert!(is_installed("e", "com.example.app", &runner, &tools()));
        assert!(!is_installed("e", "com.example.other", &runner, &tools()));
    }

    #[test]
    fn grant_detects_failures_old_and_new() {
        let ok = FakeRunner::new().on("pm grant", 0, b"", "");
        grant("e", "com.x", "android.permission.CAMERA", &ok, &tools()).unwrap();

        let undeclared = FakeRunner::new().on(
            "pm grant",
            255,
            b"",
            "Exception occurred while executing 'grant':\njava.lang.SecurityException: Package com.x has not requested permission android.permission.CAMERA\n\tat com.android.server...",
        );
        let err = grant(
            "e",
            "com.x",
            "android.permission.CAMERA",
            &undeclared,
            &tools(),
        )
        .unwrap_err();
        assert!(not_declared(&err), "{err}");

        // Old releases print the exception and exit 0.
        let old = FakeRunner::new().on(
            "pm grant",
            0,
            b"Operation not allowed: java.lang.SecurityException: Permission android.permission.INTERNET is not a changeable permission type",
            "",
        );
        let err = grant("e", "com.x", "android.permission.INTERNET", &old, &tools()).unwrap_err();
        assert!(err.contains("not a changeable permission"), "{err}");
        assert_eq!(
            ok.calls()[0],
            "adb -s e shell pm grant com.x android.permission.CAMERA"
        );
    }
}

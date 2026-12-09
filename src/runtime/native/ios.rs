//! iOS simulator access through `xcrun simctl`.

use serde_json::Value;
use std::path::Path;
use std::time::Duration;

use super::command::{Runner, Tools};
use super::{str_of, NativeTarget, CAPTURE_TIMEOUT, PROBE_TIMEOUT};

const PRIVACY_TIMEOUT: Duration = Duration::from_secs(20);

fn xcrun_missing(err: String) -> String {
    if err.contains("not found") {
        format!("{err}: install Xcode and its command-line tools to use iOS simulators")
    } else {
        err
    }
}

/// `xcrun simctl list devices --json`.
pub fn list_devices(runner: &dyn Runner, tools: &Tools) -> Result<String, String> {
    let out = runner
        .run(
            &tools.xcrun,
            &["simctl", "list", "devices", "--json"],
            PROBE_TIMEOUT,
        )
        .map_err(xcrun_missing)?;
    if !out.success() {
        return Err(format!("`simctl list devices` failed: {}", out.message()));
    }
    Ok(out.stdout_text())
}

/// The simulator with this UDID in `simctl list devices --json` output.
pub fn find_simulator(json: &str, udid: &str) -> Option<NativeTarget> {
    let parsed: Value = serde_json::from_str(json).ok()?;
    parsed["devices"]
        .as_object()?
        .values()
        .filter_map(Value::as_array)
        .flatten()
        .find(|d| str_of(d, "udid").eq_ignore_ascii_case(udid))
        .map(|d| NativeTarget::IosSimulator {
            udid: str_of(d, "udid").to_string(),
            name: str_of(d, "name").to_string(),
            booted: str_of(d, "state") == "Booted",
        })
}

/// `xcrun simctl io <udid> screenshot --type=png <out>`.
pub fn screenshot(
    udid: &str,
    out: &Path,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<(), String> {
    let path = out.display().to_string();
    let result = runner
        .run(
            &tools.xcrun,
            &["simctl", "io", udid, "screenshot", "--type=png", &path],
            CAPTURE_TIMEOUT,
        )
        .map_err(xcrun_missing)?;
    if !result.success() {
        return Err(format!(
            "`simctl io {udid} screenshot` failed: {}",
            result.message()
        ));
    }
    let bytes = std::fs::read(out)
        .map_err(|_| "`simctl io screenshot` reported success but wrote no file".to_string())?;
    if !super::is_png(&bytes) {
        return Err("`simctl io screenshot` wrote a file that is not a PNG".to_string());
    }
    Ok(())
}

/// `xcrun simctl privacy <udid> grant <service> <bundle-id>`. Works before
/// the app is installed. Granting while the app runs terminates it, so
/// callers grant before launch.
pub fn grant(
    udid: &str,
    service: &str,
    bundle_id: &str,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<(), String> {
    let out = runner
        .run(
            &tools.xcrun,
            &["simctl", "privacy", udid, "grant", service, bundle_id],
            PRIVACY_TIMEOUT,
        )
        .map_err(xcrun_missing)?;
    if out.success() {
        Ok(())
    } else {
        Err(format!(
            "`simctl privacy grant {service}` failed: {}",
            out.message()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::super::command::fake::{tools, FakeRunner};
    use super::*;

    #[test]
    fn finds_simulators_case_insensitively() {
        let json = r#"{"devices":{"rt":[{"udid":"ABCDEF01-0000-0000-0000-000000000001","state":"Booted","name":"iPhone 17 Pro"}]}}"#;
        let sim = find_simulator(json, "abcdef01-0000-0000-0000-000000000001").unwrap();
        assert!(
            matches!(sim, NativeTarget::IosSimulator { booted: true, ref name, .. } if name == "iPhone 17 Pro")
        );
        assert!(find_simulator(json, "nope").is_none());
        assert!(find_simulator("not json", "x").is_none());
    }

    #[test]
    fn screenshot_runs_simctl_io_and_checks_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("s.png");
        // simctl "succeeds" without writing a file.
        let runner = FakeRunner::new().on("simctl io U screenshot --type=png", 0, b"", "");
        let err = screenshot("U", &out, &runner, &tools()).unwrap_err();
        assert!(err.contains("wrote no file"), "{err}");

        std::fs::write(&out, b"\x89PNG\r\n\x1a\nrest").unwrap();
        screenshot("U", &out, &runner, &tools()).unwrap();
        assert!(runner.calls()[0].ends_with(&format!("--type=png {}", out.display())));
    }

    #[test]
    fn screenshot_errors_carry_simctl_output() {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new().on("simctl io", 148, b"", "Invalid device: U");
        let err = screenshot("U", &dir.path().join("s.png"), &runner, &tools()).unwrap_err();
        assert!(err.contains("Invalid device"), "{err}");
        let runner = FakeRunner::new().fail("simctl io", "`xcrun` was not found");
        let err = screenshot("U", &dir.path().join("s.png"), &runner, &tools()).unwrap_err();
        assert!(err.contains("install Xcode"), "{err}");
    }

    #[test]
    fn grant_reports_simctl_errors() {
        let runner = FakeRunner::new().on("grant photos", 0, b"", "").on(
            "grant bogus",
            1,
            b"",
            "Failed to create TCC authorization record",
        );
        grant("U", "photos", "com.example.app", &runner, &tools()).unwrap();
        let err = grant("U", "bogus", "com.example.app", &runner, &tools()).unwrap_err();
        assert!(err.contains("TCC"), "{err}");
        assert_eq!(
            runner.calls()[0],
            "xcrun simctl privacy U grant photos com.example.app"
        );
    }
}

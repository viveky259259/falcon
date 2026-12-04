//! `run_app`'s `permissions` option: grant them on the device before the
//! app launches where the platform allows it, else right after.
//!
//! The iOS simulator can grant before the app is installed, and must,
//! because `simctl privacy` terminates a running app. Android can only grant
//! to an installed package, so a first install is granted right after
//! launch. A failed grant never fails `run_app`; it is reported.

use serde_json::{json, Value};
use std::path::Path;

use crate::runtime::native::permissions::{self, PermissionResult, Phase};
use crate::runtime::native::{detect_target, NativeTarget, Runner, Tools};

/// Grants made before launch, to finish after launch.
pub struct Pending {
    target: NativeTarget,
    device: String,
    results: Vec<PermissionResult>,
}

/// Grant what can be granted before `flutter run` starts. `None` when there
/// is nothing to do yet (no permissions, or no device named).
pub fn before_launch(
    project: &Path,
    device: Option<&str>,
    names: &[String],
    runner: &dyn Runner,
    tools: &Tools,
) -> Option<Pending> {
    let device = device?.trim();
    if names.is_empty() || device.is_empty() {
        return None;
    }
    let target = detect_target(device, runner, tools);
    let results = permissions::grant(&target, project, names, Phase::BeforeLaunch, runner, tools);
    Some(Pending {
        target,
        device: device.to_string(),
        results,
    })
}

/// Finish granting once the app runs on `device_id` and build the report
/// for the `run_app` result. `None` when no permissions were asked for.
pub fn after_launch(
    project: &Path,
    device_id: Option<&str>,
    names: &[String],
    pending: Option<Pending>,
    runner: &dyn Runner,
    tools: &Tools,
) -> Option<Value> {
    if names.is_empty() {
        return None;
    }
    let (target, device, mut results) = match pending {
        Some(p) => (Some(p.target), Some(p.device), p.results),
        None => (None, device_id.map(str::to_string), Vec::new()),
    };
    let retry: Vec<String> = names
        .iter()
        .filter(|n| {
            results
                .iter()
                .find(|r| &r.permission == *n)
                .is_none_or(|r| r.status == "pending")
        })
        .cloned()
        .collect();
    let target = match (target, &device) {
        (Some(t), _) => Some(t),
        (None, Some(d)) if !retry.is_empty() => Some(detect_target(d, runner, tools)),
        _ => None,
    };
    if !retry.is_empty() {
        let fresh = match &target {
            Some(t) => permissions::grant(t, project, &retry, Phase::AfterLaunch, runner, tools),
            None => retry
                .iter()
                .map(|n| failed(n, "flutter run did not report which device it used"))
                .collect(),
        };
        results.retain(|r| !retry.contains(&r.permission));
        results.extend(fresh);
        results.sort_by_key(|r| names.iter().position(|n| *n == r.permission));
    }
    let late = results
        .iter()
        .any(|r| r.status == "granted" && r.when.as_deref() == Some("after_launch"));
    let mut report = json!({
        "device": device,
        "target": target.as_ref().map(|t| t.kind().to_string()),
        "app_id": target.as_ref().and_then(|t| permissions::app_id_for(t, project)),
        "results": results,
    });
    if late {
        report["note"] = json!(
            "Some permissions were granted after the app started (it was not installed yet). \
             If it asked at startup, that prompt may still be on screen: stop_app and run_app \
             again to start with them granted."
        );
    }
    Some(report)
}

fn failed(name: &str, error: &str) -> PermissionResult {
    PermissionResult {
        permission: name.to_string(),
        status: "failed".into(),
        when: None,
        platform: Vec::new(),
        error: Some(error.to_string()),
        note: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::native::command::fake::{tools, FakeRunner};

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("android/app")).unwrap();
        std::fs::write(
            dir.path().join("android/app/build.gradle"),
            "defaultConfig {\n applicationId \"com.example.cam\"\n}",
        )
        .unwrap();
        dir
    }

    #[test]
    fn nothing_requested_means_no_report() {
        let runner = FakeRunner::new();
        assert!(before_launch(
            Path::new("."),
            Some("emulator-5554"),
            &[],
            &runner,
            &tools()
        )
        .is_none());
        assert!(after_launch(Path::new("."), None, &[], None, &runner, &tools()).is_none());
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn android_first_install_is_granted_after_launch() {
        let dir = project();
        let not_installed = FakeRunner::new()
            .on(
                "adb devices",
                0,
                b"List of devices attached\nemulator-5554\tdevice\n",
                "",
            )
            .on("pm path", 1, b"", "");
        let wanted = names(&["camera"]);
        let pending = before_launch(
            dir.path(),
            Some("emulator-5554"),
            &wanted,
            &not_installed,
            &tools(),
        );
        assert_eq!(pending.as_ref().unwrap().results[0].status, "pending");

        let installed = FakeRunner::new()
            .on("pm path", 0, b"package:/data/app/base.apk", "")
            .on("getprop", 0, b"34", "")
            .on("pm grant", 0, b"", "");
        let report = after_launch(
            dir.path(),
            Some("emulator-5554"),
            &wanted,
            pending,
            &installed,
            &tools(),
        )
        .unwrap();
        assert_eq!(report["results"][0]["status"], "granted");
        assert_eq!(report["results"][0]["when"], "after_launch");
        assert_eq!(report["app_id"], "com.example.cam");
        assert_eq!(report["target"], "android-emulator");
        assert!(report["note"].as_str().unwrap().contains("stop_app"));
    }

    #[test]
    fn without_a_device_grants_wait_for_the_launched_device() {
        let dir = project();
        let runner = FakeRunner::new()
            .on(
                "adb devices",
                0,
                b"List of devices attached\nemulator-5554\tdevice\n",
                "",
            )
            .on("pm path", 0, b"package:/x", "")
            .on("getprop", 0, b"34", "")
            .on("pm grant", 0, b"", "");
        let wanted = names(&["camera", "microphone"]);
        assert!(before_launch(dir.path(), None, &wanted, &runner, &tools()).is_none());
        let report = after_launch(
            dir.path(),
            Some("emulator-5554"),
            &wanted,
            None,
            &runner,
            &tools(),
        )
        .unwrap();
        assert_eq!(report["results"].as_array().unwrap().len(), 2);
        assert_eq!(report["results"][1]["permission"], "microphone");

        let unknown = after_launch(dir.path(), None, &wanted, None, &runner, &tools()).unwrap();
        assert!(unknown["results"][0]["error"]
            .as_str()
            .unwrap()
            .contains("did not report"));
    }
}

//! Granting app permissions on a device so system prompts don't block a run.
//!
//! Friendly names map to each platform's own names:
//!
//! | name          | Android (`pm grant`)                                   | iOS simulator (`simctl privacy`) |
//! |---------------|--------------------------------------------------------|----------------------------------|
//! | camera        | CAMERA                                                 | camera (*)                       |
//! | photos        | API 33+: READ_MEDIA_IMAGES, READ_MEDIA_VIDEO; else READ_EXTERNAL_STORAGE | photos             |
//! | location      | ACCESS_FINE_LOCATION, ACCESS_COARSE_LOCATION           | location (when in use)           |
//! | microphone    | RECORD_AUDIO                                           | microphone                       |
//! | notifications | API 33+: POST_NOTIFICATIONS; below 33 nothing to grant | not available                    |
//! | contacts      | READ_CONTACTS, WRITE_CONTACTS                          | contacts                         |
//!
//! Sources: `pm grant` grants any permission the manifest declares on API 23+
//! (developer.android.com/tools/adb, "Call package manager"); READ_MEDIA_*
//! replaced READ_EXTERNAL_STORAGE for media in API 33
//! (developer.android.com/about/versions/13/behavior-changes-13); and
//! POST_NOTIFICATIONS is a runtime permission from API 33
//! (developer.android.com/develop/ui/views/notifications/notification-permission).
//! iOS services are from `xcrun simctl help privacy` (Xcode 27.2): calendar,
//! contacts-limited, contacts, location, location-always, photos-add, photos,
//! media-library, microphone, motion, reminders, siri. (*) `camera` is not in
//! that list but simctl 27.2 accepts it; `notifications` is rejected
//! ("Failed to create TCC authorization record").
//!
//! For a list of Android permissions, the friendly permission counts as
//! granted when every one the manifest declares was granted; ones the app
//! does not declare are skipped.

use serde::Serialize;
use std::path::Path;

use super::command::{Runner, Tools};
use super::{android, app_id, ios, NativeTarget};

/// The friendly permission names `run_app` accepts.
pub const PERMISSIONS: &[&str] = &[
    "camera",
    "photos",
    "location",
    "microphone",
    "notifications",
    "contacts",
];

/// Lower-case, de-duplicate and check the names. Unknown names are an error.
pub fn validate(names: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let name = name.trim().to_ascii_lowercase();
        if !PERMISSIONS.contains(&name.as_str()) {
            return Err(format!(
                "Unknown permission `{name}`: use any of {}",
                PERMISSIONS.join(", ")
            ));
        }
        if !out.contains(&name) {
            out.push(name);
        }
    }
    Ok(out)
}

/// The Android permissions for `name` on API level `sdk`. Empty when the
/// platform has nothing to grant (notifications below API 33).
pub fn android_permissions(name: &str, sdk: u32) -> Vec<&'static str> {
    match name {
        "camera" => vec!["android.permission.CAMERA"],
        "photos" if sdk >= 33 => vec![
            "android.permission.READ_MEDIA_IMAGES",
            "android.permission.READ_MEDIA_VIDEO",
        ],
        "photos" => vec!["android.permission.READ_EXTERNAL_STORAGE"],
        "location" => vec![
            "android.permission.ACCESS_FINE_LOCATION",
            "android.permission.ACCESS_COARSE_LOCATION",
        ],
        "microphone" => vec!["android.permission.RECORD_AUDIO"],
        "notifications" if sdk >= 33 => vec!["android.permission.POST_NOTIFICATIONS"],
        "contacts" => vec![
            "android.permission.READ_CONTACTS",
            "android.permission.WRITE_CONTACTS",
        ],
        _ => vec![],
    }
}

/// The `simctl privacy` service for `name`, or why there is none.
pub fn ios_service(name: &str) -> Result<&'static str, &'static str> {
    match name {
        "camera" => Ok("camera"),
        "photos" => Ok("photos"),
        "location" => Ok("location"),
        "microphone" => Ok("microphone"),
        "contacts" => Ok("contacts"),
        "notifications" => Err(
            "the iOS simulator cannot pre-grant notifications (`simctl privacy` has no such \
             service); the app's prompt will appear",
        ),
        _ => Err("unknown permission"),
    }
}

/// When a grant is attempted relative to the app's launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    BeforeLaunch,
    AfterLaunch,
}

impl Phase {
    fn label(self) -> &'static str {
        match self {
            Phase::BeforeLaunch => "before_launch",
            Phase::AfterLaunch => "after_launch",
        }
    }
}

/// One platform permission and what happened to it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PlatformGrant {
    pub name: String,
    pub granted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One friendly permission and the outcome.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PermissionResult {
    pub permission: String,
    /// `granted`, `not_needed`, `failed`, or `pending` (Android, app not
    /// installed yet: retried after launch).
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub platform: Vec<PlatformGrant>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl PermissionResult {
    fn new(permission: &str, status: &str, when: Option<Phase>, error: Option<String>) -> Self {
        PermissionResult {
            permission: permission.to_string(),
            status: status.to_string(),
            when: when.map(|p| p.label().to_string()),
            platform: Vec::new(),
            error,
            note: None,
        }
    }
}

/// Every requested permission failed for the same reason.
fn all_failed(names: &[String], error: &str) -> Vec<PermissionResult> {
    names
        .iter()
        .map(|n| PermissionResult::new(n, "failed", None, Some(error.to_string())))
        .collect()
}

/// Grant `names` to the project's app on `target`. Never fails: every
/// problem is reported in the results.
pub fn grant(
    target: &NativeTarget,
    project: &Path,
    names: &[String],
    phase: Phase,
    runner: &dyn Runner,
    tools: &Tools,
) -> Vec<PermissionResult> {
    match target {
        NativeTarget::AndroidEmulator { serial } | NativeTarget::AndroidDevice { serial } => {
            match app_id::android_package(project) {
                Ok(package) => grant_android(serial, &package, names, phase, runner, tools),
                Err(e) => all_failed(names, &e),
            }
        }
        NativeTarget::IosSimulator { udid, .. } => {
            if phase == Phase::AfterLaunch {
                return all_failed(
                    names,
                    "`simctl privacy` terminates a running app, so Falcon grants iOS permissions \
                     only before launch: stop_app, then run_app again with `device` set",
                );
            }
            match app_id::ios_bundle_id(project) {
                Ok(bundle) => grant_ios(udid, &bundle, names, runner, tools),
                Err(e) => all_failed(names, &e),
            }
        }
        NativeTarget::MacOs => all_failed(
            names,
            "Falcon cannot pre-grant macOS desktop permissions (they need the user's approval in \
             System Settings)",
        ),
        NativeTarget::Unsupported { kind, reason } => all_failed(
            names,
            &format!("permissions cannot be granted on {kind}: {reason}"),
        ),
    }
}

/// The app id Falcon grants to on `target`, for the report.
pub fn app_id_for(target: &NativeTarget, project: &Path) -> Option<String> {
    match target {
        NativeTarget::AndroidEmulator { .. } | NativeTarget::AndroidDevice { .. } => {
            app_id::android_package(project).ok()
        }
        NativeTarget::IosSimulator { .. } => app_id::ios_bundle_id(project).ok(),
        _ => None,
    }
}

fn grant_ios(
    udid: &str,
    bundle: &str,
    names: &[String],
    runner: &dyn Runner,
    tools: &Tools,
) -> Vec<PermissionResult> {
    names
        .iter()
        .map(|name| {
            let phase = Some(Phase::BeforeLaunch);
            let service = match ios_service(name) {
                Ok(s) => s,
                Err(why) => return PermissionResult::new(name, "failed", phase, Some(why.into())),
            };
            let outcome = ios::grant(udid, service, bundle, runner, tools);
            let mut result = PermissionResult::new(
                name,
                if outcome.is_ok() { "granted" } else { "failed" },
                phase,
                outcome.as_ref().err().cloned(),
            );
            result.platform.push(PlatformGrant {
                name: service.to_string(),
                granted: outcome.is_ok(),
                error: outcome.err(),
            });
            result
        })
        .collect()
}

fn grant_android(
    serial: &str,
    package: &str,
    names: &[String],
    phase: Phase,
    runner: &dyn Runner,
    tools: &Tools,
) -> Vec<PermissionResult> {
    if !android::is_installed(serial, package, runner, tools) {
        return names
            .iter()
            .map(|n| {
                let (status, error) = match phase {
                    Phase::BeforeLaunch => ("pending", None),
                    Phase::AfterLaunch => (
                        "failed",
                        Some(format!("{package} is not installed on {serial}")),
                    ),
                };
                PermissionResult::new(n, status, Some(phase), error)
            })
            .collect();
    }
    let sdk = match android::sdk_level(serial, runner, tools) {
        Ok(sdk) => sdk,
        Err(e) => return all_failed(names, &e),
    };
    names
        .iter()
        .map(|name| android_one(serial, package, name, sdk, phase, runner, tools))
        .collect()
}

fn android_one(
    serial: &str,
    package: &str,
    name: &str,
    sdk: u32,
    phase: Phase,
    runner: &dyn Runner,
    tools: &Tools,
) -> PermissionResult {
    let wanted = android_permissions(name, sdk);
    if wanted.is_empty() {
        let mut r = PermissionResult::new(name, "not_needed", Some(phase), None);
        r.note = Some(format!(
            "Android API {sdk} has no runtime permission for {name}; nothing to grant"
        ));
        return r;
    }
    let platform: Vec<PlatformGrant> = wanted
        .iter()
        .map(|perm| {
            let outcome = android::grant(serial, package, perm, runner, tools);
            PlatformGrant {
                name: perm.to_string(),
                granted: outcome.is_ok(),
                error: outcome.err(),
            }
        })
        .collect();
    let granted = platform.iter().filter(|p| p.granted).count();
    let undeclared = platform
        .iter()
        .filter(|p| p.error.as_deref().is_some_and(android::not_declared))
        .count();
    let (status, error) = if granted > 0 && granted + undeclared == platform.len() {
        ("granted", None)
    } else if undeclared == platform.len() {
        (
            "failed",
            Some(format!(
                "the app's AndroidManifest.xml does not declare {}",
                wanted.join(" or ")
            )),
        )
    } else {
        let first = platform.iter().find_map(|p| p.error.clone());
        ("failed", first)
    };
    let mut result = PermissionResult::new(name, status, Some(phase), error);
    result.platform = platform;
    result
}

#[cfg(test)]
mod tests {
    use super::super::command::fake::{tools, FakeRunner};
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn android_project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("android/app")).unwrap();
        std::fs::write(
            dir.path().join("android/app/build.gradle.kts"),
            "android { defaultConfig {\n applicationId = \"com.example.cam\"\n } }",
        )
        .unwrap();
        dir
    }

    fn ios_project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("ios/Runner.xcodeproj")).unwrap();
        std::fs::write(
            dir.path().join("ios/Runner.xcodeproj/project.pbxproj"),
            "PRODUCT_BUNDLE_IDENTIFIER = com.example.cam;\n",
        )
        .unwrap();
        dir
    }

    fn emulator() -> NativeTarget {
        NativeTarget::AndroidEmulator {
            serial: "emulator-5554".into(),
        }
    }

    #[test]
    fn validate_normalises_and_rejects_unknown_names() {
        assert_eq!(
            validate(&names(&["Camera", "photos", "camera"])).unwrap(),
            names(&["camera", "photos"])
        );
        let err = validate(&names(&["bluetooth"])).unwrap_err();
        assert!(
            err.contains("bluetooth") && err.contains("microphone"),
            "{err}"
        );
    }

    #[test]
    fn android_names_depend_on_the_api_level() {
        assert_eq!(
            android_permissions("photos", 34),
            vec![
                "android.permission.READ_MEDIA_IMAGES",
                "android.permission.READ_MEDIA_VIDEO"
            ]
        );
        assert_eq!(
            android_permissions("photos", 32),
            vec!["android.permission.READ_EXTERNAL_STORAGE"]
        );
        assert_eq!(
            android_permissions("notifications", 33),
            vec!["android.permission.POST_NOTIFICATIONS"]
        );
        assert!(android_permissions("notifications", 32).is_empty());
        for name in PERMISSIONS {
            if *name != "notifications" {
                assert!(!android_permissions(name, 30).is_empty(), "{name}");
            }
        }
    }

    #[test]
    fn ios_services_match_simctl() {
        assert_eq!(ios_service("photos"), Ok("photos"));
        assert_eq!(ios_service("location"), Ok("location"));
        assert!(ios_service("notifications")
            .unwrap_err()
            .contains("cannot pre-grant"));
    }

    #[test]
    fn android_grants_after_install_and_reports_each_permission() {
        let project = android_project();
        let runner = FakeRunner::new()
            .on("pm path com.example.cam", 0, b"package:/data/app/x/base.apk", "")
            .on("getprop ro.build.version.sdk", 0, b"34", "")
            .on("pm grant com.example.cam android.permission.CAMERA", 0, b"", "")
            .on("READ_MEDIA_IMAGES", 0, b"", "")
            .on(
                "READ_MEDIA_VIDEO",
                255,
                b"",
                "java.lang.SecurityException: Package com.example.cam has not requested permission android.permission.READ_MEDIA_VIDEO",
            )
            .on(
                "RECORD_AUDIO",
                255,
                b"",
                "java.lang.SecurityException: Package com.example.cam has not requested permission android.permission.RECORD_AUDIO",
            );
        let results = grant(
            &emulator(),
            project.path(),
            &names(&["camera", "photos", "microphone"]),
            Phase::BeforeLaunch,
            &runner,
            &tools(),
        );
        assert_eq!(results[0].status, "granted");
        assert_eq!(results[0].when.as_deref(), Some("before_launch"));
        // Images granted, video not declared: still granted.
        assert_eq!(results[1].status, "granted");
        assert_eq!(results[1].platform.len(), 2);
        assert!(!results[1].platform[1].granted);
        assert_eq!(results[2].status, "failed");
        assert!(results[2]
            .error
            .as_deref()
            .unwrap()
            .contains("does not declare"));
    }

    #[test]
    fn android_waits_for_install_then_reports_failure_after_launch() {
        let project = android_project();
        let runner = FakeRunner::new().on("pm path", 1, b"", "");
        let before = grant(
            &emulator(),
            project.path(),
            &names(&["camera"]),
            Phase::BeforeLaunch,
            &runner,
            &tools(),
        );
        assert_eq!(before[0].status, "pending");
        let after = grant(
            &emulator(),
            project.path(),
            &names(&["camera"]),
            Phase::AfterLaunch,
            &runner,
            &tools(),
        );
        assert_eq!(after[0].status, "failed");
        assert!(after[0].error.as_deref().unwrap().contains("not installed"));
    }

    #[test]
    fn android_notifications_below_33_need_nothing() {
        let project = android_project();
        let runner = FakeRunner::new()
            .on("pm path", 0, b"package:/x", "")
            .on("getprop", 0, b"31", "");
        let r = grant(
            &emulator(),
            project.path(),
            &names(&["notifications"]),
            Phase::AfterLaunch,
            &runner,
            &tools(),
        );
        assert_eq!(r[0].status, "not_needed");
        assert!(runner.calls().iter().all(|c| !c.contains("pm grant")));
    }

    #[test]
    fn ios_grants_before_launch_only() {
        let project = ios_project();
        let sim = NativeTarget::IosSimulator {
            udid: "U".into(),
            name: "falcon".into(),
            booted: true,
        };
        let runner = FakeRunner::new().on("simctl privacy U grant", 0, b"", "");
        let r = grant(
            &sim,
            project.path(),
            &names(&["photos", "notifications"]),
            Phase::BeforeLaunch,
            &runner,
            &tools(),
        );
        assert_eq!(r[0].status, "granted");
        assert_eq!(r[0].platform[0].name, "photos");
        assert_eq!(r[1].status, "failed");
        assert_eq!(
            runner.calls(),
            vec!["xcrun simctl privacy U grant photos com.example.cam"]
        );

        let after = grant(
            &sim,
            project.path(),
            &names(&["photos"]),
            Phase::AfterLaunch,
            &runner,
            &tools(),
        );
        assert!(after[0].error.as_deref().unwrap().contains("before launch"));
        assert_eq!(runner.calls().len(), 1);
    }

    #[test]
    fn unsupported_targets_and_missing_ids_fail_every_permission() {
        let web = super::super::classify("chrome", None, None);
        let r = grant(
            &web,
            Path::new("."),
            &names(&["camera"]),
            Phase::BeforeLaunch,
            &FakeRunner::new(),
            &tools(),
        );
        assert_eq!(r[0].status, "failed");
        assert!(r[0].error.as_deref().unwrap().contains("web"));
        let empty = tempfile::tempdir().unwrap();
        let r = grant(
            &emulator(),
            empty.path(),
            &names(&["camera"]),
            Phase::BeforeLaunch,
            &FakeRunner::new(),
            &tools(),
        );
        assert!(r[0].error.as_deref().unwrap().contains("applicationId"));
    }
}

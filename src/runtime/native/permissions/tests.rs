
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


use super::*;
use crate::doctor::checks::CheckContext;
use crate::doctor::exec::FakeRunner;
use crate::doctor::host::{Arch, HostInfo};
use crate::doctor::types::{FixKind, Status, Step};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn host(os: &str) -> HostInfo {
    HostInfo {
        os: os.into(),
        arch: "arm64".into(),
        home: Some(PathBuf::from("/Users/ada")),
        shell_rc: None,
        package_managers: vec![],
    }
}

fn ctx(root: &Path, runner: FakeRunner, os: &str) -> CheckContext {
    CheckContext {
        root: root.to_path_buf(),
        host: host(os),
        arch: Arch::Arm64,
        manifest: None,
        runner: Box::new(runner),
    }
}

fn android_project() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("android/app")).unwrap();
    fs::write(
        dir.path().join("android/app/build.gradle"),
        "android {\n    compileSdkVersion 34\n}\n",
    )
    .unwrap();
    dir
}

#[test]
fn skipped_without_an_android_directory() {
    let dir = TempDir::new().unwrap();
    let r = AndroidCheck.probe(&ctx(dir.path(), FakeRunner::default(), "macos"));
    assert!(matches!(r.status, Status::Skipped { .. }));
}

#[test]
fn sdk_root_prefers_android_home_env() {
    let got = sdk_root(&host("macos"), |k| {
        (k == "ANDROID_HOME").then(|| "/opt/android".to_string())
    });
    assert_eq!(got, Some(PathBuf::from("/opt/android")));
}

#[test]
fn sdk_root_falls_back_to_the_platform_default() {
    assert_eq!(
        sdk_root(&host("macos"), |_| None),
        Some(PathBuf::from("/Users/ada/Library/Android/sdk"))
    );
    assert_eq!(
        sdk_root(&host("linux"), |_| None),
        Some(PathBuf::from("/Users/ada/Android/Sdk"))
    );
}

#[test]
fn compile_sdk_version_reads_groovy_gradle() {
    let dir = android_project();
    assert_eq!(compile_sdk_version(dir.path()), Some(34));
}

#[test]
fn compile_sdk_version_reads_kotlin_dsl() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("android/app")).unwrap();
    fs::write(
        dir.path().join("android/app/build.gradle.kts"),
        "android {\n    compileSdk = 35\n}\n",
    )
    .unwrap();
    assert_eq!(compile_sdk_version(dir.path()), Some(35));
}

#[test]
fn indirect_compile_sdk_returns_none_rather_than_guessing_wrong() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("android/app")).unwrap();
    fs::write(
        dir.path().join("android/app/build.gradle"),
        "android {\n    compileSdkVersion flutter.compileSdkVersion\n}\n",
    )
    .unwrap();
    assert_eq!(compile_sdk_version(dir.path()), None);
}

#[test]
fn missing_sdk_is_an_assisted_fix() {
    let dir = android_project();
    let mut runner = FakeRunner::default();
    runner.fail_on("sdkmanager --version");
    let r = AndroidCheck.probe(&ctx(dir.path(), runner, "macos"));
    assert_eq!(r.status, Status::Missing);
    assert_eq!(r.fix.unwrap().kind, FixKind::Assisted);
}

#[test]
fn the_plan_installs_the_tools_hands_off_licences_then_installs_packages() {
    let dir = android_project();
    let mut runner = FakeRunner::default();
    runner.fail_on("sdkmanager --version");
    let c = ctx(dir.path(), runner, "macos");
    let plan = AndroidCheck.plan(&c, &HashMap::new()).unwrap();
    let ids: Vec<_> = plan.steps.iter().map(|s| s.id().to_string()).collect();
    assert_eq!(
        ids,
        vec![
            "download-cmdline-tools",
            "extract-cmdline-tools",
            "prepare-sdk-root",
            "install-cmdline-tools",
            "licenses",
            "sdk-packages",
        ]
    );
    assert!(
        matches!(plan.steps[4], Step::Handoff { .. }),
        "licences must be a handoff, never automated"
    );
    assert!(
        matches!(plan.steps[5], Step::Run { .. }),
        "sdk-packages must come after the licence handoff, so the \
             executor stops for licences before it can hang on the \
             interactive accept prompt"
    );
}

#[test]
fn the_licence_handoff_names_the_exact_command_and_precedes_sdk_packages() {
    let dir = android_project();
    let mut runner = FakeRunner::default();
    runner.fail_on("sdkmanager --version");
    let c = ctx(dir.path(), runner, "macos");
    let plan = AndroidCheck.plan(&c, &HashMap::new()).unwrap();
    match &plan.steps[4] {
        Step::Handoff {
            command, reason, ..
        } => {
            assert_eq!(command, "flutter doctor --android-licenses");
            assert!(
                reason.to_lowercase().contains("licence")
                    || reason.to_lowercase().contains("license")
            );
        }
        other => panic!("expected a handoff, got {:?}", other),
    }
}

#[test]
fn the_plan_targets_the_projects_compile_sdk_version() {
    let dir = android_project();
    let mut runner = FakeRunner::default();
    runner.fail_on("sdkmanager --version");
    let c = ctx(dir.path(), runner, "macos");
    let plan = AndroidCheck.plan(&c, &HashMap::new()).unwrap();
    match &plan.steps[5] {
        Step::Run { args, .. } => {
            assert!(
                args.iter().any(|a| a == "platforms;android-34"),
                "must use the project's compileSdkVersion: {:?}",
                args
            );
        }
        other => panic!("expected sdkmanager run, got {:?}", other),
    }
}

#[test]
fn the_sdkmanager_path_uses_the_cmdline_tools_latest_layout() {
    // `sdkmanager` derives the SDK root by walking up from its own `bin`
    // directory and requires `cmdline-tools/<channel>/bin/` — invoked
    // from `cmdline-tools/bin` directly it resolves the SDK root one
    // level too high and fails with "Could not determine SDK root".
    let dir = android_project();
    let mut runner = FakeRunner::default();
    runner.fail_on("sdkmanager --version");
    let c = ctx(dir.path(), runner, "macos");
    let plan = AndroidCheck.plan(&c, &HashMap::new()).unwrap();
    match &plan.steps[5] {
        Step::Run { program, .. } => {
            assert!(
                program
                    .replace('\\', "/")
                    .contains("cmdline-tools/latest/bin"),
                "sdkmanager must be invoked from the `latest` layout: {}",
                program
            );
        }
        other => panic!("expected sdkmanager run, got {:?}", other),
    }
}

#[test]
fn the_extracted_archive_is_moved_into_the_latest_layout_not_extracted_straight_into_it() {
    let dir = android_project();
    let mut runner = FakeRunner::default();
    runner.fail_on("sdkmanager --version");
    let c = ctx(dir.path(), runner, "macos");
    let plan = AndroidCheck.plan(&c, &HashMap::new()).unwrap();
    match &plan.steps[1] {
        Step::Extract { dest, .. } => assert!(
            !dest.ends_with("cmdline-tools"),
            "must not extract directly into the sdk root's cmdline-tools/: {}",
            dest.display()
        ),
        other => panic!("expected an extract step, got {:?}", other),
    }
    match &plan.steps[3] {
        Step::Run { program, args, .. } => {
            assert_eq!(program, "mv");
            assert!(
                args.last()
                    .map(|a| a.replace('\\', "/").ends_with("cmdline-tools/latest"))
                    == Some(true),
                "must move the extracted tools into cmdline-tools/latest: {:?}",
                args
            );
        }
        other => panic!("expected a move step, got {:?}", other),
    }
}

#[test]
fn the_plan_never_uses_sudo() {
    let dir = android_project();
    let mut runner = FakeRunner::default();
    runner.fail_on("sdkmanager --version");
    let c = ctx(dir.path(), runner, "macos");
    let plan = AndroidCheck.plan(&c, &HashMap::new()).unwrap();
    for step in &plan.steps {
        if let Step::Run { program, .. } = step {
            assert_ne!(program, "sudo");
        }
    }
}

#[test]
fn cmdline_tools_url_picks_the_host_specific_archive() {
    assert!(cmdline_tools_url("macos").contains("-mac-"));
    assert!(cmdline_tools_url("linux").contains("-linux-"));
    assert!(cmdline_tools_url("windows").contains("-win-"));
}

#[test]
fn a_linux_host_never_gets_the_mac_archive() {
    let dir = android_project();
    let mut runner = FakeRunner::default();
    runner.fail_on("sdkmanager --version");
    let c = ctx(dir.path(), runner, "linux");
    let plan = AndroidCheck.plan(&c, &HashMap::new()).unwrap();
    match &plan.steps[0] {
        Step::Download { url, .. } => {
            assert!(
                !url.contains("-mac-"),
                "linux host got the mac archive: {}",
                url
            );
            assert!(
                url.contains("-linux-"),
                "expected the linux archive: {}",
                url
            );
        }
        other => panic!("expected a download step, got {:?}", other),
    }
}

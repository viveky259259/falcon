
use super::*;
use crate::preflight::pub_cache::FALCON_ENV_MUTEX;
use std::sync::MutexGuard;
use tempfile::TempDir;

fn env_lock() -> MutexGuard<'static, ()> {
    FALCON_ENV_MUTEX.lock().unwrap_or_else(|e| e.into_inner())
}

fn fixture() -> (TempDir, TempDir, MutexGuard<'static, ()>) {
    let guard = env_lock();
    let project = TempDir::new().unwrap();
    let pub_cache = TempDir::new().unwrap();
    std::env::set_var("FALCON_PUB_CACHE", pub_cache.path());
    (project, pub_cache, guard)
}

fn write(path: &Path, contents: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

fn write_plugin(
    pub_cache: &Path,
    name: &str,
    version: &str,
    ios_source: Option<(&str, &str)>,
    android_manifest_xml: Option<&str>,
) {
    let plugin_root = pub_cache
        .join("hosted/pub.dev")
        .join(format!("{name}-{version}"));
    if let Some((filename, src)) = ios_source {
        write(&plugin_root.join("ios/Classes").join(filename), src);
    }
    if let Some(xml) = android_manifest_xml {
        write(
            &plugin_root.join("android/src/main/AndroidManifest.xml"),
            xml,
        );
    }
}

fn write_lock(project: &Path, packages: &[(&str, &str, &str)]) {
    let mut lock = String::from("packages:\n");
    for (name, version, source) in packages {
        lock.push_str(&format!(
            "  {name}:\n    source: {source}\n    version: \"{version}\"\n"
        ));
    }
    write(&project.join("pubspec.lock"), &lock);
}

#[test]
fn empty_project_exits_zero() {
    let (project, _cache, _guard) = fixture();
    let code = run(
        project.path(),
        OutputFormat::Text,
        &FalconConfig::default(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(code, 0);
}

#[test]
fn ios_missing_key_exits_two() {
    let (project, cache, _guard) = fixture();
    write_lock(project.path(), &[("location", "8.0.0", "hosted")]);
    write_plugin(
        cache.path(),
        "location",
        "8.0.0",
        Some((
            "Location.m",
            "[CLLocationManager.shared requestWhenInUseAuthorization];",
        )),
        None,
    );
    let code = run(
        project.path(),
        OutputFormat::Text,
        &FalconConfig::default(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(code, 2);
}

#[test]
fn ios_key_present_in_project_exits_zero() {
    let (project, cache, _guard) = fixture();
    write_lock(project.path(), &[("location", "8.0.0", "hosted")]);
    write_plugin(
        cache.path(),
        "location",
        "8.0.0",
        Some((
            "Location.m",
            "[CLLocationManager.shared requestWhenInUseAuthorization];",
        )),
        None,
    );
    write(
        &project.path().join("ios/Runner/Info.plist"),
        r#"<plist><dict>
  <key>NSLocationWhenInUseUsageDescription</key><string>Y</string>
</dict></plist>"#,
    );
    let code = run(
        project.path(),
        OutputFormat::Text,
        &FalconConfig::default(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(code, 0);
}

#[test]
fn android_missing_permission_exits_two() {
    let (project, cache, _guard) = fixture();
    write_lock(project.path(), &[("camera", "0.10.0", "hosted")]);
    write_plugin(
        cache.path(),
        "camera",
        "0.10.0",
        None,
        Some(r#"<manifest><uses-permission android:name="android.permission.CAMERA"/></manifest>"#),
    );
    let code = run(
        project.path(),
        OutputFormat::Text,
        &FalconConfig::default(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(code, 2);
}

#[test]
fn android_permission_present_in_project_exits_zero() {
    let (project, cache, _guard) = fixture();
    write_lock(project.path(), &[("camera", "0.10.0", "hosted")]);
    write_plugin(
        cache.path(),
        "camera",
        "0.10.0",
        None,
        Some(r#"<manifest><uses-permission android:name="android.permission.CAMERA"/></manifest>"#),
    );
    write(
        &project
            .path()
            .join("android/app/src/main/AndroidManifest.xml"),
        r#"<manifest><uses-permission android:name="android.permission.CAMERA"/></manifest>"#,
    );
    let code = run(
        project.path(),
        OutputFormat::Text,
        &FalconConfig::default(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(code, 0);
}

#[test]
fn non_pub_dev_plugin_emits_info_only() {
    let (project, _cache, _guard) = fixture();
    write_lock(project.path(), &[("git_plugin", "0.0.0", "git")]);
    let code = run(
        project.path(),
        OutputFormat::Text,
        &FalconConfig::default(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(code, 0);
}

#[test]
fn platform_filter_ios_only_skips_android_checks() {
    let (project, cache, _guard) = fixture();
    write_lock(project.path(), &[("camera", "0.10.0", "hosted")]);
    write_plugin(
        cache.path(),
        "camera",
        "0.10.0",
        None,
        Some(r#"<manifest><uses-permission android:name="android.permission.CAMERA"/></manifest>"#),
    );
    let code = run(
        project.path(),
        OutputFormat::Text,
        &FalconConfig::default(),
        false,
        Some(TargetPlatform::Ios),
    )
    .unwrap();
    assert_eq!(code, 0);
}

#[test]
fn cache_file_written_to_falcon_dir() {
    let (project, cache, _guard) = fixture();
    write_lock(project.path(), &[("location", "8.0.0", "hosted")]);
    write_plugin(
        cache.path(),
        "location",
        "8.0.0",
        Some(("Location.m", "no-api-here")),
        None,
    );
    let _ = run(
        project.path(),
        OutputFormat::Text,
        &FalconConfig::default(),
        false,
        None,
    )
    .unwrap();
    let cache_file = project.path().join(".falcon/plugin-requirements.yaml");
    assert!(
        cache_file.exists(),
        "expected .falcon/plugin-requirements.yaml"
    );
}

#[test]
fn cache_is_reused_when_lock_unchanged() {
    let (project, cache, _guard) = fixture();
    // Plugin initially uses an API that requires NSLocationWhenInUseUsageDescription.
    write_lock(project.path(), &[("location", "8.0.0", "hosted")]);
    write_plugin(
        cache.path(),
        "location",
        "8.0.0",
        Some((
            "Location.m",
            "[CLLocationManager.shared requestWhenInUseAuthorization];",
        )),
        None,
    );
    // First run: cache is built; exit 2 because the key is missing from Info.plist.
    let code1 = run(
        project.path(),
        OutputFormat::Text,
        &FalconConfig::default(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(code1, 2, "first run should exit 2 (missing key)");

    // Replace the plugin source with a no-op file that would produce no issues if re-scanned.
    write_plugin(
        cache.path(),
        "location",
        "8.0.0",
        Some(("Location.m", "// no api calls here")),
        None,
    );
    // Second run without --refresh: cache must be reused → still exit 2.
    let code2 = run(
        project.path(),
        OutputFormat::Text,
        &FalconConfig::default(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(
        code2, 2,
        "second run should still exit 2 because cache was reused"
    );
}

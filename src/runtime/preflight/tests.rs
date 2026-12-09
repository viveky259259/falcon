use super::probe::isolate_state;
use super::*;
use serde_json::json;
use std::path::Path;

const DEVICES: &str = r#"Some progress line the tool printed first
[
  {"name":"sdk gphone64 arm64","id":"emulator-5554","isSupported":true,"targetPlatform":"android-arm64","emulator":true,"sdk":"Android 14 (API 34)"},
  {"name":"macOS","id":"macos","isSupported":true,"targetPlatform":"darwin","emulator":false},
  {"name":"Chrome","id":"chrome","isSupported":true,"targetPlatform":"web-javascript","emulator":false},
  {"name":"Linux","id":"linux","isSupported":false,"targetPlatform":"linux-x64","emulator":false}
]"#;

fn device(id: &str, platform: &str, emulator: bool) -> Device {
    Device {
        id: id.into(),
        name: id.into(),
        platform: platform.into(),
        emulator,
    }
}

fn snapshot() -> SessionSnapshot {
    SessionSnapshot {
        running: true,
        project: PathBuf::from("."),
        device: Some("emulator-5554".into()),
        uptime_secs: 42,
        vm_service_uri: Some("ws://127.0.0.1:1/abc=/ws".into()),
        log_cursor: 120,
        last_reload: None,
        recent_errors: 0,
        errors_since: 0,
        last_error: None,
    }
}

/// A report for project `.` with a working SDK and no session.
fn base() -> PreflightReport {
    PreflightReport {
        ready: false,
        elapsed_ms: 0,
        sdk: SdkInfo {
            status: Status::Ok,
            version: Some("3.24.5".into()),
            channel: Some("stable".into()),
            reason: None,
        },
        devices: DevicesInfo {
            status: Status::Ok,
            available: vec![
                device("chrome", "web-javascript", false),
                device("macos", "darwin", false),
                device("emulator-5554", "android-arm64", true),
            ],
            unsupported: 0,
            reason: None,
        },
        project: ProjectInfo {
            status: Status::Ok,
            path: ".".into(),
            name: Some("app".into()),
            flutter_app: Some(true),
            pub_get: Some(PubGet::Done),
            reason: None,
        },
        session: session_info(None, false),
        app: AppInfo::skipped(),
        next_steps: vec![],
    }
}

fn running(mut r: PreflightReport, snap: &SessionSnapshot, app: AppInfo) -> PreflightReport {
    r.session = session_info(Some(snap), false);
    r.app = app;
    r.ready = is_ready(&r);
    r
}

fn healthy_app() -> AppInfo {
    AppInfo {
        vm_service: Status::Ok,
        route: Some("/login".into()),
        isolate: Some("running".into()),
        last_frame_secs_ago: Some(3),
        reason: None,
    }
}

fn steps(r: &PreflightReport) -> Vec<String> {
    next_steps(r, Path::new("."))
}

#[test]
fn parses_flutter_devices_machine_output() {
    let (available, unsupported) = parse_devices(DEVICES).unwrap();
    assert_eq!(unsupported, 1);
    let ids: Vec<&str> = available.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, ["emulator-5554", "macos", "chrome"]);
    assert_eq!(available[0].platform, "android-arm64");
    assert!(available[0].emulator);
    assert_eq!(parse_devices("[]").unwrap(), (vec![], 0));
    assert!(parse_devices("No devices").is_err());
    assert!(parse_devices("[{\"name\": 1}]").is_err());
}

#[test]
fn parses_flutter_version_machine_output() {
    let out = "Downloading Dart SDK...\n{\"frameworkVersion\":\"3.24.5\",\"channel\":\"stable\",\"dartSdkVersion\":\"3.5.4\"}";
    assert_eq!(
        parse_sdk_version(out),
        Some(("3.24.5".into(), Some("stable".into())))
    );
    assert_eq!(parse_sdk_version("Flutter 3.24.5 • channel stable"), None);
}

#[test]
fn vm_events_give_latest_route_and_frame() {
    let nav = |route: &str, ts: i64| {
        json!({"streamId": "Extension", "event": {"extensionKind": "Flutter.Navigation", "timestamp": ts,
            "extensionData": {"route": {"settings": {"name": route}}}}})
    };
    let frame = |ts: i64| {
        json!({"streamId": "Extension", "event": {"extensionKind": "Flutter.Frame", "timestamp": ts,
            "extensionData": {"elapsed": 1000}}})
    };
    let events = vec![
        nav("/", 1_700_000_000_000),
        frame(1_700_000_000_500),
        nav("/login", 1_700_000_001_000),
        frame(1_700_000_002_000),
    ];
    assert_eq!(
        summarize_vm_events(&events),
        (Some("/login".into()), Some(1_700_000_002_000))
    );
    assert_eq!(summarize_vm_events(&[]), (None, None));
}

#[test]
fn isolate_state_reads_pause_event() {
    assert_eq!(
        isolate_state(&json!({"pauseEvent": {"kind": "Resume"}})),
        "running"
    );
    assert_eq!(isolate_state(&json!({})), "running");
    assert_eq!(
        isolate_state(&json!({"pauseEvent": {"kind": "PauseException"}})),
        "paused (PauseException)"
    );
}

#[test]
fn session_info_covers_each_state() {
    assert_eq!(session_info(None, false).state, SessionState::None);
    assert_eq!(session_info(None, true).state, SessionState::Attached);
    let info = session_info(Some(&snapshot()), false);
    assert_eq!(info.state, SessionState::Running);
    assert_eq!(info.uptime_secs, Some(42));
    let mut gone = snapshot();
    gone.running = false;
    let info = session_info(Some(&gone), false);
    assert_eq!(info.state, SessionState::Exited);
    assert_eq!(info.uptime_secs, None);
}

#[test]
fn no_session_suggests_run_app_on_the_best_device() {
    let s = steps(&base());
    assert_eq!(s.len(), 1, "{s:?}");
    assert!(
        s[0].contains("run_app {\"path\": \".\", \"device\": \"emulator-5554\"}"),
        "{s:?}"
    );
    assert!(s[0].contains("also available: macos, chrome"), "{s:?}");
}

#[test]
fn no_device_says_how_to_start_one() {
    let mut r = base();
    r.devices.available.clear();
    let s = steps(&r);
    assert!(s[0].starts_with("No device available"), "{s:?}");
    assert!(s[0].contains("flutter emulators --launch"));
    assert!(s[0].contains("flutter-tester"));
}

#[test]
fn unknown_devices_still_suggest_run_app() {
    let mut r = base();
    r.devices = super::probe::devices_unknown("`flutter devices` did not answer within 6s");
    let s = steps(&r);
    assert!(s[0].contains("call run_app {\"path\": \".\"}"), "{s:?}");
    assert!(s[0].contains("did not answer"), "{s:?}");
}

#[test]
fn missing_sdk_and_project_block_run_app() {
    let mut r = base();
    r.sdk.status = Status::Missing;
    r.project.status = Status::Missing;
    let s = steps(&r);
    assert!(s[0].contains("doctor"), "{s:?}");
    assert!(s[1].contains("No pubspec.yaml"), "{s:?}");
    assert!(!s.iter().any(|x| x.contains("run_app")), "{s:?}");
}

#[test]
fn pub_get_missing_is_reported() {
    let mut r = base();
    r.project.pub_get = Some(PubGet::Missing);
    let s = steps(&r);
    assert!(s[0].contains("flutter pub get"), "{s:?}");
    assert!(s[1].contains("run_app"), "{s:?}");
}

#[test]
fn healthy_session_points_at_widget_tree() {
    let r = running(base(), &snapshot(), healthy_app());
    assert!(r.ready);
    let s = steps(&r);
    assert_eq!(
        s,
        ["App running on emulator-5554 at route /login: call widget_tree to read the screen (screenshot only when you need pixels)."]
    );
}

#[test]
fn unreachable_vm_says_restart() {
    let r = running(
        base(),
        &snapshot(),
        AppInfo::unknown("VM Service unreachable: connection refused"),
    );
    assert!(!r.ready);
    let s = steps(&r);
    assert_eq!(s.len(), 1, "{s:?}");
    assert!(s[0].contains("stop_app, then run_app"), "{s:?}");
    assert!(s[0].contains("connection refused"), "{s:?}");
}

#[test]
fn failed_reload_errors_and_pause_are_all_reported() {
    let mut snap = snapshot();
    snap.last_reload = Some(ReloadSummary {
        ok: false,
        mode: "reload".into(),
        secs_ago: 5,
        message: Some("Compilation failed".into()),
    });
    snap.recent_errors = 2;
    snap.errors_since = 88;
    let mut app = healthy_app();
    app.isolate = Some("paused (PauseException)".into());
    let r = running(base(), &snap, app);
    assert!(!r.ready);
    let s = steps(&r);
    assert!(
        s[0].contains("last reload failed (Compilation failed)"),
        "{s:?}"
    );
    assert!(s[1].contains("paused (PauseException)"), "{s:?}");
    assert!(
        s[2].contains("2 errors logged since the last reload") && s[2].contains("\"since\": 88"),
        "{s:?}"
    );
    assert_eq!(s.len(), 3, "{s:?}");
}

#[test]
fn exited_session_and_other_project_are_reported() {
    let mut gone = snapshot();
    gone.running = false;
    let r = running(base(), &gone, AppInfo::skipped());
    assert!(steps(&r)[0].contains("has exited"));

    let mut other = snapshot();
    other.project = PathBuf::from("/definitely/not/here");
    let r = running(base(), &other, healthy_app());
    let s = steps(&r);
    assert!(
        s[0].contains("call stop_app before starting this project"),
        "{s:?}"
    );
}

#[test]
fn stale_pub_get_while_running_says_restart() {
    let mut r = running(base(), &snapshot(), healthy_app());
    r.project.pub_get = Some(PubGet::Stale);
    let s = steps(&r);
    assert!(s[0].contains("stop_app and run_app"), "{s:?}");
}

#[test]
fn project_check_reads_pubspec_and_pub_get_state() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(check_project(dir.path()).status, Status::Missing);

    let pubspec = dir.path().join("pubspec.yaml");
    std::fs::write(
        &pubspec,
        "name: shop\ndependencies:\n  flutter:\n    sdk: flutter\n",
    )
    .unwrap();
    let info = check_project(dir.path());
    assert_eq!(info.name.as_deref(), Some("shop"));
    assert_eq!(info.flutter_app, Some(true));
    assert_eq!(info.pub_get, Some(PubGet::Missing));

    let tool = dir.path().join(".dart_tool");
    std::fs::create_dir(&tool).unwrap();
    let config = tool.join("package_config.json");
    std::fs::write(&config, "{}").unwrap();
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(&pubspec)
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert_eq!(check_project(dir.path()).pub_get, Some(PubGet::Done));
    std::fs::File::options()
        .write(true)
        .open(&config)
        .unwrap()
        .set_modified(old - Duration::from_secs(60))
        .unwrap();
    assert_eq!(check_project(dir.path()).pub_get, Some(PubGet::Stale));

    std::fs::write(&pubspec, "name: tool\n").unwrap();
    assert_eq!(check_project(dir.path()).flutter_app, Some(false));
}

/// End to end with a session whose VM Service port is closed: the call
/// answers quickly, marks the VM unknown and is not ready.
#[test]
fn run_reports_unreachable_vm_without_failing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("pubspec.yaml"),
        "name: shop\ndependencies:\n  flutter:\n    sdk: flutter\n",
    )
    .unwrap();
    let mut snap = snapshot();
    snap.project = dir.path().to_path_buf();
    let started = Instant::now();
    let r = run(PreflightOptions {
        path: dir.path().to_path_buf(),
        attach: None,
        list_devices: false,
        session: Some(snap),
    });
    assert!(started.elapsed() < SDK_TIMEOUT + Duration::from_secs(2));
    assert!(!r.ready);
    assert_eq!(r.session.state, SessionState::Running);
    assert_eq!(r.app.vm_service, Status::Unknown);
    assert_eq!(r.devices.status, Status::Skipped);
    assert!(
        r.next_steps
            .iter()
            .any(|s| s.contains("stop_app, then run_app")),
        "{:?}",
        r.next_steps
    );
    let text = render_text(&r);
    assert!(
        text.contains("VM Service") && text.contains("Next steps"),
        "{text}"
    );
}

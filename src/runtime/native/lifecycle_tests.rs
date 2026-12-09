use super::*;
use crate::runtime::native::command::fake::{tools, FakeRunner};

const AM_COLD: &str = "Starting: Intent { act=android.intent.action.VIEW dat=falconprobe://app/... pkg=dev.falcon.falconprobe }\nStatus: ok\nLaunchState: COLD\nActivity: dev.falcon.falconprobe/.MainActivity\nTotalTime: 1608\nWaitTime: 1611\nComplete\n";

#[test]
fn android_links_are_quoted_for_the_device_shell() {
    let args = android_link_args("emulator-5554", "app://x/a?b=1&c='d'", "com.example");
    assert_eq!(
        args.join(" "),
        "-s emulator-5554 shell am start -W -a android.intent.action.VIEW -d 'app://x/a?b=1&c='\\''d'\\''' com.example"
    );
    assert_eq!(
        ios_link_args("UDID", "app://x/a?b=1&c=2").join(" "),
        "simctl openurl UDID app://x/a?b=1&c=2"
    );
}

#[test]
fn am_start_output_gives_launch_state_or_the_error() {
    assert_eq!(
        parse_am_start(AM_COLD).unwrap(),
        (Some("COLD".to_string()), Some(1608))
    );
    let err = parse_am_start("Starting: Intent { ... }\nError: Activity not started, unable to resolve Intent { act=android.intent.action.VIEW }").unwrap_err();
    assert!(err.contains("unable to resolve Intent"), "{err}");
}

#[test]
fn open_link_android_runs_am_start_and_explains_unhandled_links() {
    let runner = FakeRunner::new().on("am start -W", 0, AM_COLD.as_bytes(), "");
    let sent = open_link_android("emulator-5554", "a://b/c", "com.x", &runner, &tools()).unwrap();
    assert_eq!(sent.launch_state.as_deref(), Some("COLD"));
    assert!(sent
        .command
        .starts_with("adb -s emulator-5554 shell am start"));
    let runner = FakeRunner::new().on(
        "am start -W",
        0,
        b"Error: Activity not started, unable to resolve Intent",
        "",
    );
    let err =
        open_link_android("emulator-5554", "a://b/c", "com.x", &runner, &tools()).unwrap_err();
    assert!(err.contains("intent-filter"), "{err}");
}

#[test]
fn open_link_ios_uses_simctl_openurl() {
    let runner = FakeRunner::new().on("simctl openurl", 0, b"", "");
    let sent = open_link_ios("U", "a://b", &runner, &tools()).unwrap();
    assert_eq!(sent.command, "xcrun simctl openurl U a://b");
    let runner = FakeRunner::new().on("simctl openurl", 1, b"", "Invalid device");
    let err = open_link_ios("U", "a://b", &runner, &tools()).unwrap_err();
    assert!(err.contains("CFBundleURLTypes"), "{err}");
}

#[test]
fn pids_come_from_pidof_and_launchctl() {
    let runner = FakeRunner::new().on("pidof com.x", 0, b"4155\n", "");
    assert_eq!(android_pid("e", "com.x", &runner, &tools()), Some(4155));
    let runner = FakeRunner::new().on("pidof com.x", 1, b"", "");
    assert_eq!(android_pid("e", "com.x", &runner, &tools()), None);
    let list = "PID\tStatus\tLabel\n62590\t0\tUIKitApplication:dev.falcon.falconprobe[5f44][rb-legacy]\n-\t0\tcom.apple.other\n";
    assert_eq!(
        parse_launchctl_pid(list, "dev.falcon.falconprobe"),
        Some(62590)
    );
    assert_eq!(parse_launchctl_pid(list, "dev.falcon"), None);
}

#[test]
fn resume_reuses_the_task_through_the_launcher_activity() {
    let resolved = "priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=false\ndev.falcon.p/.MainActivity\n";
    assert_eq!(
        parse_resolved_activity(resolved, "dev.falcon.p").as_deref(),
        Some("dev.falcon.p/.MainActivity")
    );
    let runner = FakeRunner::new()
        .on("resolve-activity", 0, resolved.as_bytes(), "")
        .on(
            "am start -W -a android.intent.action.MAIN",
            0,
            b"Warning: Activity not started, its current task has been brought to the front\nStatus: ok\nLaunchState: COLD\n",
            "",
        );
    let resumed = resume_task("e", "dev.falcon.p", &runner, &tools()).unwrap();
    assert!(resumed.task_reused);
    assert_eq!(resumed.launch_state.as_deref(), Some("COLD"));
    assert!(resumed.command.ends_with(
        "-c android.intent.category.LAUNCHER -f 0x10200000 -n dev.falcon.p/.MainActivity"
    ));
    let (reused, _) = parse_resume("Status: ok\nLaunchState: COLD\n").unwrap();
    assert!(!reused);
}

#[test]
fn launcher_activity_falls_back_to_main_activity() {
    let runner = FakeRunner::new().fail("resolve-activity", "boom");
    assert_eq!(
        launcher_activity("e", "com.x", &runner, &tools()),
        "com.x/.MainActivity"
    );
}

#[test]
fn vm_service_url_is_the_last_one_logged() {
    let log = "12-09 21:19:14.267  3639  3723 I flutter : Using Impeller\n\
               12-09 21:19:14.295  3639  3729 I flutter : The Dart VM service is listening on http://127.0.0.1:44245/wMM5FZdj9i8=/\n\
               12-09 21:21:22.171  3817  3843 I flutter : The Dart VM service is listening on http://127.0.0.1:40523/Kl5DZHDorhM=/\n";
    assert_eq!(
        parse_vm_service_url(log).as_deref(),
        Some("http://127.0.0.1:40523/Kl5DZHDorhM=/")
    );
    let ios = "2026-12-09 21:24:08.806 Df Runner[62590:14154e7] (Flutter) flutter: The Dart VM service is listening on http://127.0.0.1:52435/gC9idqZABks=/";
    assert_eq!(
        parse_vm_service_url(ios).as_deref(),
        Some("http://127.0.0.1:52435/gC9idqZABks=/")
    );
    assert_eq!(parse_vm_service_url("nothing"), None);
    assert_eq!(logcat_messages(log)[0], "Using Impeller".to_string());
}

#[test]
fn kill_commands_are_built_for_the_package() {
    let runner = FakeRunner::new()
        .on("input keyevent KEYCODE_HOME", 0, b"", "")
        .on("am kill com.x", 0, b"", "")
        .on("run-as com.x kill -9 42", 0, b"", "");
    press_home("e", &runner, &tools()).unwrap();
    am_kill("e", "com.x", &runner, &tools());
    run_as_kill("e", "com.x", 42, &runner, &tools()).unwrap();
    assert_eq!(runner.calls().len(), 3);
    let runner = FakeRunner::new().on("run-as", 1, b"", "run-as: package not debuggable: com.x");
    let err = run_as_kill("e", "com.x", 42, &runner, &tools()).unwrap_err();
    assert!(err.contains("not debuggable"), "{err}");
}

//! Starting, stopping, killing and resuming the app on a device without the
//! flutter tool, and opening links in it: what `deep_link` and
//! `simulate_process_death` do to the app.
//!
//! Android goes through `adb`, the iOS simulator through `xcrun simctl`.
//! Every command runs through [`Runner`], so tests replay canned output.

use std::time::Duration;

use super::android::adb;
use super::command::{CmdOutput, Runner, Tools};

const SHELL_TIMEOUT: Duration = Duration::from_secs(15);
/// `am start -W` waits for the activity to draw its first frame.
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(60);
const LOG_TIMEOUT: Duration = Duration::from_secs(30);

/// What a link was sent with and what the platform said.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LinkSent {
    /// The command, for the report (`adb shell am start ...`).
    pub command: String,
    /// `COLD`, `WARM` or `HOT` from `am start -W`; `None` on iOS.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch_state: Option<String>,
    /// `TotalTime` from `am start -W`, in ms.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_time_ms: Option<u64>,
}

/// Quote `arg` for the device shell `adb shell` hands its arguments to, so a
/// link's `&`, `?` or `;` reach `am` unchanged.
pub fn shell_quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', r"'\''"))
}

/// The `adb` arguments that open `uri` in `package` and wait for it to draw.
pub fn android_link_args(serial: &str, uri: &str, package: &str) -> Vec<String> {
    [
        "-s",
        serial,
        "shell",
        "am",
        "start",
        "-W",
        "-a",
        "android.intent.action.VIEW",
        "-d",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain([shell_quote(uri), package.to_string()])
    .collect()
}

/// The `xcrun` arguments that open `uri` on the simulator.
pub fn ios_link_args(udid: &str, uri: &str) -> Vec<String> {
    ["simctl", "openurl", udid, uri]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Read `am start -W` output: an error when no activity took the intent,
/// else the launch state and time.
pub fn parse_am_start(out: &str) -> Result<(Option<String>, Option<u64>), String> {
    let line = |key: &str| {
        out.lines()
            .find_map(|l| l.trim().strip_prefix(key).map(|v| v.trim().to_string()))
    };
    if let Some(err) = out
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("Error") || l.contains("unable to resolve Intent"))
    {
        return Err(err.to_string());
    }
    if let Some(status) = line("Status:") {
        if status != "ok" {
            return Err(format!("am start reported status `{status}`"));
        }
    }
    Ok((
        line("LaunchState:"),
        line("TotalTime:").and_then(|t| t.parse().ok()),
    ))
}

fn run_adb(
    args: &[String],
    timeout: Duration,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<CmdOutput, String> {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    runner.run(&tools.adb, &refs, timeout)
}

/// Open `uri` in `package` on an Android device.
pub fn open_link_android(
    serial: &str,
    uri: &str,
    package: &str,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<LinkSent, String> {
    let args = android_link_args(serial, uri, package);
    let out = run_adb(&args, LAUNCH_TIMEOUT, runner, tools)?;
    let text = format!("{}\n{}", out.stdout_text(), out.stderr);
    let (launch_state, total_time_ms) = parse_am_start(&text).map_err(|e| {
        format!("Android did not open {uri} in {package}: {e}. Check the app's intent-filter for this scheme and host")
    })?;
    if !out.success() {
        return Err(format!("`am start` failed: {}", out.message()));
    }
    Ok(LinkSent {
        command: format!("adb {}", args.join(" ")),
        launch_state,
        total_time_ms,
    })
}

/// Open `uri` on an iOS simulator.
pub fn open_link_ios(
    udid: &str,
    uri: &str,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<LinkSent, String> {
    let args = ios_link_args(udid, uri);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = runner.run(&tools.xcrun, &refs, SHELL_TIMEOUT)?;
    if !out.success() {
        return Err(format!(
            "`simctl openurl` failed: {}. Check CFBundleURLTypes in ios/Runner/Info.plist for this scheme",
            out.message()
        ));
    }
    Ok(LinkSent {
        command: format!("xcrun {}", args.join(" ")),
        launch_state: None,
        total_time_ms: None,
    })
}

/// The app's process id on an Android device, if it runs.
pub fn android_pid(serial: &str, package: &str, runner: &dyn Runner, tools: &Tools) -> Option<u32> {
    let out = adb(
        serial,
        &["shell", "pidof", package],
        SHELL_TIMEOUT,
        runner,
        tools,
    )
    .ok()?;
    out.stdout_text().split_whitespace().next()?.parse().ok()
}

/// The pid `launchctl list` (inside the simulator) shows for `bundle`.
pub fn parse_launchctl_pid(list: &str, bundle: &str) -> Option<u32> {
    let label = format!("UIKitApplication:{bundle}[");
    list.lines()
        .find(|l| l.contains(&label))
        .and_then(|l| l.split_whitespace().next()?.parse().ok())
}

/// The app's process id on an iOS simulator, if it runs.
pub fn ios_pid(udid: &str, bundle: &str, runner: &dyn Runner, tools: &Tools) -> Option<u32> {
    let out = runner
        .run(
            &tools.xcrun,
            &["simctl", "spawn", udid, "launchctl", "list"],
            SHELL_TIMEOUT,
        )
        .ok()?;
    parse_launchctl_pid(&out.stdout_text(), bundle)
}

/// End the app the way a cold start needs: `am force-stop` on Android,
/// `simctl terminate` on the simulator. An app that was not running is fine.
pub fn stop_android(serial: &str, package: &str, runner: &dyn Runner, tools: &Tools) {
    let _ = adb(
        serial,
        &["shell", "am", "force-stop", package],
        SHELL_TIMEOUT,
        runner,
        tools,
    );
}

pub fn stop_ios(udid: &str, bundle: &str, runner: &dyn Runner, tools: &Tools) {
    let _ = runner.run(
        &tools.xcrun,
        &["simctl", "terminate", udid, bundle],
        SHELL_TIMEOUT,
    );
}

/// Send the app to the background with the Home key.
pub fn press_home(serial: &str, runner: &dyn Runner, tools: &Tools) -> Result<(), String> {
    let out = adb(
        serial,
        &["shell", "input", "keyevent", "KEYCODE_HOME"],
        SHELL_TIMEOUT,
        runner,
        tools,
    )?;
    if out.success() {
        Ok(())
    } else {
        Err(format!("Pressing Home failed: {}", out.message()))
    }
}

/// `am kill <package>`: kills the process only when Android considers it
/// safe to (in the background), which keeps the task and its saved state.
pub fn am_kill(serial: &str, package: &str, runner: &dyn Runner, tools: &Tools) {
    let _ = adb(
        serial,
        &["shell", "am", "kill", package],
        SHELL_TIMEOUT,
        runner,
        tools,
    );
}

/// `run-as <package> kill -9 <pid>`: the app's own user kills it. Works for
/// debuggable builds (every Flutter debug build) when `am kill` declines.
pub fn run_as_kill(
    serial: &str,
    package: &str,
    pid: u32,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<(), String> {
    let pid = pid.to_string();
    let out = adb(
        serial,
        &["shell", "run-as", package, "kill", "-9", &pid],
        SHELL_TIMEOUT,
        runner,
        tools,
    )?;
    if out.success() {
        Ok(())
    } else {
        Err(format!("`run-as {package} kill` failed: {}", out.message()))
    }
}

/// The launcher activity (`pkg/.MainActivity`) from
/// `cmd package resolve-activity --brief`, whose last line names it.
pub fn parse_resolved_activity(out: &str, package: &str) -> Option<String> {
    out.lines()
        .map(str::trim)
        .rfind(|l| l.starts_with(&format!("{package}/")))
        .map(str::to_string)
}

/// The app's launcher activity, else `<package>/.MainActivity` (what
/// `flutter create` makes).
pub fn launcher_activity(
    serial: &str,
    package: &str,
    runner: &dyn Runner,
    tools: &Tools,
) -> String {
    adb(
        serial,
        &[
            "shell",
            "cmd",
            "package",
            "resolve-activity",
            "--brief",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LAUNCHER",
            package,
        ],
        SHELL_TIMEOUT,
        runner,
        tools,
    )
    .ok()
    .and_then(|o| parse_resolved_activity(&o.stdout_text(), package))
    .unwrap_or_else(|| format!("{package}/.MainActivity"))
}

/// The arguments that bring the app's task back the way the launcher (or
/// the recents screen) does: MAIN/LAUNCHER with NEW_TASK and
/// RESET_TASK_IF_NEEDED (0x10200000) for the launcher `component`. When the
/// task still exists Android brings it to the front and recreates its
/// activity from the saved state; `am start -S` or `am force-stop` would
/// throw that state away.
pub fn resume_args(serial: &str, component: &str) -> Vec<String> {
    [
        "-s",
        serial,
        "shell",
        "am",
        "start",
        "-W",
        "-a",
        "android.intent.action.MAIN",
        "-c",
        "android.intent.category.LAUNCHER",
        "-f",
        "0x10200000",
        "-n",
        component,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// How the app came back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Resumed {
    pub command: String,
    /// Android said "its current task has been brought to the front": the
    /// existing task (and its saved state) was reused, not a fresh one.
    pub task_reused: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch_state: Option<String>,
}

/// Read `am start -W` output for [`resume_args`].
pub fn parse_resume(out: &str) -> Result<(bool, Option<String>), String> {
    let reused = out.contains("brought to the front");
    // The "brought to the front" warning starts with `Warning:`, not `Error`.
    let (state, _) = parse_am_start(out)?;
    Ok((reused, state))
}

/// Bring the app's task back from the background.
pub fn resume_task(
    serial: &str,
    package: &str,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<Resumed, String> {
    let component = launcher_activity(serial, package, runner, tools);
    let args = resume_args(serial, &component);
    let out = run_adb(&args, LAUNCH_TIMEOUT, runner, tools)?;
    let text = format!("{}\n{}", out.stdout_text(), out.stderr);
    let (task_reused, launch_state) =
        parse_resume(&text).map_err(|e| format!("Could not bring {package} back: {e}"))?;
    Ok(Resumed {
        command: format!("adb {}", args.join(" ")),
        task_reused,
        launch_state,
    })
}

/// The last `The Dart VM service is listening on <url>` in `log`.
pub fn parse_vm_service_url(log: &str) -> Option<String> {
    const MARK: &str = "Dart VM service is listening on ";
    log.lines().rev().find_map(|l| {
        let rest = &l[l.find(MARK)? + MARK.len()..];
        let url = rest.split_whitespace().next()?;
        url.starts_with("http").then(|| url.to_string())
    })
}

/// The app's Flutter log lines (`flutter` tag) for process `pid`, from
/// logcat's buffer.
pub fn android_flutter_log(
    serial: &str,
    pid: u32,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<String, String> {
    let pid = format!("--pid={pid}");
    let out = adb(
        serial,
        &["logcat", "-d", &pid, "-s", "flutter"],
        LOG_TIMEOUT,
        runner,
        tools,
    )?;
    Ok(out.stdout_text())
}

/// The lines process `pid` logged about its VM Service on the simulator.
pub fn ios_vm_service_log(
    udid: &str,
    pid: u32,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<String, String> {
    let predicate = format!(
        "processIdentifier == {pid} AND eventMessage CONTAINS \"Dart VM service is listening\""
    );
    let out = runner.run(
        &tools.xcrun,
        &[
            "simctl",
            "spawn",
            udid,
            "log",
            "show",
            "--last",
            "15m",
            "--style",
            "compact",
            "--predicate",
            &predicate,
        ],
        LOG_TIMEOUT,
    )?;
    Ok(out.stdout_text())
}

/// Flutter log lines from `android_flutter_log` without logcat's prefix:
/// `12-09 21:19:14.295  3639  3729 I flutter : text` becomes `text`.
pub fn logcat_messages(log: &str) -> Vec<String> {
    log.lines()
        .filter_map(|l| l.split_once(" flutter : ").map(|(_, m)| m.to_string()))
        .collect()
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;

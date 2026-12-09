//! The `simulate_process_death` MCP tool (Android): background the app, let
//! Android kill its process the way it does under memory pressure, bring
//! the task back from recents and report what the app restored and what it
//! lost.
//!
//! Checked on an Android 16 emulator: after Home, `am kill <package>` kills
//! the backgrounded process (`pidof` then prints nothing) and keeps the task
//! and its saved instance state; a launcher intent (MAIN/LAUNCHER, flags
//! 0x10200000) then prints "its current task has been brought to the front"
//! and Android recreates the activity from that state, so an app with
//! `restorationScopeId` comes back on its route with its fields filled.
//! `am force-stop` or `am start -S` would discard the state instead.

use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

use super::app_attach::{detach_app, reattach, session_info};
use super::deeplink_tool::{errors_since, resolve};
use super::runtime_tools::{connect, refuse_remote, run_async};
use super::schema::JSON_SCHEMA_DRAFT_07;
use super::tools::ToolDefinition;
use crate::doctor::Trust;
use crate::runtime::app_state::diff::route_restored;
use crate::runtime::app_state::snapshot::wait_for_route;
use crate::runtime::app_state::{lost_state, AppTarget, Snapshot};
use crate::runtime::native::lifecycle;
use crate::runtime::native::{detect_target, NativeTarget, Runner, SystemRunner, Tools};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProcessDeathArgs {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    device: Option<String>,
    #[serde(default = "default_background_ms")]
    background_ms: u64,
    #[serde(default = "default_timeout_ms")]
    timeout_ms: u64,
}

fn default_background_ms() -> u64 {
    1_500
}

fn default_timeout_ms() -> u64 {
    20_000
}

pub const DESCRIPTION: &str = "Android only: check the app survives process death. Records the route, visible screen and text field contents, presses Home, kills the backgrounded process with `am kill` (confirmed with pidof; falls back to `run-as <package> kill`), brings the task back from recents so Android restores its saved state, re-attaches (flutter attach) and records the same again. Returns before, after, restored_route, lost (route, typed field values and on-screen elements present before and missing after) and notes. Apps without state restoration (restorationScopeId, RestorationMixin) come back on their first screen with empty fields. Needs the app running under run_app (or deep_link) in a debug build; the iOS simulator and other targets are refused with the reason.";

pub fn definition() -> ToolDefinition {
    ToolDefinition {
        name: "simulate_process_death".to_string(),
        description: DESCRIPTION.to_string(),
        input_schema: json!({
            "$schema": JSON_SCHEMA_DRAFT_07,
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "path": { "type": "string", "description": "Flutter project directory. Defaults to the run_app project, else '.'" },
                "device": { "type": "string", "description": "Android device id. Defaults to the run_app device" },
                "background_ms": { "type": "integer", "default": 1500, "description": "How long the app stays in the background before it is killed (Android saves state when it stops)" },
                "timeout_ms": { "type": "integer", "default": 20000, "description": "How long to wait for the restored app to show a route" }
            }
        }),
    }
}

/// Why process death can't be simulated on `target`.
pub fn unsupported_reason(target: &NativeTarget) -> Option<String> {
    match target {
        NativeTarget::AndroidEmulator { .. } | NativeTarget::AndroidDevice { .. } => None,
        NativeTarget::IosSimulator { .. } => Some(
            "simulate_process_death is not supported on the iOS simulator yet: iOS has no \
             command that kills a suspended app while keeping the state-restoration data it \
             gives back on relaunch (`simctl terminate` is a user-initiated quit, after which \
             iOS discards that data), so Falcon would report a restore that a real device \
             would not do"
                .to_string(),
        ),
        other => Some(crate::runtime::app_state::unsupported(
            "simulate_process_death",
            other,
        )),
    }
}

pub fn execute(args: &Value, trust: Trust) -> Result<Value, String> {
    refuse_remote(trust, "simulate_process_death")?;
    let a: ProcessDeathArgs = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid simulate_process_death arguments: {e}"))?;
    let (runner, tools) = (SystemRunner, Tools::detect());
    if let Some(device) = &a.device {
        if let Some(reason) = unsupported_reason(&detect_target(device, &runner, &tools)) {
            return Err(reason);
        }
    }
    let session = session_info(a.path.as_deref().map(Path::new))?;
    let device = a
        .device
        .clone()
        .or_else(|| session.as_ref().and_then(|s| s.device.clone()));
    if let Some(reason) = device
        .as_deref()
        .and_then(|d| unsupported_reason(&detect_target(d, &runner, &tools)))
    {
        return Err(reason);
    }
    let (project, target) = resolve(
        a.path.as_deref(),
        device.as_deref(),
        "simulate_process_death",
        &runner,
        &tools,
    )?;
    let Some(uri) = session_info(Some(&project))?.and_then(|s| s.uri) else {
        return Err(
            "No running app: start it with run_app (or deep_link) and bring it to the screen to test first"
                .to_string(),
        );
    };
    run(&a, &project, &target, &uri, &runner, &tools)
}

fn run(
    a: &ProcessDeathArgs,
    project: &Path,
    target: &AppTarget,
    uri: &str,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<Value, String> {
    let AppTarget::Android { serial, package } = target else {
        return Err("simulate_process_death supports Android only".to_string());
    };
    let started = Instant::now();
    let mut notes: Vec<String> = Vec::new();
    let before = run_async("Reading the screen", 30, async {
        Snapshot::read(&connect(uri).await?).await
    })?;
    let pid_before = target
        .pid(runner, tools)
        .ok_or_else(|| format!("{package} is not running on {serial}"))?;
    // Leave the app running while Falcon lets go of it: stopping the
    // session would force-stop the app and discard its saved state.
    detach_app(Some(project))?;
    lifecycle::press_home(serial, runner, tools)?;
    std::thread::sleep(Duration::from_millis(a.background_ms.clamp(200, 30_000)));
    let kill = kill(serial, package, pid_before, runner, tools)?;
    notes.push(format!("Killed pid {pid_before} with {kill}"));
    let resumed = lifecycle::resume_task(serial, package, runner, tools)?;
    if !resumed.task_reused {
        notes.push(
            "Android started a new task instead of bringing the old one back, so no saved state \
             was offered to the app"
                .into(),
        );
    }
    let status = reattach(project, target, runner, tools)?;
    let new_uri = status["vm_service_uri"]
        .as_str()
        .ok_or("flutter attach gave no VM Service URI")?
        .to_string();
    let timeout = Duration::from_millis(a.timeout_ms.clamp(1_000, 120_000));
    let after = run_async(
        "Reading the restored screen",
        timeout.as_secs() + 60,
        async {
            let client = connect(&new_uri).await?;
            wait_for_route(&client, None, None, None, timeout, async { Ok(()) }).await?;
            Snapshot::read(&client).await
        },
    )?;
    let pid_after = status["pid"].as_u64();
    let errors = errors_since(
        project,
        0,
        pid_after.map(|p| (serial.as_str(), p as u32)),
        runner,
        tools,
    );
    let restored = route_restored(&before, &after);
    if restored.is_none() {
        notes.push(
            "No navigator route could be read, so restored_route is unknown; compare `screen`"
                .into(),
        );
    }
    Ok(json!({
        "platform": target.kind(),
        "device": serial,
        "app_id": package,
        "before": before,
        "after": after,
        "restored_route": restored,
        "lost": lost_state(&before, &after),
        "errors": errors,
        "resumed": resumed,
        "pid_before": pid_before,
        "pid_after": pid_after,
        "session": {
            "via": status["via"],
            "attach_method": status["attach_method"],
            "vm_service_uri": status["vm_service_uri"],
        },
        "notes": notes,
        "elapsed_ms": started.elapsed().as_millis() as u64,
    }))
}

/// Kill the backgrounded app and confirm it is gone. Returns how.
fn kill(
    serial: &str,
    package: &str,
    pid: u32,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<String, String> {
    let gone = |runner: &dyn Runner| {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if lifecycle::android_pid(serial, package, runner, tools) != Some(pid) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    for attempt in 0..2 {
        lifecycle::am_kill(serial, package, runner, tools);
        if gone(runner) {
            return Ok(if attempt == 0 {
                "`am kill`".to_string()
            } else {
                "`am kill` (second try)".to_string()
            });
        }
    }
    // `am kill` only kills processes Android deems safe to kill; a
    // foreground service, for one, keeps the app "perceptible".
    lifecycle::run_as_kill(serial, package, pid, runner, tools)
        .map_err(|e| format!("`am kill {package}` left pid {pid} running, and {e}"))?;
    if gone(runner) {
        Ok(
            "`run-as kill -9` (`am kill` declined: Android did not consider the app safe to kill)"
                .into(),
        )
    } else {
        Err(format!(
            "Could not kill {package} (pid {pid}): neither `am kill` nor `run-as kill` stopped it"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::native::command::fake::{tools, FakeRunner};

    #[test]
    fn refused_remotely_strict_and_unsupported_targets_explained() {
        assert!(execute(&json!({}), Trust::Remote)
            .unwrap_err()
            .contains("not permitted"));
        assert!(execute(&json!({"bogus": 1}), Trust::Local)
            .unwrap_err()
            .contains("bogus"));
        let sim = NativeTarget::IosSimulator {
            udid: "U".into(),
            name: "iPhone".into(),
            booted: true,
        };
        let why = unsupported_reason(&sim).unwrap();
        assert!(
            why.contains("not supported on the iOS simulator yet"),
            "{why}"
        );
        let err = execute(&json!({"device": "macos"}), Trust::Local).unwrap_err();
        assert!(err.contains("not supported for macos"), "{err}");
        let err = execute(&json!({"device": "chrome"}), Trust::Local).unwrap_err();
        assert!(err.contains("not supported for web"), "{err}");
        assert!(unsupported_reason(&NativeTarget::AndroidEmulator {
            serial: "emulator-5554".into()
        })
        .is_none());
    }

    #[test]
    fn kill_confirms_with_pidof_and_falls_back_to_run_as() {
        let runner = FakeRunner::new()
            .on("am kill", 0, b"", "")
            .on("pidof", 1, b"", "");
        assert_eq!(
            kill("e", "com.x", 42, &runner, &tools()).unwrap(),
            "`am kill`"
        );
        let runner = FakeRunner::new()
            .on("am kill", 0, b"", "")
            .on("pidof", 0, b"42\n", "")
            .on(
                "run-as com.x kill -9 42",
                1,
                b"",
                "run-as: package not debuggable",
            );
        let err = kill("e", "com.x", 42, &runner, &tools()).unwrap_err();
        assert!(err.contains("left pid 42 running"), "{err}");
        assert!(err.contains("not debuggable"), "{err}");
        assert_eq!(
            runner
                .calls()
                .iter()
                .filter(|c| c.contains("am kill"))
                .count(),
            2
        );
    }
}

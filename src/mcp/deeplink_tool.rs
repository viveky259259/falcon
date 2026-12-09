//! The `deep_link` MCP tool: open a link in the app, warm (app running) or
//! cold (app stopped, the link launches it), and report the route and
//! screen it lands on. Also behind the `deeplink` step of `run_flow`.

use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::app_attach::{reattach, session_info};
use super::runtime_tools::{connect, refuse_remote, run_async};
use super::schema::JSON_SCHEMA_DRAFT_07;
use super::tools::ToolDefinition;
use crate::doctor::Trust;
use crate::runtime::app_state::{route_matches, AppTarget, Snapshot};
use crate::runtime::native::lifecycle::{self, LinkSent};
use crate::runtime::native::{detect_target, Runner, SystemRunner, Tools};

const MAX_TIMEOUT_MS: u64 = 120_000;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeepLinkArgs {
    pub uri: String,
    #[serde(default)]
    pub cold: bool,
    #[serde(default)]
    pub expect_route: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub device: Option<String>,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
}

fn default_timeout_ms() -> u64 {
    10_000
}

pub const DESCRIPTION: &str = "Open a deep link (custom scheme or https app link) in the app and report where it lands. Warm (default): the app from run_app stays running; Falcon sends the link and waits up to timeout_ms for the route to change. cold:true stops the app first, so the link launches it the way a user's tap on a link does when the app is closed; Falcon then re-attaches (flutter attach) so widget_tree, interact, reload, logs and screenshot keep working. Returns route_before, route_after, matched (with expect_route), the visible screen, text fields, errors logged since the link and elapsed time. Sends with `adb shell am start -a VIEW -d <uri> <applicationId>` on Android and `xcrun simctl openurl` on a booted iOS simulator; other targets are refused. The route is read from the app's navigators (MaterialApp routes, go_router, auto_route); when none can be read the result says so and you compare `screen` instead. Needs a debug build.";

pub fn definition() -> ToolDefinition {
    ToolDefinition {
        name: "deep_link".to_string(),
        description: DESCRIPTION.to_string(),
        input_schema: json!({
            "$schema": JSON_SCHEMA_DRAFT_07,
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "uri": { "type": "string", "description": "The link, e.g. myapp://app/details/7 or https://example.com/details/7" },
                "cold": { "type": "boolean", "default": false, "description": "Stop the app first so the link cold-starts it, then re-attach" },
                "expect_route": { "type": "string", "description": "The route the link should land on, e.g. /details/7; sets `matched`" },
                "path": { "type": "string", "description": "Flutter project directory. Defaults to the run_app project, else '.'" },
                "device": { "type": "string", "description": "Device id. Defaults to the run_app device" },
                "timeout_ms": { "type": "integer", "default": 10000, "description": "How long to wait for the route to change (warm) or the app to show a route (cold)" }
            },
            "required": ["uri"]
        }),
    }
}

pub fn execute(args: &Value, trust: Trust) -> Result<Value, String> {
    refuse_remote(trust, "deep_link")?;
    let a: DeepLinkArgs = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid deep_link arguments: {e}"))?;
    open(&a)
}

/// The project, device and app target a link goes to.
pub(super) fn resolve(
    path: Option<&str>,
    device: Option<&str>,
    feature: &str,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<(PathBuf, AppTarget), String> {
    let session = session_info(path.map(Path::new))?;
    let project = path
        .map(PathBuf::from)
        .or_else(|| session.as_ref().map(|s| s.project.clone()))
        .unwrap_or_else(|| PathBuf::from("."));
    let device = device
        .map(str::to_string)
        .or_else(|| session.as_ref().and_then(|s| s.device.clone()))
        .ok_or_else(|| {
            format!("{feature} needs a device: pass `device`, or start the app with run_app first")
        })?;
    let native = detect_target(&device, runner, tools);
    let target = AppTarget::resolve(&native, &project, feature)?;
    Ok((project, target))
}

/// Error lines the app logged: the session's since `cursor`, plus on
/// Android the `flutter` logcat lines of process `pid` (which include what
/// it printed before Falcon attached).
pub(super) fn errors_since(
    project: &Path,
    cursor: u64,
    android_pid: Option<(&str, u32)>,
    runner: &dyn Runner,
    tools: &Tools,
) -> Vec<String> {
    let mut errors: Vec<String> = super::app_session::session_logs(Some(project), cursor, true, 50)
        .and_then(Result::ok)
        .and_then(|v| v["lines"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|l| l["text"].as_str().map(str::to_string))
        .collect();
    if let Some((serial, pid)) = android_pid {
        let log = lifecycle::android_flutter_log(serial, pid, runner, tools).unwrap_or_default();
        for line in lifecycle::logcat_messages(&log) {
            if super::session_state::looks_like_error(&line) && !errors.contains(&line) {
                errors.push(line);
            }
        }
    }
    errors
}

/// Open the link and report. The core of `deep_link` and of the
/// `deeplink` flow step.
pub fn open(a: &DeepLinkArgs) -> Result<Value, String> {
    if a.uri.trim().is_empty() || !a.uri.contains(':') {
        return Err(format!(
            "`uri` must be a link such as myapp://path, got {:?}",
            a.uri
        ));
    }
    let timeout = Duration::from_millis(a.timeout_ms.clamp(500, MAX_TIMEOUT_MS));
    let (runner, tools) = (SystemRunner, Tools::detect());
    let (project, target) = resolve(
        a.path.as_deref(),
        a.device.as_deref(),
        "deep_link",
        &runner,
        &tools,
    )?;
    let started = Instant::now();
    let mut out = if a.cold {
        cold(a, &project, &target, timeout, &runner, &tools)?
    } else {
        warm(a, &project, &target, timeout)?
    };
    out["elapsed_ms"] = json!(started.elapsed().as_millis() as u64);
    Ok(out)
}

fn warm(
    a: &DeepLinkArgs,
    project: &Path,
    target: &AppTarget,
    timeout: Duration,
) -> Result<Value, String> {
    let session = session_info(Some(project))?;
    let Some((uri, cursor)) = session.and_then(|s| s.uri.map(|u| (u, s.cursor))) else {
        return Err(
            "No running app for a warm link: call run_app first, or pass cold:true to launch the app from the link"
                .to_string(),
        );
    };
    let sent: Mutex<Option<Result<LinkSent, String>>> = Mutex::new(None);
    let (before, wait, after) = run_async("deep_link", timeout.as_secs() + 60, async {
        let client = connect(&uri).await?;
        let events = connect(&uri).await.ok();
        let before = Snapshot::read(&client).await?;
        let send = async {
            let result = target.open_link(&a.uri, &SystemRunner, &Tools::detect());
            let failed = result.as_ref().err().cloned();
            *sent.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
            match failed {
                Some(e) => anyhow::bail!("{e}"),
                None => Ok(()),
            }
        };
        let wait = crate::runtime::app_state::snapshot::wait_for_route(
            &client,
            events.as_ref(),
            before.route.as_deref(),
            a.expect_route.as_deref(),
            timeout,
            send,
        )
        .await?;
        let after = Snapshot::read(&client).await?;
        anyhow::Ok((before, wait, after))
    })?;
    let sent = sent
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .ok_or("The link was not sent")??;
    let errors = errors_since(project, cursor, None, &SystemRunner, &Tools::detect());
    let mut out = report(a, target, &sent, Some(&before), &after, errors);
    out["waited_ms"] = json!(wait.waited_ms);
    out["route_changed"] = json!(before.route != after.route);
    if let Some(event) = wait.navigation_event {
        out["navigation_event"] = json!(event);
    }
    wait_note(&mut out, a, wait.changed, timeout);
    if !wait.changed && before.route == after.route {
        if let Some(hint) = ios_prompt_hint(target, &a.uri) {
            note(&mut out, hint);
        }
    }
    Ok(out)
}

/// iOS holds the first custom-scheme link opened from simctl behind an
/// "Open in <app>?" prompt that Falcon cannot answer, so a link that seems to
/// do nothing may be waiting there.
fn ios_prompt_hint(target: &AppTarget, uri: &str) -> Option<String> {
    let custom_scheme = !uri.starts_with("http://") && !uri.starts_with("https://");
    (matches!(target, AppTarget::IosSimulator { .. }) && custom_scheme).then(|| {
        "If this is the first custom-scheme link opened on this simulator, iOS may be showing \
         \"Open in <app>?\": check with screenshot source=auto, accept it once on the simulator, \
         and call deep_link again"
            .to_string()
    })
}

/// Say so when the wait ran out.
fn wait_note(out: &mut Value, a: &DeepLinkArgs, changed: bool, timeout: Duration) {
    if changed {
        return;
    }
    let what = match (&a.expect_route, a.cold) {
        (Some(_), _) => "become expect_route",
        (None, true) => "show",
        (None, false) => "change",
    };
    note(
        out,
        format!("The route did not {what} within {} ms", timeout.as_millis()),
    );
}

fn cold(
    a: &DeepLinkArgs,
    project: &Path,
    target: &AppTarget,
    timeout: Duration,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<Value, String> {
    let mut notes = Vec::new();
    // The screen before, if the app is running under Falcon.
    let before = match session_info(Some(project))?.and_then(|s| s.uri) {
        Some(uri) => run_async("Reading the screen", 30, async {
            Snapshot::read(&connect(&uri).await?).await
        })
        .ok(),
        None => None,
    };
    let _ = super::app_session::stop_app(Some(project));
    target.stop(runner, tools);
    let deadline = Instant::now() + Duration::from_secs(5);
    while target.pid(runner, tools).is_some() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    if target.pid(runner, tools).is_some() {
        notes.push(format!(
            "{} was still running after being stopped; this may be a warm start",
            target.app_id()
        ));
    }
    let sent = target.open_link(&a.uri, runner, tools)?;
    let status = reattach(project, target, runner, tools).map_err(|e| {
        if matches!(target, AppTarget::IosSimulator { .. }) {
            format!(
                "{e}. The first time a custom-scheme link is opened from simctl, iOS asks \
                 \"Open in <app>?\"; accept it on the simulator once and call deep_link again"
            )
        } else {
            e
        }
    })?;
    let uri = status["vm_service_uri"]
        .as_str()
        .ok_or("flutter attach gave no VM Service URI")?
        .to_string();
    let (wait, after) = run_async("deep_link", timeout.as_secs() + 60, async {
        let client = connect(&uri).await?;
        let wait = crate::runtime::app_state::snapshot::wait_for_route(
            &client,
            None,
            None,
            a.expect_route.as_deref(),
            timeout,
            async { Ok(()) },
        )
        .await?;
        let after = Snapshot::read(&client).await?;
        anyhow::Ok((wait, after))
    })?;
    let android = match target {
        AppTarget::Android { serial, .. } => status["pid"]
            .as_u64()
            .map(|pid| (serial.as_str(), pid as u32)),
        _ => None,
    };
    let errors = errors_since(project, 0, android, runner, tools);
    let mut out = report(a, target, &sent, before.as_ref(), &after, errors);
    out["waited_ms"] = json!(wait.waited_ms);
    wait_note(&mut out, a, wait.changed, timeout);
    out["session"] = json!({
        "via": status["via"],
        "attach_method": status["attach_method"],
        "vm_service_uri": status["vm_service_uri"],
    });
    if matches!(target, AppTarget::IosSimulator { .. }) {
        notes.push(
            "On the iOS simulator, errors printed before Falcon attached are not captured".into(),
        );
    }
    for n in notes {
        note(&mut out, n);
    }
    Ok(out)
}

fn note(out: &mut Value, text: String) {
    match out["notes"].as_array_mut() {
        Some(notes) => notes.push(json!(text)),
        None => out["notes"] = json!([text]),
    }
}

/// The result both modes share.
fn report(
    a: &DeepLinkArgs,
    target: &AppTarget,
    sent: &LinkSent,
    before: Option<&Snapshot>,
    after: &Snapshot,
    errors: Vec<String>,
) -> Value {
    let mut out = json!({
        "uri": a.uri,
        "mode": if a.cold { "cold" } else { "warm" },
        "platform": target.kind(),
        "device": target.device(),
        "app_id": target.app_id(),
        "sent": sent,
        "route_before": before.and_then(|b| b.route.clone()),
        "route_after": after.route,
        "route_source": after.route.as_ref().map(|_| "navigator"),
        "screen": after.screen,
        "fields": after.fields,
        "errors": errors,
    });
    if after.routes.len() > 1 {
        out["routes_after"] = json!(after.routes);
    }
    if let Some(want) = &a.expect_route {
        out["expect_route"] = json!(want);
        out["matched"] = match &after.route {
            Some(route) => json!(route_matches(want, route)),
            None => Value::Null,
        };
    }
    if after.route.is_none() {
        note(
            &mut out,
            "No navigator route could be read (the app may not build its screens as routes); \
             judge where the link landed from `screen`"
                .to_string(),
        );
        if let Some(b) = before {
            out["screen_before"] = json!(b.screen);
        }
    }
    out
}

/// Whether a `deeplink` flow step passes, and why not.
pub fn step_failure(result: &Value) -> Option<String> {
    let want = result["expect_route"].as_str()?;
    match result["matched"].as_bool() {
        Some(true) => None,
        Some(false) => Some(format!(
            "Expected the link to land on {want}, but the app shows {}",
            result["route_after"].as_str().unwrap_or("(unknown)")
        )),
        None => Some(format!(
            "Could not check the link landed on {want}: no navigator route could be read"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ios_custom_scheme_links_get_the_prompt_hint() {
        let ios = AppTarget::IosSimulator {
            udid: "U".into(),
            bundle: "b".into(),
        };
        let android = AppTarget::Android {
            serial: "emulator-5554".into(),
            package: "p".into(),
        };
        assert!(ios_prompt_hint(&ios, "falconprobe://app/details")
            .unwrap()
            .contains("Open in"));
        assert!(ios_prompt_hint(&ios, "https://example.com/x").is_none());
        assert!(ios_prompt_hint(&android, "falconprobe://app/details").is_none());
    }

    #[test]
    fn strict_args_and_remote_refusal() {
        let err = execute(&json!({"uri": "a://b"}), Trust::Remote).unwrap_err();
        assert!(err.contains("not permitted"), "{err}");
        let err = execute(&json!({"uri": "a://b", "bogus": 1}), Trust::Local).unwrap_err();
        assert!(err.contains("bogus"), "{err}");
        let err = execute(&json!({}), Trust::Local).unwrap_err();
        assert!(err.contains("uri"), "{err}");
        let err = execute(&json!({"uri": "details"}), Trust::Local).unwrap_err();
        assert!(err.contains("must be a link"), "{err}");
    }

    #[test]
    fn unsupported_devices_are_refused_before_anything_runs() {
        let dir = tempfile::tempdir().unwrap();
        let err = execute(
            &json!({"uri": "a://b", "device": "chrome", "path": dir.path()}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.contains("deep_link is not supported for web"), "{err}");
        let err = execute(
            &json!({"uri": "a://b", "device": "macos", "path": dir.path()}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.contains("not supported for macos"), "{err}");
    }

    fn sample(after: Option<&str>, expect: Option<&str>) -> Value {
        let a = DeepLinkArgs {
            uri: "p://app/details".into(),
            cold: false,
            expect_route: expect.map(str::to_string),
            path: None,
            device: None,
            timeout_ms: 1000,
        };
        let target = AppTarget::Android {
            serial: "emulator-5554".into(),
            package: "dev.p".into(),
        };
        let sent = LinkSent {
            command: "adb ...".into(),
            launch_state: Some("WARM".into()),
            total_time_ms: Some(80),
        };
        let before = Snapshot {
            route: Some("/".into()),
            screen: vec!["Text \"Home\"".into()],
            ..Snapshot::default()
        };
        let after = Snapshot {
            route: after.map(str::to_string),
            screen: vec!["Text \"Details\"".into()],
            ..Snapshot::default()
        };
        report(&a, &target, &sent, Some(&before), &after, vec![])
    }

    #[test]
    fn report_matches_routes_and_is_honest_when_none_is_readable() {
        let ok = sample(Some("/details"), Some("/details"));
        assert_eq!(ok["matched"], true);
        assert_eq!(ok["route_before"], "/");
        assert_eq!(ok["route_source"], "navigator");
        assert_eq!(ok["sent"]["launch_state"], "WARM");
        assert!(step_failure(&ok).is_none());
        let wrong = sample(Some("/"), Some("/details"));
        assert_eq!(wrong["matched"], false);
        assert!(step_failure(&wrong).unwrap().contains("shows /"));
        let unknown = sample(None, Some("/details"));
        assert!(unknown["matched"].is_null());
        assert!(unknown["route_source"].is_null());
        assert!(unknown["notes"][0].as_str().unwrap().contains("screen"));
        assert_eq!(unknown["screen_before"][0], "Text \"Home\"");
        assert!(step_failure(&unknown).unwrap().contains("Could not check"));
        // No expectation: nothing to fail on.
        assert!(step_failure(&sample(Some("/x"), None)).is_none());
    }
}

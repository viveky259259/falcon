//! Keep a Falcon session on an app that was (re)started without
//! `flutter run`: after a cold deep link launched it, or after Android
//! recreated it from saved state.
//!
//! `flutter attach --machine` speaks the same daemon protocol as
//! `flutter run --machine` (`app.start` with `launchMode: attach`,
//! `app.debugPort`, `app.started`, `app.restart`, `app.detach`, `app.stop`),
//! so the session it starts is registered like `run_app`'s and `widget_tree`,
//! `interact`, `reload`, `logs` and `screenshot` keep working.
//!
//! How it finds the app (checked on an Android emulator and an iOS
//! simulator with Flutter 3.47): on Android, `--app-id` discovery reads the
//! VM Service line from logcat, including lines logged before attach
//! started. On the iOS simulator, discovery only sees apps launched after
//! attach starts, so Falcon reads the URL the running process logged
//! (`simctl spawn log show`) and passes it as `--debug-url`; that is also the
//! Android fallback, from logcat, when discovery finds nothing.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::app_session::{
    alive, forget_record, print_framework_errors, record_running_app, request, select, sessions,
    spawn_readers, status_json, wait_until_started, AppSession,
};
use super::session_state::{lock, tail_text, Shared};
use crate::runtime::app_state::AppTarget;
use crate::runtime::native::{Runner, Tools};

/// How long discovery may take before Falcon falls back to the logged URL.
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(30);
const ATTACH_TIMEOUT: Duration = Duration::from_secs(60);
/// How long to wait for the restarted app's process to appear.
const PROCESS_TIMEOUT: Duration = Duration::from_secs(30);

/// `flutter attach --machine -d <device>`, then `--debug-url` or `--app-id`.
pub fn attach_args(device: &str, app_id: Option<&str>, debug_url: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = ["attach", "--machine", "-d", device]
        .iter()
        .map(|s| s.to_string())
        .collect();
    match (debug_url, app_id) {
        (Some(url), _) => args.extend(["--debug-url".to_string(), url.to_string()]),
        (None, Some(id)) => args.extend(["--app-id".to_string(), id.to_string()]),
        (None, None) => {}
    }
    args
}

/// Start `flutter attach` with `args` in `project` and register it as the
/// project's session once the app is reachable.
pub fn attach_session(
    project: &Path,
    device: &str,
    args: &[String],
    timeout: Duration,
) -> Result<Value, String> {
    let mut all = sessions();
    if let Some(i) = select(&mut all, Some(project))? {
        if alive(&mut all[i]) {
            return Err(format!(
                "A session is already running for {}; stop or detach it first",
                project.display()
            ));
        }
        let mut old = all.remove(i);
        let _ = old.child.kill();
        let _ = old.child.wait();
    }
    drop(all);
    let mut child = Command::new(crate::program::flutter())
        .args(args)
        .current_dir(project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start `flutter attach` (is Flutter on PATH?): {e}"))?;
    let shared = Arc::new(Mutex::new(Shared::default()));
    spawn_readers(&mut child, &shared);
    let stdin = child.stdin.take().ok_or("No stdin for flutter attach")?;
    let mut s = AppSession {
        child,
        stdin,
        project: project.to_path_buf(),
        device: Some(device.to_string()),
        shared,
        next_request: 1,
        started_at: Instant::now(),
        last_reload: None,
        via: "flutter attach",
    };
    if let Err(e) = wait_until_started(&mut s, timeout) {
        let tail = tail_text(&s.shared, 15);
        let _ = s.child.kill();
        let _ = s.child.wait();
        return Err(format!("{e}\nLast output from flutter attach:\n{tail}"));
    }
    print_framework_errors(&s.shared);
    let status = status_json(&mut s);
    record_running_app(&s);
    sessions().push(s);
    Ok(status)
}

/// Wait for the app's process on `target`, then attach a session to it.
/// Returns the session status with `attach_method` saying how the app was
/// found.
pub fn reattach(
    project: &Path,
    target: &AppTarget,
    runner: &dyn Runner,
    tools: &Tools,
) -> Result<Value, String> {
    let started = Instant::now();
    let pid = loop {
        if let Some(pid) = target.pid(runner, tools) {
            break pid;
        }
        if started.elapsed() > PROCESS_TIMEOUT {
            return Err(format!(
                "{} is not running on {} {}s after it was asked to start",
                target.app_id(),
                target.device(),
                PROCESS_TIMEOUT.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    let device = target.device();
    let logged_url = || {
        // The VM Service line is logged a moment after the process starts.
        for _ in 0..20 {
            if let Some(url) = target.logged_vm_service_url(pid, runner, tools) {
                return Some(url);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        None
    };
    let mut tried = Vec::new();
    if matches!(target, AppTarget::Android { .. }) {
        let args = attach_args(device, Some(target.app_id()), None);
        match attach_session(project, device, &args, DISCOVERY_TIMEOUT) {
            Ok(mut status) => {
                status["attach_method"] = json!("flutter attach --app-id (discovery)");
                status["pid"] = json!(pid);
                return Ok(status);
            }
            Err(e) => tried.push(format!("discovery with --app-id: {e}")),
        }
    }
    let Some(url) = logged_url() else {
        tried.push("no `Dart VM service is listening` line logged by the app".into());
        return Err(format!(
            "Could not attach to {} (pid {pid}) on {device}: {}",
            target.app_id(),
            tried.join("; ")
        ));
    };
    let args = attach_args(device, None, Some(&url));
    match attach_session(project, device, &args, ATTACH_TIMEOUT) {
        Ok(mut status) => {
            status["attach_method"] = json!(format!(
                "flutter attach --debug-url (URL the app logged: {url})"
            ));
            status["pid"] = json!(pid);
            if !tried.is_empty() {
                status["attach_notes"] = json!(tried);
            }
            Ok(status)
        }
        Err(e) => {
            tried.push(format!("--debug-url {url}: {e}"));
            Err(format!(
                "Could not attach to {} on {device}: {}",
                target.app_id(),
                tried.join("; ")
            ))
        }
    }
}

/// End the project's session without stopping the app (`app.detach`), so
/// the app keeps running, e.g. to be killed and restored by Android.
pub fn detach_app(project: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let mut all = sessions();
    let Some(i) = select(&mut all, project)? else {
        return Ok(None);
    };
    let mut s = all.remove(i);
    drop(all);
    let uri = lock(&s.shared).ws_uri.clone();
    super::mock_tool::on_app_stopping(uri.as_deref());
    if alive(&mut s) {
        let app_id = lock(&s.shared).app_id.clone();
        if let Some(app_id) = app_id {
            let _ = request(
                &mut s,
                "app.detach",
                json!({ "appId": app_id }),
                Duration::from_secs(10),
            );
        }
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && matches!(s.child.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = s.child.kill();
    let _ = s.child.wait();
    forget_record(&s);
    Ok(Some(s.project.clone()))
}

/// Project, device, VM Service URI and log cursor of the session for
/// `project` (or the only one).
pub struct SessionInfo {
    pub project: PathBuf,
    pub device: Option<String>,
    pub uri: Option<String>,
    pub cursor: u64,
}

pub fn session_info(project: Option<&Path>) -> Result<Option<SessionInfo>, String> {
    let mut all = sessions();
    let Some(i) = select(&mut all, project)? else {
        return Ok(None);
    };
    let s = &mut all[i];
    if !alive(s) {
        return Ok(None);
    }
    let shared = lock(&s.shared);
    Ok(Some(SessionInfo {
        project: s.project.clone(),
        device: shared.device_id.clone().or_else(|| s.device.clone()),
        uri: shared.ws_uri.clone(),
        cursor: shared.next_seq,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_prefers_the_debug_url_over_discovery() {
        assert_eq!(
            attach_args("emulator-5554", Some("dev.falcon.p"), None).join(" "),
            "attach --machine -d emulator-5554 --app-id dev.falcon.p"
        );
        assert_eq!(
            attach_args(
                "U",
                Some("dev.falcon.p"),
                Some("http://127.0.0.1:52435/x=/")
            )
            .join(" "),
            "attach --machine -d U --debug-url http://127.0.0.1:52435/x=/"
        );
        assert_eq!(
            attach_args("U", None, None).join(" "),
            "attach --machine -d U"
        );
    }

    /// The events `flutter attach --machine` printed on the emulator: the
    /// same protocol as `flutter run`, so the same parser fills the session.
    #[test]
    fn attach_daemon_output_fills_the_session() {
        let mut s = Shared::default();
        for line in [
            r#"[{"event":"daemon.connected","params":{"version":"0.6.1","pid":55152}}]"#,
            "Waiting for a connection from Flutter on sdk gphone64 arm64...",
            r#"[{"event":"app.start","params":{"appId":"b584","deviceId":"emulator-5554","directory":null,"supportsRestart":true,"launchMode":"attach","mode":"debug"}}]"#,
            r#"[{"event":"app.debugPort","params":{"appId":"b584","port":50361,"wsUri":"ws://127.0.0.1:50361/Eyn1UAP5Tt0=/ws","baseUri":"file:///data/user/0/dev.falcon.falconprobe/code_cache/x/"}}]"#,
            r#"[{"event":"app.started","params":{"appId":"b584"}}]"#,
            r#"[{"id":1,"result":{"code":0,"message":"Reloaded 0 libraries"}}]"#,
        ] {
            super::super::session_state::handle_stdout_line(&mut s, line);
        }
        assert_eq!(s.app_id.as_deref(), Some("b584"));
        assert_eq!(s.device_id.as_deref(), Some("emulator-5554"));
        assert_eq!(
            s.ws_uri.as_deref(),
            Some("ws://127.0.0.1:50361/Eyn1UAP5Tt0=/ws")
        );
        assert!(s.started && !s.stopped);
        assert_eq!(s.responses[&1]["result"]["code"], 0);
    }

    #[test]
    fn attach_refuses_a_project_without_flutter_gracefully() {
        let dir = tempfile::tempdir().unwrap();
        assert!(detach_app(Some(dir.path())).unwrap().is_none());
        assert!(session_info(Some(dir.path())).unwrap().is_none());
    }
}

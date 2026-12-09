//! `flutter run --machine` processes kept alive across MCP calls, one per
//! project.
//!
//! `run_app` starts one and waits for the VM Service URI; later runtime tools
//! pick the session by `path` (or the only one running), `reload` sends real
//! hot reloads through the flutter tool's daemon protocol, and `logs` reads
//! what the app printed. `stop_app` (or the MCP server exiting) stops it.
//! While an app runs, `.falcon-data/runtime/app.json` in its project says how
//! to reach it, so other Falcon processes can attach without this one.

use serde::Deserialize;
use serde_json::{json, Value};

use super::session_state::{handle_stdout_line, lock, logs_since, tail_text, Shared};
pub use super::session_state::{looks_like_error, LogLine};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

struct AppSession {
    child: Child,
    stdin: ChildStdin,
    project: PathBuf,
    device: Option<String>,
    shared: Arc<Mutex<Shared>>,
    next_request: u64,
    started_at: Instant,
}

static SESSIONS: Mutex<Vec<AppSession>> = Mutex::new(Vec::new());

fn sessions() -> MutexGuard<'static, Vec<AppSession>> {
    SESSIONS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The session for `project`, or the only one when no project is given.
/// Several running and no project is an error naming them.
/// Drop sessions whose app has exited, so they don't count as running.
fn retire_stopped(all: &mut Vec<AppSession>) {
    let mut i = 0;
    while i < all.len() {
        if alive(&mut all[i]) {
            i += 1;
        } else {
            let mut s = all.remove(i);
            let _ = s.child.kill();
            let _ = s.child.wait();
            forget_record(&s);
        }
    }
}

/// Remove the session's `app.json`, if it is still this session's.
fn forget_record(s: &AppSession) {
    if let Some(uri) = lock(&s.shared).ws_uri.clone() {
        crate::project_data::clear_running_app_if(&s.project, std::process::id(), &uri);
    }
}

fn select(all: &mut Vec<AppSession>, project: Option<&Path>) -> Result<Option<usize>, String> {
    retire_stopped(all);
    let projects: Vec<&Path> = all.iter().map(|s| s.project.as_path()).collect();
    select_index(&projects, project)
}

fn select_index(projects: &[&Path], project: Option<&Path>) -> Result<Option<usize>, String> {
    if let Some(project) = project {
        return Ok(projects.iter().position(|p| same_dir(p, project)));
    }
    match projects.len() {
        0 => Ok(None),
        1 => Ok(Some(0)),
        _ => Err(format!(
            "Apps are running for several projects ({}); pass `path` to choose one",
            projects
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunAppArgs {
    #[serde(default = "dot")]
    pub path: String,
    #[serde(default)]
    pub device: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub flavor: Option<String>,
    #[serde(default)]
    pub extra_args: Vec<String>,
    #[serde(default = "default_start_timeout")]
    pub timeout_secs: u64,
}

fn dot() -> String {
    ".".to_string()
}

fn default_start_timeout() -> u64 {
    300
}

/// The VM Service URI of the running session for `project` (or the only
/// one), if any.
pub fn current_uri(project: Option<&Path>) -> Result<Option<String>, String> {
    let mut all = sessions();
    let Some(i) = select(&mut all, project)? else {
        return Ok(None);
    };
    let s = &mut all[i];
    if !alive(s) {
        return Ok(None);
    }
    let uri = lock(&s.shared).ws_uri.clone();
    Ok(uri)
}

/// The project directory of the only running session, if exactly one runs.
pub fn current_project() -> Option<PathBuf> {
    let mut all = sessions();
    retire_stopped(&mut all);
    (all.len() == 1).then(|| all[0].project.clone())
}

fn alive(s: &mut AppSession) -> bool {
    matches!(s.child.try_wait(), Ok(None)) && !lock(&s.shared).stopped
}

fn status_json(s: &mut AppSession) -> Value {
    let running = alive(s);
    let (app_id, ws_uri, devtools_uri, log_cursor) = {
        let shared = lock(&s.shared);
        (
            shared.app_id.clone(),
            shared.ws_uri.clone(),
            shared.devtools_uri.clone(),
            shared.next_seq,
        )
    };
    let mut status = json!({
        "running": running,
        "project": s.project.display().to_string(),
        "device": s.device,
        "app_id": app_id,
        "vm_service_uri": ws_uri,
        "uptime_secs": s.started_at.elapsed().as_secs(),
        "log_cursor": log_cursor,
    });
    // Read outside the lock: it reads pubspec.yaml and devtools_options.yaml.
    if let Some(ws) = ws_uri.as_deref() {
        status["devtools"] =
            super::devtools_link::devtools_json(&s.project, devtools_uri.as_deref(), ws);
    }
    status
}

/// Current session status, for the `falcon://session` resource: the
/// session when one runs, or `apps` when several do.
pub fn status() -> Value {
    let mut all = sessions();
    retire_stopped(&mut all);
    match all.len() {
        0 => json!({ "running": false }),
        1 => status_json(&mut all[0]),
        _ => {
            json!({ "running": true, "apps": all.iter_mut().map(status_json).collect::<Vec<_>>() })
        }
    }
}

/// Start the app, or return the session already running for this project.
pub fn run_app(args: RunAppArgs) -> Result<Value, String> {
    let project = PathBuf::from(&args.path);
    if !project.join("pubspec.yaml").is_file() {
        return Err(format!("No pubspec.yaml in {}", project.display()));
    }
    let mut all = sessions();
    if let Some(i) = select(&mut all, Some(&project))? {
        if alive(&mut all[i]) {
            let mut status = status_json(&mut all[i]);
            status["already_running"] = json!(true);
            return Ok(status);
        }
        // A session can look stopped (app.stop, closed stdout) while its
        // `flutter run` is still alive; end it before starting another.
        let mut old = all.remove(i);
        let _ = old.child.kill();
        let _ = old.child.wait();
    }

    let mut cmd = Command::new(crate::program::flutter());
    cmd.arg("run").arg("--machine").current_dir(&project);
    if let Some(device) = &args.device {
        cmd.arg("-d").arg(device);
        if device == "flutter-tester" {
            cmd.arg("--show-test-device");
        }
    }
    if let Some(target) = &args.target {
        cmd.arg("-t").arg(target);
    }
    if let Some(flavor) = &args.flavor {
        cmd.arg("--flavor").arg(flavor);
    }
    cmd.args(&args.extra_args);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Could not start `flutter run` (is Flutter on PATH?): {e}"))?;

    let shared = Arc::new(Mutex::new(Shared::default()));
    spawn_readers(&mut child, &shared);
    let stdin = child.stdin.take().ok_or("No stdin for flutter run")?;
    let mut s = AppSession {
        child,
        stdin,
        project,
        device: args.device.clone(),
        shared,
        next_request: 1,
        started_at: Instant::now(),
    };

    let timeout = Duration::from_secs(args.timeout_secs.clamp(10, 1800));
    if let Err(e) = wait_until_started(&mut s, timeout) {
        let tail = tail_text(&s.shared, 25);
        let _ = s.child.kill();
        let _ = s.child.wait();
        return Err(format!("{e}\nLast output from flutter run:\n{tail}"));
    }
    print_framework_errors(&s.shared);
    let status = status_json(&mut s);
    record_running_app(&s);
    all.push(s);
    Ok(status)
}

/// `flutter run --machine` turns on structured errors, which sends framework
/// exceptions to IDEs as VM Service events instead of printing them. Turn it
/// off so exceptions land in the app output that `logs` reads. Best effort.
fn print_framework_errors(shared: &Mutex<Shared>) {
    let Some(uri) = lock(shared).ws_uri.clone() else {
        return;
    };
    let outcome = super::runtime_tools::run_async("Enabling error output", 10, async {
        let client = super::runtime_tools::connect(&uri).await?;
        client
            .call(
                "ext.flutter.inspector.structuredErrors",
                json!({ "isolateId": client.isolate_id, "enabled": "false" }),
            )
            .await
    });
    if let Err(e) = outcome {
        lock(shared).push(
            "falcon",
            false,
            format!("Could not switch on printed errors: {e}"),
        );
    }
}

/// Write `.falcon-data/runtime/app.json` for the session's project.
fn record_running_app(s: &AppSession) {
    let shared = lock(&s.shared);
    let Some(uri) = shared.ws_uri.clone() else {
        return;
    };
    let app = crate::project_data::RunningApp {
        project: s
            .project
            .canonicalize()
            .unwrap_or_else(|_| s.project.clone())
            .display()
            .to_string(),
        device: s.device.clone(),
        vm_service_uri: uri,
        app_id: shared.app_id.clone(),
        server_pid: std::process::id(),
        started_at_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        falcon_version: env!("CARGO_PKG_VERSION").to_string(),
    };
    drop(shared);
    if let Err(e) = crate::project_data::write_running_app(&s.project, &app) {
        log::warn!(
            "could not record the running app in {}: {e}",
            s.project.display()
        );
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn wait_until_started(s: &mut AppSession, timeout: Duration) -> Result<(), String> {
    let started = Instant::now();
    let mut last_progress: Option<String> = None;
    loop {
        {
            let shared = lock(&s.shared);
            if shared.started && shared.ws_uri.is_some() {
                return Ok(());
            }
            if shared.stopped {
                return Err("flutter run stopped before the app started".to_string());
            }
            if shared.progress != last_progress {
                last_progress = shared.progress.clone();
                if let Some(msg) = &last_progress {
                    super::progress::report(started.elapsed().as_secs_f64(), None, msg);
                }
            }
        }
        if let Ok(Some(status)) = s.child.try_wait() {
            return Err(format!(
                "flutter run exited with {status} before the app started"
            ));
        }
        if started.elapsed() > timeout {
            return Err(format!(
                "The app did not start within {}s",
                timeout.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn spawn_readers(child: &mut Child, shared: &Arc<Mutex<Shared>>) {
    if let Some(out) = child.stdout.take() {
        let shared = Arc::clone(shared);
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                handle_stdout_line(&mut lock(&shared), &line);
            }
            lock(&shared).stopped = true;
        });
    }
    if let Some(err) = child.stderr.take() {
        let shared = Arc::clone(shared);
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                lock(&shared).push("stderr", true, line);
            }
        });
    }
}

/// Send a daemon request and wait for its response.
fn request(
    s: &mut AppSession,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let id = s.next_request;
    s.next_request += 1;
    let payload = json!([{ "id": id, "method": method, "params": params }]);
    writeln!(s.stdin, "{payload}")
        .and_then(|_| s.stdin.flush())
        .map_err(|e| format!("Could not talk to flutter run: {e}"))?;
    let started = Instant::now();
    loop {
        if let Some(resp) = lock(&s.shared).responses.remove(&id) {
            return Ok(resp);
        }
        if !alive(s) {
            return Err("flutter run exited".to_string());
        }
        if started.elapsed() > timeout {
            return Err(format!(
                "{method} got no answer within {}s",
                timeout.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Hot reload (or restart) through the flutter tool, which recompiles the
/// changed sources first. `None` when no session is running.
pub fn hot_reload(project: Option<&Path>, full_restart: bool) -> Option<Result<Value, String>> {
    let mut all = sessions();
    let i = match select(&mut all, project) {
        Ok(Some(i)) => i,
        Ok(None) => return None,
        Err(e) => return Some(Err(e)),
    };
    let s = &mut all[i];
    if !alive(s) {
        return None;
    }
    let app_id = lock(&s.shared).app_id.clone()?;
    let cursor = lock(&s.shared).next_seq;
    let started = Instant::now();
    let params = json!({ "appId": app_id, "fullRestart": full_restart, "pause": false, "reason": "falcon-mcp" });
    Some(
        request(s, "app.restart", params, Duration::from_secs(120)).map(|resp| {
            let result = &resp["result"];
            let success = resp.get("error").is_none() && result["code"].as_i64().unwrap_or(0) == 0;
            let errors: Vec<String> = logs_since(&s.shared, cursor, true, 50)
                .into_iter()
                .map(|l| l.text)
                .collect();
            let raw = result["message"]
                .as_str()
                .or_else(|| resp["error"].as_str());
            let (message, hint) = reload_summary(full_restart, success, raw);
            let mut out = json!({
                "mode": if full_restart { "restart" } else { "reload" },
                "via": "flutter run",
                "success": success,
                "message": message,
                "elapsed_ms": started.elapsed().as_millis() as u64,
                "errors_since_reload": errors,
            });
            if let Some(hint) = hint {
                out["hint"] = json!(hint);
            }
            out
        }),
    )
}

/// The message to report for a reload, and a hint when the result needs one.
/// The flutter tool sends an empty message for a successful restart, and
/// "Reloaded 0 of N libraries" both when nothing changed and when an edit
/// was not picked up, so say which to check.
fn reload_summary(
    full_restart: bool,
    success: bool,
    raw: Option<&str>,
) -> (Option<String>, Option<&'static str>) {
    let raw = raw.map(str::trim).filter(|m| !m.is_empty());
    let message = match raw {
        Some(m) => Some(m.to_string()),
        None if success && full_restart => Some("Hot restart done; app state was reset".into()),
        None if success => Some("Hot reload done".into()),
        None => None,
    };
    let unchanged = raw
        .is_some_and(|m| m.starts_with("Reloaded 0 of") || m.starts_with("Reloaded 0 libraries"));
    let hint = unchanged.then_some(
        "No Dart library changed since the last reload. If you edited code, check the file is saved and belongs to this app's `path`; edits made while run_app was still building are already in the running app.",
    );
    (message, hint)
}

/// App output since `since` (a cursor from a previous call). `None` when no
/// session exists.
pub fn session_logs(
    project: Option<&Path>,
    since: u64,
    errors_only: bool,
    limit: usize,
) -> Option<Result<Value, String>> {
    let mut all = sessions();
    let i = match select(&mut all, project) {
        Ok(Some(i)) => i,
        Ok(None) => return None,
        Err(e) => return Some(Err(e)),
    };
    let s = &all[i];
    let lines = logs_since(&s.shared, since, errors_only, limit);
    let cursor = lock(&s.shared).next_seq;
    Some(Ok(
        json!({ "source": "flutter run", "lines": lines, "next_cursor": cursor }),
    ))
}

/// Stop the app. Returns what happened.
pub fn stop_app(project: Option<&Path>) -> Result<Value, String> {
    let mut all = sessions();
    let Some(i) = select(&mut all, project)? else {
        return Ok(json!({ "stopped": false, "reason": "no app is running" }));
    };
    let mut s = all.remove(i);
    drop(all);
    if alive(&mut s) {
        let app_id = lock(&s.shared).app_id.clone();
        if let Some(app_id) = app_id {
            let _ = request(
                &mut s,
                "app.stop",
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
    Ok(json!({ "stopped": true, "project": s.project.display().to_string() }))
}

/// Called when the MCP server exits so no `flutter run` is left behind.
pub fn shutdown() {
    loop {
        let next = sessions().first().map(|s| s.project.clone());
        let Some(project) = next else { break };
        let _ = stop_app(Some(&project));
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn reload_summary_fills_empty_restart_message_and_flags_zero_libraries() {
        let (m, h) = reload_summary(true, true, Some(""));
        assert_eq!(m.as_deref(), Some("Hot restart done; app state was reset"));
        assert!(h.is_none());
        let (m, h) = reload_summary(false, true, Some("Reloaded 0 of 754 libraries in 54ms."));
        assert_eq!(m.as_deref(), Some("Reloaded 0 of 754 libraries in 54ms."));
        assert!(h.unwrap().contains("No Dart library changed"));
        let (_, h) = reload_summary(false, true, Some("Reloaded 1 of 754 libraries in 80ms."));
        assert!(h.is_none());
        assert_eq!(reload_summary(false, false, None), (None, None));
    }

    use super::*;

    #[test]
    fn sessions_are_chosen_by_project_and_ambiguity_is_refused() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let both = [a.path(), b.path()];
        assert_eq!(select_index(&both, Some(b.path())), Ok(Some(1)));
        assert_eq!(select_index(&both, Some(Path::new("/elsewhere"))), Ok(None));
        let err = select_index(&both, None).unwrap_err();
        assert!(err.contains("pass `path`"), "{err}");
        assert_eq!(select_index(&both[..1], None), Ok(Some(0)));
        assert_eq!(select_index(&[], None), Ok(None));
    }

    #[test]
    fn run_app_rejects_a_directory_without_pubspec() {
        let dir = tempfile::tempdir().unwrap();
        let args = RunAppArgs {
            path: dir.path().display().to_string(),
            device: None,
            target: None,
            flavor: None,
            extra_args: vec![],
            timeout_secs: 10,
        };
        assert!(run_app(args).unwrap_err().contains("pubspec.yaml"));
    }
}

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

mod daemon;
mod launch;

pub use daemon::hot_reload;
use daemon::*;
pub use launch::run_app;
use launch::*;

struct AppSession {
    child: Child,
    stdin: ChildStdin,
    project: PathBuf,
    device: Option<String>,
    shared: Arc<Mutex<Shared>>,
    next_request: u64,
    started_at: Instant,
    last_reload: Option<LastReload>,
}

/// The outcome of the last `reload`, for `preflight`.
struct LastReload {
    ok: bool,
    full_restart: bool,
    at: Instant,
    message: Option<String>,
    /// Log cursor when the reload was sent.
    cursor: u64,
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
    /// Friendly permission names to grant on the device (see
    /// `runtime::native::permissions::PERMISSIONS`).
    #[serde(default)]
    pub permissions: Vec<String>,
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

/// The device id of the only running session: the one `flutter run`
/// reported, else the one `run_app` was given.
pub fn current_device() -> Option<String> {
    let mut all = sessions();
    retire_stopped(&mut all);
    if all.len() != 1 {
        return None;
    }
    let s = &all[0];
    let reported = lock(&s.shared).device_id.clone();
    reported.or_else(|| s.device.clone())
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
    let (device_id, app_id, ws_uri, devtools_uri, log_cursor) = {
        let shared = lock(&s.shared);
        (
            shared.device_id.clone(),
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
        "device_id": device_id,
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

/// The session as `preflight` reports it: `project`'s, else the only one
/// running. `None` when there is none to report.
pub fn preflight_snapshot(
    project: Option<&Path>,
) -> Option<crate::runtime::preflight::SessionSnapshot> {
    let mut all = sessions();
    let i = match select(&mut all, project) {
        Ok(Some(i)) => i,
        _ if all.len() == 1 => 0,
        _ => return None,
    };
    let s = &mut all[i];
    let running = alive(s);
    let errors_since = s.last_reload.as_ref().map_or(0, |r| r.cursor);
    let (recent_errors, last_error) =
        super::session_state::error_summary_since(&s.shared, errors_since);
    let shared = lock(&s.shared);
    Some(crate::runtime::preflight::SessionSnapshot {
        running,
        project: s.project.clone(),
        device: s.device.clone().or_else(|| shared.device_id.clone()),
        uptime_secs: s.started_at.elapsed().as_secs(),
        vm_service_uri: shared.ws_uri.clone(),
        log_cursor: shared.next_seq,
        last_reload: s
            .last_reload
            .as_ref()
            .map(|r| crate::runtime::preflight::ReloadSummary {
                ok: r.ok,
                mode: if r.full_restart { "restart" } else { "reload" }.into(),
                secs_ago: r.at.elapsed().as_secs(),
                message: r.message.clone(),
            }),
        recent_errors,
        errors_since,
        last_error: last_error.map(|e| crate::runtime::preflight::clip(&e, 160)),
    })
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
    // Unhook a mock server from this app while it can still be reached.
    let uri = lock(&s.shared).ws_uri.clone();
    super::mock_tool::on_app_stopping(uri.as_deref());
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
mod tests;

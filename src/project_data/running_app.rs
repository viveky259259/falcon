//! The running-app record: `runtime/app.json`.

use super::*;

/// The app a Falcon MCP server is running for a project, written to
/// `runtime/app.json` while it runs so other Falcon processes can attach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningApp {
    pub project: String,
    pub device: Option<String>,
    pub vm_service_uri: String,
    pub app_id: Option<String>,
    /// The `falcon-mcp` process that owns the app; the app stops with it.
    pub server_pid: u32,
    pub started_at_unix: u64,
    pub falcon_version: String,
}

pub(super) fn running_app_file(project: &Path) -> PathBuf {
    data_dir(project).join("runtime").join("app.json")
}

/// An exclusive lock on the project's running-app record, held across
/// processes until dropped, so a read-then-delete can't remove a record
/// another server wrote in between.
pub(super) fn lock_running_app(project: &Path) -> io::Result<std::fs::File> {
    let dir = ensure(project, "runtime")?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("app.json.lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// Under the lock, remove the record only if it still `matches`.
pub(super) fn remove_record_if(project: &Path, matches: impl Fn(&RunningApp) -> bool) {
    let Ok(_lock) = lock_running_app(project) else {
        return;
    };
    let path = running_app_file(project);
    let still = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<RunningApp>(&t).ok());
    if still.is_some_and(|r| matches(&r)) {
        let _ = std::fs::remove_file(path);
    }
}

/// Record the running app for `project`.
pub fn write_running_app(project: &Path, app: &RunningApp) -> io::Result<()> {
    let _lock = lock_running_app(project)?;
    let json = serde_json::to_string_pretty(app).map_err(io::Error::other)?;
    // Write a temp file and rename it over the record, so a concurrent reader
    // never sees a half-written one.
    let file = running_app_file(project);
    let tmp = file.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &file)
}

/// Forget the running app for `project` only if the record still describes
/// `app`: another server may have started the project since and rewritten it.
pub fn clear_running_app_if(project: &Path, server_pid: u32, vm_service_uri: &str) {
    remove_record_if(project, |r| {
        r.server_pid == server_pid && r.vm_service_uri == vm_service_uri
    });
}

/// Forget the running app for `project` (stopped, or its server exited).
pub fn clear_running_app(project: &Path) {
    let Ok(_lock) = lock_running_app(project) else {
        return;
    };
    let _ = std::fs::remove_file(running_app_file(project));
}

/// The running app recorded for `project`, if its server is still alive.
/// A record left by a server that exited is removed.
pub fn read_running_app(project: &Path) -> Option<RunningApp> {
    let text = std::fs::read_to_string(running_app_file(project)).ok()?;
    let app: RunningApp = serde_json::from_str(&text).ok()?;
    if process_alive(app.server_pid) {
        Some(app)
    } else {
        // Only this stale record: another server may have replaced it since.
        remove_record_if(project, |r| r == &app);
        None
    }
}

#[cfg(unix)]
pub(super) fn process_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(not(unix))]
pub(super) fn process_alive(_pid: u32) -> bool {
    // No cheap check without extra dependencies; connecting will fail
    // clearly if the app is gone.
    true
}

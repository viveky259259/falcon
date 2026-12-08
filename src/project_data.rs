//! Where Falcon keeps a project's data: `<project>/.falcon-data/`.
//!
//! Everything Falcon learns or produces about a project lives with that
//! project, so one Falcon (CLI, MCP server or LSP) can serve many projects
//! and none of them depends on a Falcon process remembering anything: a new
//! process, another agent session or a teammate finds it all in the folder.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

/// The data folder's name inside a project.
pub const DATA_DIR: &str = ".falcon-data";

/// Files Falcon may rewrite at any time; the data folder's own
/// `.gitignore` keeps them out of version control.
const VOLATILE: &[&str] = &["cache/", "runtime/"];

const README: &str = "# .falcon-data\n\n\
Falcon's data for this project. Falcon keeps nothing about a project anywhere else, \
so any Falcon process (CLI, MCP server, LSP) or agent session can pick up from here.\n\n\
| Path | What |\n|---|---|\n\
| `sessions/` | Recorded MCP sessions (`falcon x session report .` renders one) |\n\
| `runtime/app.json` | The app a Falcon server is running for this project, so other processes can attach |\n\
| `cache/` | Caches (lint results); safe to delete |\n\
| `project-graph.json` | The project graph from the last `falcon check` |\n\
| `history.json`, `*-history.json` | Score, perf and fix history for trends |\n\n\
`cache/` and `runtime/` are ignored by the `.gitignore` here. Commit the rest if your team \
wants shared history, or ignore the whole folder.\n";

/// The project root for `start` (a file or folder): the nearest ancestor,
/// `start` included, that holds a `pubspec.yaml`.
pub fn project_root(start: &Path) -> Option<PathBuf> {
    // Start from the nearest part of the path that exists (a file being
    // created may not yet), as a folder, resolved like the filesystem does.
    let mut dir = start.to_path_buf();
    while !dir.exists() {
        if !dir.pop() {
            return None;
        }
    }
    if dir.is_file() {
        dir.pop();
    }
    let dir = dir.canonicalize().unwrap_or(dir);
    dir.ancestors()
        .find(|d| d.join("pubspec.yaml").is_file())
        .map(Path::to_path_buf)
}

/// `<project>/.falcon-data`.
pub fn data_dir(project: &Path) -> PathBuf {
    project.join(DATA_DIR)
}

/// Create the data folder (and `sub` inside it) if needed, with a README
/// and a `.gitignore` for the volatile parts. Returns `<data>/<sub>`.
pub fn ensure(project: &Path, sub: &str) -> io::Result<PathBuf> {
    let data = data_dir(project);
    let target = data.join(sub);
    std::fs::create_dir_all(&target)?;
    let readme = data.join("README.md");
    if !readme.exists() {
        std::fs::write(readme, README)?;
    }
    // Keep the user's entries; add any of ours that are missing (a newer
    // Falcon may ignore more folders than the one that wrote the file).
    let ignore = data.join(".gitignore");
    let existing = std::fs::read_to_string(&ignore).unwrap_or_default();
    let missing: Vec<&str> = VOLATILE
        .iter()
        .copied()
        .filter(|entry| !existing.lines().any(|l| l.trim() == *entry))
        .collect();
    if !missing.is_empty() {
        let mut text = existing;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&(missing.join("\n") + "\n"));
        std::fs::write(ignore, text)?;
    }
    Ok(target)
}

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

fn running_app_file(project: &Path) -> PathBuf {
    data_dir(project).join("runtime").join("app.json")
}

/// Record the running app for `project`.
pub fn write_running_app(project: &Path, app: &RunningApp) -> io::Result<()> {
    ensure(project, "runtime")?;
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
    let path = running_app_file(project);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let Ok(record) = serde_json::from_str::<RunningApp>(&text) else {
        return;
    };
    if record.server_pid == server_pid && record.vm_service_uri == vm_service_uri {
        let _ = std::fs::remove_file(path);
    }
}

/// Forget the running app for `project` (stopped, or its server exited).
pub fn clear_running_app(project: &Path) {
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
        clear_running_app(project);
        None
    }
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(not(unix))]
fn process_alive(_pid: u32) -> bool {
    // No cheap check without extra dependencies; connecting will fail
    // clearly if the app is gone.
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pubspec.yaml"), "name: demo\n").unwrap();
        std::fs::create_dir_all(dir.path().join("lib/src")).unwrap();
        std::fs::write(dir.path().join("lib/src/a.dart"), "").unwrap();
        dir
    }

    #[test]
    fn root_is_the_nearest_pubspec_from_a_file_or_folder() {
        let p = project();
        let root = p.path().canonicalize().unwrap();
        assert_eq!(
            project_root(&p.path().join("lib/src/a.dart")),
            Some(root.clone())
        );
        assert_eq!(project_root(&p.path().join("lib")), Some(root));
        assert_eq!(project_root(Path::new("/")), None);
    }

    #[test]
    fn ensure_writes_readme_and_ignores_volatile_folders_once() {
        let p = project();
        let sessions = ensure(p.path(), "sessions").unwrap();
        assert!(sessions.is_dir());
        let ignore = std::fs::read_to_string(p.path().join(".falcon-data/.gitignore")).unwrap();
        assert!(ignore.contains("cache/") && ignore.contains("runtime/"));
        std::fs::write(p.path().join(".falcon-data/README.md"), "mine").unwrap();
        ensure(p.path(), "cache").unwrap();
        assert_eq!(
            std::fs::read_to_string(p.path().join(".falcon-data/README.md")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn ensure_adds_missing_ignore_entries_and_keeps_the_users() {
        let p = project();
        std::fs::create_dir_all(p.path().join(".falcon-data")).unwrap();
        std::fs::write(p.path().join(".falcon-data/.gitignore"), "mine/\ncache/").unwrap();
        ensure(p.path(), "x").unwrap();
        let ignore = std::fs::read_to_string(p.path().join(".falcon-data/.gitignore")).unwrap();
        assert!(ignore.starts_with("mine/\ncache/\n"), "{ignore}");
        assert_eq!(ignore.matches("cache/").count(), 1);
        assert!(ignore.contains("runtime/"));
    }

    #[test]
    fn clearing_leaves_another_servers_record_alone() {
        let p = project();
        let app = RunningApp {
            project: p.path().display().to_string(),
            device: None,
            vm_service_uri: "ws://b".into(),
            app_id: None,
            server_pid: std::process::id(),
            started_at_unix: 1,
            falcon_version: "t".into(),
        };
        write_running_app(p.path(), &app).unwrap();
        clear_running_app_if(p.path(), std::process::id(), "ws://a");
        assert!(
            read_running_app(p.path()).is_some(),
            "a different app's record is kept"
        );
        clear_running_app_if(p.path(), std::process::id(), "ws://b");
        assert!(read_running_app(p.path()).is_none());
    }

    #[test]
    fn running_app_round_trips_and_stale_records_are_dropped() {
        let p = project();
        let mut app = RunningApp {
            project: p.path().display().to_string(),
            device: Some("macos".into()),
            vm_service_uri: "ws://127.0.0.1:1/ws".into(),
            app_id: Some("a1".into()),
            server_pid: std::process::id(),
            started_at_unix: 1,
            falcon_version: "test".into(),
        };
        write_running_app(p.path(), &app).unwrap();
        assert_eq!(read_running_app(p.path()), Some(app.clone()));
        clear_running_app(p.path());
        assert_eq!(read_running_app(p.path()), None);

        app.server_pid = u32::MAX - 1; // no such process
        write_running_app(p.path(), &app).unwrap();
        if cfg!(unix) {
            assert_eq!(read_running_app(p.path()), None);
            assert!(!running_app_file(p.path()).exists());
        }
    }
}

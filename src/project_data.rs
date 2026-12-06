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
const VOLATILE: &[&str] = &["cache/", "runtime/", "outputs/"];

const README: &str = "# .falcon-data\n\n\
Falcon's data for this project. Falcon keeps nothing about a project anywhere else, \
so any Falcon process (CLI, MCP server, LSP) or agent session can pick up from here.\n\n\
| Path | What |\n|---|---|\n\
| `sessions/` | Recorded MCP sessions (`falcon x session report .` renders one) |\n\
| `runtime/app.json` | The app a Falcon server is running for this project, so other processes can attach |\n\
| `cache/` | Caches (lint results); safe to delete |\n\
| `outputs/<kind>/` | Screenshots, journeys, verify evidence and reports, newest kept per kind; `outputs/index.jsonl` lists them (`falcon x outputs list`) |\n\
| `project-graph.json` | The project graph from the last `falcon check` |\n\
| `history.json`, `*-history.json` | Score, perf and fix history for trends |\n\n\
`cache/`, `runtime/` and `outputs/` are ignored by the `.gitignore` here. Commit the rest if your team \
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

/// Kinds of output and how many of each are kept (older ones are pruned
/// when a new one is recorded).
pub const OUTPUT_KINDS: &[(&str, usize)] = &[
    ("screenshots", 200),
    ("journeys", 30),
    ("verify", 30),
    ("reports", 50),
];

/// One output Falcon produced for a project, as listed in `outputs/index.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputRecord {
    pub kind: String,
    /// Relative to the project.
    pub path: String,
    pub created_unix: u64,
    /// What produced it, e.g. `mcp:screenshot` or `cli:check`.
    pub tool: String,
}

fn outputs_dir(project: &Path) -> PathBuf {
    data_dir(project).join("outputs")
}

/// `YYYYMMDD-HHMMSS-mmm` in UTC, sortable and safe in file names.
fn stamp(now: std::time::SystemTime) -> String {
    let d = now
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = d.as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}-{:03}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60,
        d.subsec_millis()
    )
}

fn safe_label(label: &str) -> String {
    let cleaned: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('-');
    if cleaned.is_empty() {
        "output".to_string()
    } else {
        cleaned.chars().take(60).collect()
    }
}

/// A new path for an output of `kind` in `project`:
/// `.falcon-data/outputs/<kind>/<timestamp>-<label>[.<ext>]`. The parent
/// folder is created; the path itself is not (some tools want a new folder).
pub fn output_path(project: &Path, kind: &str, label: &str, ext: &str) -> io::Result<PathBuf> {
    let dir = ensure(project, &format!("outputs/{kind}"))?;
    let name = format!(
        "{}-{}",
        stamp(std::time::SystemTime::now()),
        safe_label(label)
    );
    Ok(if ext.is_empty() {
        dir.join(name)
    } else {
        dir.join(format!("{name}.{ext}"))
    })
}

/// Add `path` to `outputs/index.jsonl` and prune `kind` to its limit.
pub fn record_output(project: &Path, kind: &str, path: &Path, tool: &str) {
    let rel = path
        .strip_prefix(project)
        .unwrap_or(path)
        .display()
        .to_string();
    let record = OutputRecord {
        kind: kind.to_string(),
        path: rel,
        created_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        tool: tool.to_string(),
    };
    let index = outputs_dir(project).join("index.jsonl");
    if let Ok(line) = serde_json::to_string(&record) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&index)
        {
            // One write per record, so concurrent appends don't interleave.
            let _ = f.write_all(format!("{line}\n").as_bytes());
        }
    }
    let keep = OUTPUT_KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or(50, |(_, n)| *n);
    prune_kind_except(project, kind, keep, Some(path));
}

/// Outputs that still exist, newest first, optionally of one kind.
pub fn list_outputs(project: &Path, kind: Option<&str>) -> Vec<OutputRecord> {
    let text =
        std::fs::read_to_string(outputs_dir(project).join("index.jsonl")).unwrap_or_default();
    let mut records: Vec<OutputRecord> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .filter(|r: &OutputRecord| kind.is_none_or(|k| r.kind == k))
        .filter(|r| project.join(&r.path).exists())
        .collect();
    records.reverse();
    records
}

/// Delete all but the newest `keep` outputs of `kind`. Returns how many went.
/// What [`prune_kind`] did.
#[derive(Debug, Default)]
pub struct Pruned {
    pub removed: usize,
    /// Outputs that could not be deleted, with why.
    pub failed: Vec<(PathBuf, String)>,
}

/// Whether `name` starts with the timestamp Falcon gives its own outputs
/// (`YYYYMMDD-HHMMSS-mmm-`). Only those are pruned: an output a caller named
/// explicitly is never deleted, whatever its name sorts as.
fn falcon_named(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() > 20
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'-'
        && b[9..15].iter().all(u8::is_ascii_digit)
        && b[15] == b'-'
        && b[16..19].iter().all(u8::is_ascii_digit)
        && b[19] == b'-'
}

/// Delete all but the newest `keep` of Falcon's own outputs of `kind`.
pub fn prune_kind(project: &Path, kind: &str, keep: usize) -> Pruned {
    prune_kind_except(project, kind, keep, None)
}

fn prune_kind_except(project: &Path, kind: &str, keep: usize, protect: Option<&Path>) -> Pruned {
    let mut result = Pruned::default();
    let dir = outputs_dir(project).join(kind);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return result;
    };
    // Falcon's names start with a sortable timestamp, so name order is age order.
    let mut names: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| falcon_named(&n.to_string_lossy()))
        })
        .filter(|p| protect.is_none_or(|keep_me| !same_file(p, keep_me)))
        .collect();
    names.sort();
    let excess = names
        .len()
        .saturating_sub(keep.saturating_sub(usize::from(protect.is_some())));
    for old in names.into_iter().take(excess) {
        let gone = if old.is_dir() {
            std::fs::remove_dir_all(&old)
        } else {
            std::fs::remove_file(&old)
        };
        match gone {
            Ok(()) => result.removed += 1,
            Err(e) => result.failed.push((old, e.to_string())),
        }
    }
    result
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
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
    fn stamps_are_utc_and_sortable() {
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_796_550_015_123);
        assert_eq!(stamp(t), "20261206-094015-123");
        assert_eq!(stamp(std::time::UNIX_EPOCH), "19700101-000000-000");
    }

    #[test]
    fn outputs_are_placed_indexed_listed_and_pruned() {
        let p = project();
        let shot = output_path(p.path(), "screenshots", "after tap!", "png").unwrap();
        assert!(shot.starts_with(p.path().join(".falcon-data/outputs/screenshots")));
        assert!(shot
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("-after-tap.png"));
        std::fs::write(&shot, b"png").unwrap();
        record_output(p.path(), "screenshots", &shot, "mcp:screenshot");
        let listed = list_outputs(p.path(), Some("screenshots"));
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].tool, "mcp:screenshot");
        assert!(!listed[0].path.starts_with('/'));
        for i in 0..4 {
            std::fs::write(
                p.path().join(format!(
                    ".falcon-data/outputs/screenshots/2000010{i}-000000-000-x.png"
                )),
                b"",
            )
            .unwrap();
        }
        // A name the caller chose, which sorts first: never pruned.
        let manual = p
            .path()
            .join(".falcon-data/outputs/screenshots/000-manual.png");
        std::fs::write(&manual, b"").unwrap();
        let pruned = prune_kind(p.path(), "screenshots", 2);
        assert_eq!(pruned.removed, 3);
        assert!(pruned.failed.is_empty());
        assert!(shot.exists(), "the newest is kept");
        assert!(manual.exists(), "explicitly named outputs are kept");
        let ignore = std::fs::read_to_string(p.path().join(".falcon-data/.gitignore")).unwrap();
        assert!(ignore.contains("outputs/"));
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

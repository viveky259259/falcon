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
    // Bytes, not text: a file that isn't UTF-8 is kept as it is.
    let existing = match std::fs::read(&ignore) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let lines = String::from_utf8_lossy(&existing);
    let missing: Vec<&str> = VOLATILE
        .iter()
        .copied()
        .filter(|entry| !lines.lines().any(|l| l.trim() == *entry))
        .collect();
    if !missing.is_empty() {
        let mut bytes = existing;
        if !bytes.is_empty() && !bytes.ends_with(b"\n") {
            bytes.push(b'\n');
        }
        bytes.extend_from_slice((missing.join("\n") + "\n").as_bytes());
        std::fs::write(ignore, bytes)?;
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

/// An exclusive lock on the project's running-app record, held across
/// processes until dropped, so a read-then-delete can't remove a record
/// another server wrote in between.
fn lock_running_app(project: &Path) -> io::Result<std::fs::File> {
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
fn remove_record_if(project: &Path, matches: impl Fn(&RunningApp) -> bool) {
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
    /// Falcon chose the path (via [`output_path`]), so it may prune it.
    /// Outputs written where a caller asked are never pruned.
    #[serde(default)]
    pub managed: bool,
    /// For a managed output, what it held when recorded (see
    /// [`fingerprint`]). It is pruned only while it still holds exactly
    /// that, so nothing added or changed later is ever deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contents: Option<Vec<String>>,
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
/// `managed` says Falcon chose the path; only such outputs are ever pruned.
/// If the record can't be written, nothing is pruned and the error returned:
/// a missing record could be a missing pin.
pub fn record_output(
    project: &Path,
    kind: &str,
    path: &Path,
    tool: &str,
    managed: bool,
) -> io::Result<()> {
    let keep = OUTPUT_KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or(50, |(_, n)| *n);
    record_output_keeping(project, kind, path, tool, managed, keep)
}

/// [`record_output`], pruning `kind` to `keep`.
fn record_output_keeping(
    project: &Path,
    kind: &str,
    path: &Path,
    tool: &str,
    managed: bool,
    keep: usize,
) -> io::Result<()> {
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
        managed,
        contents: if managed { fingerprint(path) } else { None },
    };
    // A new managed output takes a slot only if it could itself be pruned
    // later (its contents confirmed); an explicit pin, or an output that
    // can't be confirmed, doesn't push out an older one.
    let takes_slot = record.contents.is_some();
    let index = outputs_dir(project).join("index.jsonl");
    let line = serde_json::to_string(&record).map_err(io::Error::other)?;
    // Recording and pruning are one step under the outputs lock, so a prune
    // never runs between reading the index and a pin landing in it.
    let _lock = lock_outputs(project)?;
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&index)?;
        // A failed write may have left part of a line: start on a new one,
        // so this record never merges into it. (The fragment stays, and
        // stops pruning until it's removed: it may have been a pin.)
        let lead = if ends_mid_line(&index)? { "\n" } else { "" };
        // One write per record, so concurrent appends don't interleave.
        f.write_all(format!("{lead}{line}\n").as_bytes())?;
    }
    prune_kind_except(project, kind, keep, Some(path), takes_slot);
    Ok(())
}

/// Record `path` in the output index of the project it belongs to, if it
/// lies inside that project's `.falcon-data`. Paths elsewhere are the
/// caller's own and are left out of the index (nothing prunes them).
pub fn record_output_at(path: &Path, kind: &str, tool: &str, managed: bool) -> io::Result<()> {
    // project_root is canonical, so compare (and record) the path resolved
    // the same way; a relative path would otherwise never match.
    let resolved = resolve_folder(path)?;
    // The project is found from the folder, not by following a final link.
    match resolved.parent().and_then(project_root) {
        Some(root) if resolved.starts_with(data_dir(&root)) => {
            record_output(&root, kind, &resolved, tool, managed)
        }
        _ => Ok(()),
    }
}

/// `path` with its folder made canonical but its last part kept as given:
/// a symlink the caller chose stays that symlink, not where it points.
///
/// Always absolute: folders that don't exist yet are appended to their
/// nearest existing (canonical) ancestor, so a new path inside
/// `.falcon-data` is still recognised and pinned.
/// Fails if that can't be done (no current directory, an unreadable
/// ancestor): callers pinning a path must then not write to it.
fn resolve_folder(path: &Path) -> io::Result<PathBuf> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let (Some(name), Some(parent)) = (abs.file_name(), abs.parent()) else {
        return Ok(abs);
    };
    let mut base = parent.to_path_buf();
    let mut missing = Vec::new();
    while !base.exists() {
        match base.file_name() {
            Some(part) => missing.push(part.to_os_string()),
            None => break,
        }
        if !base.pop() {
            break;
        }
    }
    let mut out = base.canonicalize()?;
    out.extend(missing.iter().rev());
    out.push(name);
    Ok(out)
}

/// [`resolve_folder`] for comparisons, where the path as given will do.
fn resolved_or_given(path: &Path) -> PathBuf {
    resolve_folder(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Pin a path the caller chose, *before* anything is written there: once
/// this returns `Ok` no prune can delete it (or a Falcon folder holding it).
/// On `Err` the caller must not write, since the output would be unprotected.
/// Paths outside the project's `.falcon-data` need no pin.
pub fn pin_output_at(path: &Path, kind: &str, tool: &str) -> io::Result<()> {
    record_output_at(path, kind, tool, false)
}

/// Outputs that still exist, newest first, optionally of one kind.
pub fn list_outputs(project: &Path, kind: Option<&str>) -> Vec<OutputRecord> {
    let mut records: Vec<OutputRecord> = read_index(project)
        .into_iter()
        .filter(|r| kind.is_none_or(|k| r.kind == k))
        .filter(|r| project.join(&r.path).exists())
        .collect();
    records.reverse();
    records
}

fn read_index(project: &Path) -> Vec<OutputRecord> {
    std::fs::read(outputs_dir(project).join("index.jsonl"))
        .map(|bytes| index_lines(&bytes).filter_map(|(_, r)| r.ok()).collect())
        .unwrap_or_default()
}

/// Each non-blank line of the index, decoded on its own (so a damaged line,
/// even one cut mid-character, doesn't hide the rest), with its number.
fn index_lines(bytes: &[u8]) -> impl Iterator<Item = (usize, Result<OutputRecord, ()>)> + '_ {
    bytes
        .split(|b| *b == b'\n')
        .enumerate()
        .filter(|(_, line)| !line.iter().all(u8::is_ascii_whitespace))
        .map(|(n, line)| {
            let record = std::str::from_utf8(line)
                .ok()
                .and_then(|l| serde_json::from_str(l).ok())
                .ok_or(());
            (n + 1, record)
        })
}

/// The index, or why it can't be trusted for pruning: any line that isn't
/// a whole record (a partial write, say) might have been a pin.
fn read_index_strict(project: &Path) -> Result<Vec<OutputRecord>, String> {
    let file = outputs_dir(project).join("index.jsonl");
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    let mut records = Vec::new();
    for (n, record) in index_lines(&bytes) {
        match record {
            Ok(r) => records.push(r),
            Err(()) => {
                return Err(format!(
                    "line {n} of the index isn't a whole record (an interrupted write?); \
                     nothing pruned until it is fixed or removed"
                ))
            }
        }
    }
    Ok(records)
}

/// Whether `file` is non-empty and doesn't end with a newline.
fn ends_mid_line(file: &Path) -> io::Result<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = match std::fs::File::open(file) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if f.metadata()?.len() == 0 {
        return Ok(false);
    }
    f.seek(SeekFrom::End(-1))?;
    let mut last = [0u8; 1];
    f.read_exact(&mut last)?;
    Ok(last[0] != b'\n')
}

/// What [`prune_kind`] did.
#[derive(Debug, Default)]
pub struct Pruned {
    pub removed: usize,
    /// Outputs that could not be deleted, with why.
    pub failed: Vec<(PathBuf, String)>,
}

/// Delete all but the newest `keep` of Falcon's own outputs of `kind`.
pub fn prune_kind(project: &Path, kind: &str, keep: usize) -> Pruned {
    match lock_outputs(project) {
        Ok(_lock) => prune_kind_except(project, kind, keep, None, false),
        Err(e) => Pruned {
            removed: 0,
            failed: vec![(outputs_dir(project), format!("could not lock outputs: {e}"))],
        },
    }
}

/// The exclusive lock, across processes, that recording and pruning take.
fn lock_outputs(project: &Path) -> io::Result<std::fs::File> {
    let dir = ensure(project, "outputs")?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("index.lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// Prune only what the index says Falcon placed itself (`managed`), directly
/// in `outputs/<kind>/`, oldest first. Never the `protect`ed path, nor
/// anything that contains it or another output a caller placed explicitly.
fn prune_kind_except(
    project: &Path,
    kind: &str,
    keep: usize,
    protect: Option<&Path>,
    protect_takes_slot: bool,
) -> Pruned {
    let mut result = Pruned::default();
    let dir = outputs_dir(project).join(kind);
    // Pins live in the index: if it can't be written, a pin may be missing,
    // so prune nothing.
    let index_file = outputs_dir(project).join("index.jsonl");
    match std::fs::OpenOptions::new().append(true).open(&index_file) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return result,
        Err(e) => {
            result.failed.push((
                index_file,
                format!("index not writable, nothing pruned: {e}"),
            ));
            return result;
        }
    }
    let index = match read_index_strict(project) {
        Ok(index) => index,
        Err(why) => {
            result.failed.push((index_file, why));
            return result;
        }
    };
    let explicit: Vec<PathBuf> = index
        .iter()
        .filter(|r| !r.managed)
        .map(|r| project.join(&r.path))
        .collect();
    let holds = |pins: &[PathBuf], p: &Path| pins.iter().any(|q| same_file(p, q) || inside(q, p));
    // The protected output takes a slot only if, like any candidate, it
    // could be pruned later: in this kind's folder and holding no pin.
    let protect_takes_slot = protect_takes_slot
        && protect.is_some_and(|p| p.parent() == Some(dir.as_path()) && !holds(&explicit, p));
    let pinned: Vec<PathBuf> = explicit
        .iter()
        .cloned()
        .chain(protect.map(Path::to_path_buf))
        .collect();
    let holds_pinned = |p: &Path| holds(&pinned, p);
    let managed: Vec<&OutputRecord> = index
        .iter()
        .filter(|r| r.managed && r.kind == kind)
        .collect();
    let mut candidates: Vec<PathBuf> = Vec::new();
    for r in &managed {
        let p = project.join(&r.path);
        if candidates.contains(&p) || p.parent() != Some(dir.as_path()) || !p.exists() {
            continue;
        }
        // Prune it only while it holds exactly what its latest record saw:
        // anything added or changed since was put there by someone else,
        // whether or not that was recorded (an index write may have failed).
        let latest = managed.iter().rev().find(|o| o.path == r.path).unwrap_or(r);
        let unchanged = latest.contents.is_some() && latest.contents == fingerprint(&p);
        if unchanged && !holds_pinned(&p) {
            candidates.push(p);
        }
    }
    // Index order is age order.
    let excess = candidates
        .len()
        .saturating_sub(keep.saturating_sub(usize::from(protect_takes_slot)));
    for old in candidates.into_iter().take(excess) {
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

/// Every entry under `path` (itself included) as `relative|size|mtime_ns`,
/// sorted. `None` if anything can't be read or is a link (never followed).
fn fingerprint(path: &Path) -> Option<Vec<String>> {
    fn walk(root: &Path, path: &Path, out: &mut Vec<String>) -> Option<()> {
        let meta = std::fs::symlink_metadata(path).ok()?;
        // Falcon never puts links in its outputs: one there was added by
        // someone, so the output can't be confirmed as Falcon's and is kept.
        if meta.file_type().is_symlink() {
            return None;
        }
        let mtime = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos();
        let rel = path.strip_prefix(root).ok()?.display().to_string();
        out.push(format!("{rel}|{}|{mtime}", meta.len()));
        if meta.is_dir() {
            for entry in std::fs::read_dir(path).ok()? {
                walk(root, &entry.ok()?.path(), out)?;
            }
        }
        Some(())
    }
    let mut out = Vec::new();
    walk(path, path, &mut out)?;
    out.sort();
    Some(out)
}

/// Whether `path` lies inside the folder `dir`.
fn inside(path: &Path, dir: &Path) -> bool {
    let (p, d) = (resolved_or_given(path), resolved_or_given(dir));
    p != d && p.starts_with(d)
}

fn same_file(a: &Path, b: &Path) -> bool {
    resolved_or_given(a) == resolved_or_given(b)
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
        record_output(p.path(), "screenshots", &shot, "mcp:screenshot", true).unwrap();
        let listed = list_outputs(p.path(), Some("screenshots"));
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].tool, "mcp:screenshot");
        assert!(listed[0].managed);
        assert!(!listed[0].path.starts_with('/'));
        let mut older = Vec::new();
        for i in 0..3 {
            let f = output_path(p.path(), "screenshots", &format!("n{i}"), "png").unwrap();
            std::fs::write(&f, b"").unwrap();
            record_output(p.path(), "screenshots", &f, "mcp:screenshot", true).unwrap();
            older.push(f);
        }
        // Named by a caller, timestamp-shaped and older than everything:
        // never pruned, and neither is a file nobody recorded.
        let dir = p.path().join(".falcon-data/outputs/screenshots");
        let explicit = dir.join("20000101-000000-000-mine.png");
        std::fs::write(&explicit, b"").unwrap();
        record_output(p.path(), "screenshots", &explicit, "mcp:screenshot", false).unwrap();
        let unknown = dir.join("20000102-000000-000-x.png");
        std::fs::write(&unknown, b"").unwrap();
        let pruned = prune_kind(p.path(), "screenshots", 2);
        assert_eq!(pruned.removed, 2, "{pruned:?}");
        assert!(pruned.failed.is_empty());
        assert!(
            !shot.exists() && !older[0].exists(),
            "the oldest managed go"
        );
        assert!(
            older[1].exists() && older[2].exists(),
            "the newest are kept"
        );
        assert!(explicit.exists(), "explicit outputs are kept");
        assert!(unknown.exists(), "unrecorded files are kept");
        let ignore = std::fs::read_to_string(p.path().join(".falcon-data/.gitignore")).unwrap();
        assert!(ignore.contains("outputs/"));
    }

    #[test]
    fn an_explicit_output_inside_a_managed_one_keeps_its_parent() {
        let p = project();
        let parent = output_path(p.path(), "journeys", "old", "").unwrap();
        std::fs::create_dir_all(&parent).unwrap();
        record_output(p.path(), "journeys", &parent, "mcp:journey", true).unwrap();
        let nested = parent.join("mine");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("shot.png"), b"").unwrap();
        record_output(p.path(), "journeys", &nested, "mcp:journey", false).unwrap();
        for i in 0..3 {
            let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
            std::fs::create_dir_all(&d).unwrap();
            record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
        }
        let pruned = prune_kind(p.path(), "journeys", 1);
        assert_eq!(pruned.removed, 2, "{pruned:?}");
        assert!(
            nested.join("shot.png").exists(),
            "the explicit output survives"
        );
        // Recording a new explicit output nested in a managed folder also
        // protects that folder.
        let newest = output_path(p.path(), "journeys", "new", "").unwrap();
        std::fs::create_dir_all(newest.join("inner")).unwrap();
        record_output(p.path(), "journeys", &newest, "mcp:journey", true).unwrap();
        record_output(
            p.path(),
            "journeys",
            &newest.join("inner"),
            "mcp:journey",
            false,
        )
        .unwrap();
        assert!(newest.join("inner").exists());
    }

    #[test]
    fn an_explicit_report_inside_a_managed_journey_keeps_it() {
        let p = project();
        let journey = output_path(p.path(), "journeys", "old", "").unwrap();
        std::fs::create_dir_all(&journey).unwrap();
        record_output(p.path(), "journeys", &journey, "mcp:journey", true).unwrap();
        // `falcon check -o <journey>/report.html`: another kind, explicit.
        let report = journey.join("report.html");
        std::fs::write(&report, b"").unwrap();
        record_output_at(&report, "reports", "cli:check", false).unwrap();
        let outside = p.path().join("falcon-report.html");
        std::fs::write(&outside, b"").unwrap();
        record_output_at(&outside, "reports", "cli:check", false).unwrap();
        assert_eq!(
            list_outputs(p.path(), Some("reports")).len(),
            1,
            "only paths in .falcon-data are indexed"
        );
        for i in 0..3 {
            let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
            std::fs::create_dir_all(&d).unwrap();
            record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
        }
        prune_kind(p.path(), "journeys", 1);
        assert!(
            report.exists(),
            "the explicit report and its folder survive"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_selected_symlink_keeps_its_journey() {
        let p = project();
        let journey = output_path(p.path(), "journeys", "old", "").unwrap();
        std::fs::create_dir_all(&journey).unwrap();
        record_output(p.path(), "journeys", &journey, "mcp:journey", true).unwrap();
        let target = p.path().join("real-report.html");
        std::fs::write(&target, b"").unwrap();
        let link = journey.join("report.html");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        record_output_at(&link, "reports", "cli:check", false).unwrap();
        for i in 0..3 {
            let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
            std::fs::create_dir_all(&d).unwrap();
            record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
        }
        prune_kind(p.path(), "journeys", 1);
        assert!(
            link.symlink_metadata().is_ok(),
            "the chosen link and its journey survive"
        );
    }

    #[cfg(unix)]
    #[test]
    fn nothing_is_pruned_when_the_index_cannot_be_written() {
        use std::os::unix::fs::PermissionsExt;
        let p = project();
        let mut dirs = Vec::new();
        for i in 0..3 {
            let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
            std::fs::create_dir_all(&d).unwrap();
            record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
            dirs.push(d);
        }
        let index = p.path().join(".falcon-data/outputs/index.jsonl");
        std::fs::set_permissions(&index, std::fs::Permissions::from_mode(0o444)).unwrap();
        if std::fs::OpenOptions::new()
            .append(true)
            .open(&index)
            .is_ok()
        {
            return; // running as root: permissions don't bind
        }
        // A pin that can't be written is an error, and no pruning follows.
        let mine = dirs[0].join("mine.html");
        std::fs::write(&mine, b"").unwrap();
        assert!(record_output_at(&mine, "reports", "cli:check", false).is_err());
        let pruned = prune_kind(p.path(), "journeys", 1);
        assert_eq!(pruned.removed, 0);
        assert_eq!(pruned.failed.len(), 1, "{pruned:?}");
        assert!(dirs.iter().all(|d| d.exists()));
        std::fs::set_permissions(&index, std::fs::Permissions::from_mode(0o644)).unwrap();
        // Writable again, the lost pin is still honoured: the journey holds
        // a report written right after it was recorded (well inside any
        // time window) that its record never saw.
        let pruned = prune_kind(p.path(), "journeys", 1);
        assert!(pruned.failed.is_empty(), "{pruned:?}");
        assert_eq!(pruned.removed, 1, "only the untouched older journey goes");
        assert!(mine.exists(), "the unrecorded report survives");
        assert!(!dirs[1].exists() && dirs[2].exists());
    }

    #[test]
    fn a_pinned_overwrite_survives_even_when_it_looks_unchanged() {
        let p = project();
        let shots: Vec<_> = (0..3)
            .map(|i| {
                let f = output_path(p.path(), "screenshots", &format!("s{i}"), "png").unwrap();
                std::fs::write(&f, b"falcon").unwrap();
                record_output(p.path(), "screenshots", &f, "mcp:screenshot", true).unwrap();
                f
            })
            .collect();
        // `-o` onto Falcon's oldest screenshot: pinned first, then a
        // same-size write whose mtime is put back, as on a filesystem with
        // coarse timestamps. Its fingerprint can't tell; the pin can.
        let mtime = std::fs::metadata(&shots[0]).unwrap().modified().unwrap();
        pin_output_at(&shots[0], "reports", "cli:check").unwrap();
        std::fs::write(&shots[0], b"report").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&shots[0])
            .unwrap()
            .set_modified(mtime)
            .unwrap();
        let pruned = prune_kind(p.path(), "screenshots", 1);
        assert_eq!(pruned.removed, 1, "{pruned:?}");
        assert_eq!(std::fs::read(&shots[0]).unwrap(), b"report");
        assert!(!shots[1].exists() && shots[2].exists());
    }

    #[test]
    fn a_partial_index_write_stops_pruning_but_not_pinning() {
        let p = project();
        let shots: Vec<_> = (0..3)
            .map(|i| {
                let f = output_path(p.path(), "screenshots", &format!("s{i}"), "png").unwrap();
                std::fs::write(&f, b"x").unwrap();
                record_output(p.path(), "screenshots", &f, "mcp:screenshot", true).unwrap();
                f
            })
            .collect();
        // A pin whose write was cut short...
        let index = p.path().join(".falcon-data/outputs/index.jsonl");
        // (cut inside a multi-byte character, so the line isn't even UTF-8)
        let mut bytes = std::fs::read(&index).unwrap();
        bytes.extend_from_slice(b"{\"kind\":\"reports\",\"path\":\"caf\xc3");
        std::fs::write(&index, bytes).unwrap();
        // ...then a retry that succeeds, on a line of its own.
        pin_output_at(&shots[0], "reports", "cli:check").unwrap();
        assert!(list_outputs(p.path(), Some("reports"))
            .iter()
            .any(|r| shots[0].ends_with(&r.path)));
        let pruned = prune_kind(p.path(), "screenshots", 1);
        assert_eq!(pruned.removed, 0);
        assert!(
            pruned.failed[0].1.contains("isn't a whole record"),
            "{pruned:?}"
        );
        assert!(pruned.failed[0].1.starts_with("line 4 "), "{pruned:?}");
        assert!(shots.iter().all(|s| s.exists()));
        // With the fragment removed, pruning resumes and honours the pin.
        let bytes = std::fs::read(&index).unwrap();
        let kept: Vec<&[u8]> = bytes
            .split(|b| *b == b'\n')
            .filter(|l| std::str::from_utf8(l).is_ok())
            .collect();
        std::fs::write(&index, kept.join(&b'\n')).unwrap();
        let pruned = prune_kind(p.path(), "screenshots", 1);
        assert_eq!(pruned.removed, 1, "{pruned:?}");
        assert!(shots[0].exists(), "pinned");
        assert!(!shots[1].exists() && shots[2].exists());
    }

    #[test]
    fn an_explicit_pin_takes_no_managed_slot() {
        let p = project();
        let shots: Vec<_> = (0..3)
            .map(|i| {
                let f = output_path(p.path(), "screenshots", &format!("s{i}"), "png").unwrap();
                std::fs::write(&f, b"x").unwrap();
                record_output(p.path(), "screenshots", &f, "mcp:screenshot", true).unwrap();
                f
            })
            .collect();
        // With the limit at 3, pinning an explicit screenshot removes none.
        let mine = p.path().join(".falcon-data/outputs/screenshots/mine.png");
        pin_output_at(&mine, "screenshots", "mcp:screenshot").unwrap();
        let pruned = prune_kind_except(p.path(), "screenshots", 3, Some(&mine), false);
        assert_eq!(pruned.removed, 0);
        assert!(shots.iter().all(|s| s.exists()));
    }

    #[test]
    fn a_path_in_folders_not_yet_created_is_still_pinned() {
        let p = project();
        // Not canonical on purpose (macOS temp dirs sit behind /var -> /private/var).
        let path = p
            .path()
            .join(".falcon-data/outputs/journeys/old/new/shot.png");
        pin_output_at(&path, "journeys", "mcp:journey").unwrap();
        let tail: PathBuf = ["journeys", "old", "new", "shot.png"].iter().collect();
        let index = read_index(&p.path().canonicalize().unwrap());
        assert!(
            index
                .iter()
                .any(|r| !r.managed && Path::new(&r.path).ends_with(&tail)),
            "{index:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_inside_a_managed_output_keeps_it() {
        let p = project();
        let outside = tempfile::tempdir().unwrap();
        let journey = output_path(p.path(), "journeys", "old", "").unwrap();
        std::fs::create_dir_all(&journey).unwrap();
        record_output(p.path(), "journeys", &journey, "mcp:journey", true).unwrap();
        // A report written through a linked folder: its pin resolves
        // outside the project, so the link itself must keep the journey.
        let link = journey.join("reports");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        std::fs::write(link.join("report.html"), b"").unwrap();
        record_output_at(&link.join("report.html"), "reports", "cli:check", false).unwrap();
        for i in 0..2 {
            let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
            std::fs::create_dir_all(&d).unwrap();
            record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
        }
        prune_kind(p.path(), "journeys", 1);
        assert!(
            link.symlink_metadata().is_ok(),
            "the journey holding the link is kept"
        );
    }

    #[test]
    fn an_ignore_file_that_is_not_utf8_is_kept() {
        let p = project();
        std::fs::create_dir_all(p.path().join(".falcon-data")).unwrap();
        std::fs::write(p.path().join(".falcon-data/.gitignore"), b"mine\xff/\n").unwrap();
        ensure(p.path(), "x").unwrap();
        let bytes = std::fs::read(p.path().join(".falcon-data/.gitignore")).unwrap();
        assert!(bytes.starts_with(b"mine\xff/\n"));
        assert!(String::from_utf8_lossy(&bytes).contains("outputs/"));
    }

    #[cfg(unix)]
    #[test]
    fn an_unconfirmable_new_output_takes_no_slot() {
        let p = project();
        let journeys: Vec<_> = (0..3)
            .map(|i| {
                let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
                std::fs::create_dir_all(&d).unwrap();
                record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
                d
            })
            .collect();
        // A new journey holding a link can never be pruned, so recording it
        // at a limit of 3 must not push one out...
        let odd = output_path(p.path(), "journeys", "odd", "").unwrap();
        std::fs::create_dir_all(&odd).unwrap();
        std::os::unix::fs::symlink(p.path(), odd.join("link")).unwrap();
        record_output_keeping(p.path(), "journeys", &odd, "mcp:journey", true, 3).unwrap();
        assert!(journeys.iter().all(|d| d.exists()) && odd.exists());
        // ...while a confirmable new one does take a slot.
        let new = output_path(p.path(), "journeys", "new", "").unwrap();
        std::fs::create_dir_all(&new).unwrap();
        record_output_keeping(p.path(), "journeys", &new, "mcp:journey", true, 3).unwrap();
        assert!(!journeys[0].exists() && journeys[1].exists() && new.exists());
    }

    #[test]
    fn a_new_output_holding_a_pin_takes_no_slot() {
        let p = project();
        let journeys: Vec<_> = (0..3)
            .map(|i| {
                let d = output_path(p.path(), "journeys", &format!("j{i}"), "").unwrap();
                std::fs::create_dir_all(&d).unwrap();
                record_output(p.path(), "journeys", &d, "mcp:journey", true).unwrap();
                d
            })
            .collect();
        // A report pinned inside a new journey's folder before the journey
        // is recorded: the journey can never be pruned, so at a limit of 3
        // recording it must not push out an older one.
        let held = output_path(p.path(), "journeys", "held", "").unwrap();
        std::fs::create_dir_all(&held).unwrap();
        pin_output_at(&held.join("report.html"), "reports", "cli:check").unwrap();
        std::fs::write(held.join("report.html"), b"").unwrap();
        record_output_keeping(p.path(), "journeys", &held, "mcp:journey", true, 3).unwrap();
        assert!(journeys.iter().all(|d| d.exists()) && held.exists());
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
    fn clearing_waits_for_the_lock_and_rereads_the_record() {
        let p = project();
        let app = |uri: &str| RunningApp {
            project: p.path().display().to_string(),
            device: None,
            vm_service_uri: uri.into(),
            app_id: None,
            server_pid: std::process::id(),
            started_at_unix: 1,
            falcon_version: "t".into(),
        };
        write_running_app(p.path(), &app("ws://a")).unwrap();
        // Server B holds the lock while it replaces A's record; A's clear,
        // started meanwhile, must see B's record and leave it.
        let lock = lock_running_app(p.path()).unwrap();
        let root = p.path().to_path_buf();
        let a =
            std::thread::spawn(move || clear_running_app_if(&root, std::process::id(), "ws://a"));
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!a.is_finished(), "clearing waits for the lock");
        let json = serde_json::to_string(&app("ws://b")).unwrap();
        std::fs::write(running_app_file(p.path()), json).unwrap();
        drop(lock);
        a.join().unwrap();
        assert_eq!(
            read_running_app(p.path()).map(|r| r.vm_service_uri),
            Some("ws://b".into())
        );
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

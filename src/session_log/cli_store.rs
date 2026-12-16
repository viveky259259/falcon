//! Where a CLI run's event goes, and writing it there safely when several
//! `falcon` processes record at once.
//!
//! Concurrency: every CLI write holds an advisory lock on
//! `<sessions>/.falcon-cli.lock` (bounded wait, see [`LOCK_WAIT`]) while it
//! picks the session, creates it if needed, numbers the event, writes its
//! images and appends its line. So two CLI runs never number an event or an
//! image the same, and never both start a session for the same burst of runs.
//! A separate lock file, not `events.jsonl` itself, so readers (the session
//! server) are never blocked, on Windows either. If the lock can't be had,
//! the write goes ahead anyway: each event is one `write` of a whole line to
//! a file opened for appending, which other appenders can't interleave with.

use super::cli::{CLIENT_NAME, IDLE_WINDOW};
use super::recorder::{ignore_in_git, read_png, unix_ms};
use super::{
    list_session_dirs, read_meta, SessionEvent, SessionMeta, EVENTS_FILE, IMAGES_DIR, META_FILE,
};
use anyhow::{Context, Result};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const LOCK_FILE: &str = ".falcon-cli.lock";
/// How long to wait for another CLI process to finish its write.
const LOCK_WAIT: Duration = Duration::from_secs(2);
/// Screenshots kept per event; a long journey keeps its first ones.
const MAX_IMAGES: usize = 20;

/// Append `event` (numbered here) and its `images` to the right session under
/// `sessions_dir`; returns the session folder.
pub(super) fn append(
    sessions_dir: &Path,
    meta: SessionMeta,
    wanted_id: Option<&str>,
    mut event: SessionEvent,
    images: &[Vec<u8>],
) -> Result<PathBuf> {
    std::fs::create_dir_all(sessions_dir)
        .with_context(|| format!("could not create {}", sessions_dir.display()))?;
    let _lock = lock(&sessions_dir.join(LOCK_FILE));
    let id = match wanted_id {
        Some(id) => id.to_string(),
        None => recent_session(sessions_dir, &meta.project, event.started_unix_ms)
            .unwrap_or_else(|| meta.id.clone()),
    };
    let dir = sessions_dir.join(&id);
    if !dir.join(META_FILE).is_file() {
        std::fs::create_dir_all(dir.join(IMAGES_DIR))?;
        ignore_in_git(&dir)?;
        let meta = SessionMeta { id, ..meta };
        std::fs::write(dir.join(META_FILE), serde_json::to_string_pretty(&meta)?)?;
    }
    std::fs::create_dir_all(dir.join(IMAGES_DIR))?;
    event.seq = count_events(&dir) + 1;
    for (i, bytes) in images.iter().enumerate() {
        let rel = format!("{IMAGES_DIR}/{:04}-{i}.png", event.seq);
        std::fs::write(dir.join(&rel), bytes)?;
        event.images.push(rel);
    }
    let mut line = serde_json::to_string(&event)?;
    line.push('\n');
    // One write of a whole line, appended: see the module docs.
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(EVENTS_FILE))?
        .write_all(line.as_bytes())?;
    Ok(dir)
}

/// The lock, or `None` when it can't be had in time (the write goes ahead).
fn lock(path: &Path) -> Option<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .ok()?;
    let deadline = Instant::now() + LOCK_WAIT;
    loop {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    }
}

/// The newest `falcon-cli` session of `project` still in its idle window at
/// `now_ms`.
fn recent_session(sessions_dir: &Path, project: &str, now_ms: u128) -> Option<String> {
    list_session_dirs(sessions_dir)
        .into_iter()
        .filter_map(|dir| {
            let meta = read_meta(&dir)?;
            let mine = is_cli_client(&meta) && meta.project == project;
            mine.then(|| (last_activity_ms(&dir, &meta), meta.id))
        })
        .filter(|(last, _)| within_window(*last, now_ms))
        .max_by_key(|(last, _)| *last)
        .map(|(_, id)| id)
}

pub(super) fn is_cli_client(meta: &SessionMeta) -> bool {
    meta.client
        .as_ref()
        .and_then(|c| c.get("name"))
        .and_then(|n| n.as_str())
        == Some(CLIENT_NAME)
}

/// Is `last_ms` less than [`IDLE_WINDOW`] before `now_ms`?
pub(super) fn within_window(last_ms: u128, now_ms: u128) -> bool {
    now_ms.saturating_sub(last_ms) < IDLE_WINDOW.as_millis()
}

/// When the session's last event ended (its start, when it has none).
fn last_activity_ms(dir: &Path, meta: &SessionMeta) -> u128 {
    let text = std::fs::read_to_string(dir.join(EVENTS_FILE)).unwrap_or_default();
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .and_then(|l| serde_json::from_str::<SessionEvent>(l).ok())
        .map_or(meta.started_unix_ms, |e| e.started_unix_ms + e.duration_ms)
}

/// [`last_activity_ms`] of a loaded session.
pub(super) fn session_last_activity_ms(session: &super::Session) -> u128 {
    session
        .events
        .iter()
        .map(|e| e.started_unix_ms + e.duration_ms)
        .max()
        .unwrap_or(session.meta.started_unix_ms)
}

fn count_events(dir: &Path) -> u32 {
    let text = std::fs::read_to_string(dir.join(EVENTS_FILE)).unwrap_or_default();
    text.lines().filter(|l| !l.trim().is_empty()).count() as u32
}

/// Is `id` usable as a session folder name (from `FALCON_SESSION_ID`)?
pub(super) fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// PNGs a command wrote since `since`: each candidate that is a PNG file, or
/// the PNGs directly inside a candidate folder (a journey's or flow's
/// `--output-dir`), in name order.
pub(super) fn new_pngs(candidates: &[PathBuf], since: SystemTime) -> Vec<Vec<u8>> {
    let fresh = |p: &Path| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .is_ok_and(|t| unix_ms(t) >= unix_ms(since))
    };
    let mut seen = Vec::new();
    let mut files = Vec::new();
    for candidate in candidates {
        let Ok(real) = candidate.canonicalize() else {
            continue;
        };
        if seen.contains(&real) {
            continue;
        }
        seen.push(real.clone());
        if real.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(&real)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
                .collect();
            inside.sort();
            files.extend(inside);
        } else {
            files.push(real);
        }
    }
    files
        .into_iter()
        .filter(|p| fresh(p))
        .filter_map(|p| read_png(&p))
        .take(MAX_IMAGES)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ids_cannot_escape_the_sessions_folder() {
        assert!(valid_session_id("agent-run_1.2"));
        assert!(!valid_session_id(""));
        assert!(!valid_session_id(".."));
        assert!(!valid_session_id("../x"));
        assert!(!valid_session_id("a/b"));
        assert!(!valid_session_id(r"a\b"));
    }

    #[test]
    fn only_fresh_pngs_are_collected() {
        let tmp = tempfile::tempdir().unwrap();
        let png = [b"\x89PNG\r\n\x1a\n".as_slice(), b"data"].concat();
        let old = tmp.path().join("old.png");
        std::fs::write(&old, &png).unwrap();
        let since = SystemTime::now() + Duration::from_millis(5);
        std::thread::sleep(Duration::from_millis(20));
        let journey = tmp.path().join("journey");
        std::fs::create_dir_all(&journey).unwrap();
        for name in ["step_002.png", "step_001.png", "journey.html"] {
            std::fs::write(journey.join(name), &png).unwrap();
        }
        let shot = tmp.path().join("shot.png");
        std::fs::write(&shot, &png).unwrap();
        let found = new_pngs(&[old, journey.clone(), journey, shot], since);
        assert_eq!(found.len(), 3);
    }
}

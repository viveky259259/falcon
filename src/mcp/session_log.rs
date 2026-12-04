//! The MCP server's record of what an agent did in this session: one
//! [`StepRecord`] per tool call, kept in memory (bounded) and, once a project
//! is known from `run_app`, appended to
//! `<project>/.falcon-data/sessions/<session-id>.jsonl` so `falcon report
//! session` can render it later. Set `FALCON_SESSION_LOG=off` to keep it in
//! memory only.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::session_details as facts;
use super::session_summary as summary;

/// Steps kept in memory; older ones are dropped (and counted).
pub const MAX_STEPS: usize = 500;
/// Steps appended to the on-disk log before it stops growing.
const MAX_PERSISTED_STEPS: u64 = 5_000;
const SESSIONS_DIR: &str = "sessions";

/// One tool call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepRecord {
    pub seq: u64,
    pub tool: String,
    pub started_unix_ms: u64,
    pub duration_ms: u64,
    pub ok: bool,
    /// Redacted, length-capped summary of the arguments.
    pub args: String,
    /// What the call returned, or its error.
    pub summary: String,
    /// PNG files the call wrote.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screenshots: Vec<String>,
    /// Tool-specific facts (reload outcome, verify result, metrics, errors).
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub details: Value,
}

/// A copy of the log for building a report.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub id: String,
    pub started_unix_ms: u64,
    /// Steps that fell out of the in-memory window.
    pub dropped: u64,
    pub project: Option<String>,
    pub log_path: Option<String>,
    pub steps: Vec<StepRecord>,
}

/// A bounded, optionally persisted list of steps.
#[derive(Debug)]
pub struct SessionLog {
    id: String,
    started_unix_ms: u64,
    capacity: usize,
    next_seq: u64,
    dropped: u64,
    steps: VecDeque<StepRecord>,
    project: Option<PathBuf>,
    persist: Option<PathBuf>,
    persisted: u64,
}

impl SessionLog {
    pub fn new(capacity: usize) -> Self {
        let now = unix_ms();
        Self {
            id: format!("{now}-{}", std::process::id()),
            started_unix_ms: now,
            capacity: capacity.max(1),
            next_seq: 1,
            dropped: 0,
            steps: VecDeque::new(),
            project: None,
            persist: None,
            persisted: 0,
        }
    }

    /// Record one finished call. Arguments are redacted here, so nothing
    /// unredacted is ever stored.
    pub fn record(
        &mut self,
        tool: &str,
        args: &Value,
        result: &Result<Value, String>,
        started_unix_ms: u64,
        duration: Duration,
    ) {
        let (args_text, withheld) = summary::summarize_args(tool, args);
        let text = match result {
            Ok(v) => facts::summarize_result(tool, v),
            Err(e) => summary::truncate(e, summary::MAX_SUMMARY_CHARS),
        };
        let details = facts::details(tool, args, result);
        let details_text = serde_json::to_string(&details).unwrap_or_default();
        let details = if withheld.is_empty() {
            details
        } else {
            serde_json::from_str(&summary::scrub(&details_text, &withheld)).unwrap_or(Value::Null)
        };
        let step = StepRecord {
            seq: self.next_seq,
            tool: tool.to_string(),
            started_unix_ms,
            duration_ms: duration.as_millis() as u64,
            ok: result.is_ok(),
            args: args_text,
            summary: summary::scrub(&text, &withheld),
            screenshots: result
                .as_ref()
                .map(|v| facts::screenshots(tool, v))
                .unwrap_or_default(),
            details,
        };
        self.next_seq += 1;
        self.push(step);
    }

    fn push(&mut self, step: StepRecord) {
        if self.persist.is_some() {
            self.append(std::slice::from_ref(&step));
        }
        if self.steps.len() == self.capacity {
            self.steps.pop_front();
            self.dropped += 1;
        }
        self.steps.push_back(step);
    }

    /// Start persisting under `<project>/.falcon-data/sessions/`, writing the
    /// steps recorded so far. Does nothing if already persisting.
    pub fn persist_to(&mut self, project: &Path) {
        if self.persist.is_some() {
            return;
        }
        let dir = project.join(".falcon-data").join(SESSIONS_DIR);
        if let Err(e) = prepare_dir(&dir) {
            log::warn!("session log not persisted: {e:#}");
            return;
        }
        self.project = Some(project.to_path_buf());
        self.persist = Some(dir.join(format!("{}.jsonl", self.id)));
        let buffered: Vec<StepRecord> = self.steps.iter().cloned().collect();
        self.append(&buffered);
    }

    fn append(&mut self, steps: &[StepRecord]) {
        let Some(path) = &self.persist else { return };
        let write = || -> anyhow::Result<u64> {
            let mut file = OpenOptions::new().create(true).append(true).open(path)?;
            let mut n = 0;
            for step in steps {
                if self.persisted + n >= MAX_PERSISTED_STEPS {
                    break;
                }
                serde_json::to_writer(&mut file, step)?;
                file.write_all(b"\n")?;
                n += 1;
            }
            Ok(n)
        };
        match write() {
            Ok(n) => self.persisted += n,
            Err(e) => log::warn!("failed to append to {}: {e:#}", path.display()),
        }
    }

    pub fn snapshot(&self) -> SessionSnapshot {
        SessionSnapshot {
            id: self.id.clone(),
            started_unix_ms: self.started_unix_ms,
            dropped: self.dropped,
            project: self.project.as_ref().map(|p| p.display().to_string()),
            log_path: self.persist.as_ref().map(|p| p.display().to_string()),
            steps: self.steps.iter().cloned().collect(),
        }
    }
}

/// Create the sessions directory with a `.gitignore` so logs (which name
/// files and screens of the app) are not committed by accident.
fn prepare_dir(dir: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        fs::write(&ignore, "*\n")?;
    }
    Ok(())
}

static LOG: Mutex<Option<SessionLog>> = Mutex::new(None);

fn global() -> MutexGuard<'static, Option<SessionLog>> {
    LOG.lock().unwrap_or_else(|e| e.into_inner())
}

fn persistence_enabled() -> bool {
    !matches!(
        std::env::var("FALCON_SESSION_LOG")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "0" | "off" | "false" | "no"
    )
}

/// Record a call made through the MCP server.
pub fn record_call(
    tool: &str,
    args: &Value,
    result: &Result<Value, String>,
    started: SystemTime,
    duration: Duration,
) {
    // Ask for the project before taking the log lock: `current_project`
    // takes the app-session lock.
    let project = super::app_session::current_project()
        .filter(|p| p.join("pubspec.yaml").is_file() && persistence_enabled());
    let started_ms = started
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default();
    let mut guard = global();
    let log = guard.get_or_insert_with(|| SessionLog::new(MAX_STEPS));
    log.record(tool, args, result, started_ms, duration);
    if let Some(project) = project {
        log.persist_to(&project);
    }
}

/// The current session's log.
pub fn snapshot() -> SessionSnapshot {
    global()
        .as_ref()
        .map(SessionLog::snapshot)
        .unwrap_or_else(|| SessionLog::new(MAX_STEPS).snapshot())
}

/// Read a persisted `.jsonl` session log.
pub fn load(path: &Path) -> anyhow::Result<SessionSnapshot> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut steps: VecDeque<StepRecord> = VecDeque::new();
    let mut dropped = 0;
    for (n, line) in text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        let step: StepRecord = serde_json::from_str(line)
            .with_context(|| format!("{}:{}: not a session step", path.display(), n + 1))?;
        if steps.len() == MAX_STEPS {
            steps.pop_front();
            dropped += 1;
        }
        steps.push_back(step);
    }
    let id = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let project = path
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(|p| p.display().to_string());
    Ok(SessionSnapshot {
        started_unix_ms: steps.front().map_or(0, |s| s.started_unix_ms),
        id,
        dropped,
        project,
        log_path: Some(path.display().to_string()),
        steps: steps.into(),
    })
}

/// The most recently modified session log under `<project>/.falcon-data/sessions/`.
pub fn latest_log(project: &Path) -> anyhow::Result<PathBuf> {
    let dir = project.join(".falcon-data").join(SESSIONS_DIR);
    let newest = fs::read_dir(&dir)
        .with_context(|| format!("no session logs in {}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .max_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
    newest.ok_or_else(|| anyhow::anyhow!("no session logs in {}", dir.display()))
}

pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ok(v: Value) -> Result<Value, String> {
        Ok(v)
    }

    #[test]
    fn records_calls_with_redacted_args() {
        let mut log = SessionLog::new(10);
        let args = json!({"action": "type", "find": {"label": "Password"}, "text": "s3cret-pw"});
        let result = ok(
            json!({"target": {"widget": {"type": "TextField", "label": "s3cret-pw"}},
            "appeared": [], "disappeared": []}),
        );
        log.record("interact", &args, &result, 1_000, Duration::from_millis(42));
        log.record(
            "reload",
            &json!({}),
            &Err("compile error".into()),
            2_000,
            Duration::ZERO,
        );
        let snap = log.snapshot();
        assert_eq!(snap.steps.len(), 2);
        let s = &snap.steps[0];
        assert_eq!((s.seq, s.duration_ms, s.ok), (1, 42, true));
        let stored = serde_json::to_string(&snap).unwrap();
        assert!(!stored.contains("s3cret-pw"), "{stored}");
        assert!(!snap.steps[1].ok);
        assert_eq!(snap.steps[1].details["compiled"], false);
    }

    #[test]
    fn memory_is_capped_and_drops_are_counted() {
        let mut log = SessionLog::new(3);
        for i in 0..5 {
            log.record("logs", &json!({}), &ok(json!({})), i, Duration::ZERO);
        }
        let snap = log.snapshot();
        assert_eq!(snap.steps.len(), 3);
        assert_eq!(snap.dropped, 2);
        assert_eq!(snap.steps[0].seq, 3);
    }

    #[test]
    fn persists_buffered_and_new_steps_and_loads_them_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = SessionLog::new(10);
        log.record(
            "lint_file",
            &json!({"file_path": "a.dart"}),
            &ok(json!({})),
            1,
            Duration::ZERO,
        );
        log.persist_to(dir.path());
        log.record(
            "reload",
            &json!({}),
            &ok(json!({"success": true})),
            2,
            Duration::ZERO,
        );
        let path = PathBuf::from(log.snapshot().log_path.unwrap());
        assert!(path.starts_with(dir.path().join(".falcon-data/sessions")));
        assert!(dir
            .path()
            .join(".falcon-data/sessions/.gitignore")
            .is_file());
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.steps, log.snapshot().steps);
        assert_eq!(latest_log(dir.path()).unwrap(), path);
    }

    #[test]
    fn loading_garbage_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.jsonl");
        fs::write(&p, "not json\n").unwrap();
        assert!(load(&p).is_err());
        assert!(latest_log(dir.path()).is_err());
    }
}

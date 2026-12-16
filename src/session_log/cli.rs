//! Records runs of the `falcon` CLI in the session log, so an agent that
//! drives the CLI (`falcon check`, `falcon x runtime-check`, `falcon x
//! screenshot`, …) leaves the same record as one using falcon-mcp.
//!
//! One event per command: the subcommand, its arguments (through
//! [`super::redact`]), the outcome (exit code, or the error text), when it
//! started and how long it took, and the PNGs it wrote (`--out`,
//! `--output-dir`).
//!
//! Runs are grouped rather than one session per command: `FALCON_SESSION_ID`
//! names the session to append to; otherwise a run joins the newest
//! `falcon-cli` session of the same project whose last event is under
//! [`IDLE_WINDOW`] old, else starts a new one. Such a session counts as live
//! ([`is_active`]) until it has been idle that long. Concurrent runs are
//! handled in [`super::cli_store`].
//!
//! The project is the one the command's path argument (`path`, `project`, …)
//! is in, else the current directory's; without a `pubspec.yaml` nothing is
//! recorded. Not recorded: `--help`/`--version` (clap exits first),
//! `session` (reads the log), `mcp` (falcon-mcp in this process, which
//! records its own session) and `help`.
//!
//! A CLI process is short-lived, so it never starts a session server:
//! `falcon x session serve` serves these sessions to the DevTools extension.
//! Recording never changes a command's output or exit code: failures are
//! dropped, and shown on stderr only with `FALCON_SESSION_DEBUG=1`.

use super::cli_store;
use super::{project_root_for, SessionEvent, SessionMeta, SESSIONS_DIR};
use anyhow::Result;
use clap::parser::ValueSource;
use clap::{ArgMatches, Command};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// `client.name` of sessions the CLI records.
pub const CLIENT_NAME: &str = "falcon-cli";
/// A run joins a CLI session whose last event is younger than this; a
/// session counts as live for this long after its last event.
pub const IDLE_WINDOW: Duration = Duration::from_secs(30 * 60);
/// Not recorded: the session commands themselves, `mcp` (it records its own
/// session), `help`, and `graph`, whose export must leave the project untouched.
const SKIPPED: &[&str] = &["session", "mcp", "help", "graph"];
/// Argument ids naming the project (or a file in it), most specific first.
const PATH_IDS: &[&str] = &["path", "project", "file_path", "file"];
/// Argument ids naming a file or folder the command writes its PNGs to.
const OUTPUT_IDS: &[&str] = &["out", "output", "output_dir"];

/// A CLI command, captured from its parsed arguments before it runs.
#[derive(Debug, Clone)]
pub struct CliRun {
    command: String,
    /// `{"argv": [...], "options": {...}}`, not yet redacted.
    args: Value,
    path: Option<PathBuf>,
    outputs: Vec<PathBuf>,
    started: SystemTime,
}

/// How a command ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// `process::exit(code)` or a normal return (0).
    Exit(i32),
    /// `run()` returned this error (exit code 1).
    Error(String),
}

/// The environment settings recording depends on.
#[derive(Debug, Clone, Default)]
pub struct CliEnv {
    pub enabled: bool,
    /// `FALCON_SESSION_DIR`: sessions go here instead of the project's.
    pub sessions_dir: Option<PathBuf>,
    /// `FALCON_SESSION_ID`: append to this session.
    pub session_id: Option<String>,
    pub cwd: Option<PathBuf>,
}

impl CliEnv {
    pub fn from_process() -> Self {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        Self {
            enabled: super::recorder::enabled_from_env(),
            sessions_dir: var("FALCON_SESSION_DIR").map(PathBuf::from),
            session_id: var("FALCON_SESSION_ID"),
            cwd: std::env::current_dir().ok(),
        }
    }
}

impl CliRun {
    /// The run to record for these arguments, or `None` for commands that
    /// are not recorded. `argv` includes the program name; `command` is the
    /// definition `matches` was parsed with.
    pub fn new(argv: &[String], command: &Command, matches: &ArgMatches) -> Option<Self> {
        let (mut levels, mut names) = (vec![(command, matches)], Vec::new());
        let (mut cmd, mut current) = (command, matches);
        while let Some((name, sub)) = current.subcommand() {
            cmd = cmd.find_subcommand(name)?;
            current = sub;
            names.push(name.to_string());
            levels.push((cmd, sub));
        }
        if names.first().is_none_or(|n| SKIPPED.contains(&n.as_str())) {
            return None;
        }
        // Arguments given on the command line (or by env), not defaults;
        // the definition's own arguments only, so no argument groups.
        let mut options = Map::new();
        for (cmd, m) in &levels {
            for id in cmd.get_arguments().map(|a| a.get_id().as_str()) {
                let given = matches!(
                    m.value_source(id),
                    Some(ValueSource::CommandLine | ValueSource::EnvVariable)
                );
                if let Some(value) = given.then(|| raw_value(m, id)).flatten() {
                    options.insert(id.to_string(), value);
                }
            }
        }
        let levels: Vec<&ArgMatches> = levels.into_iter().map(|(_, m)| m).collect();
        let first_raw = |id: &str| levels.iter().rev().find_map(|l| raw_strings(l, id).next());
        Some(Self {
            command: names.join(" "),
            args: json!({"argv": argv.get(1..).unwrap_or_default(), "options": options}),
            path: PATH_IDS
                .iter()
                .find_map(|id| first_raw(id))
                .map(PathBuf::from),
            outputs: OUTPUT_IDS
                .iter()
                .filter_map(|id| first_raw(id))
                .map(PathBuf::from)
                .collect(),
            started: SystemTime::now(),
        })
    }
}

fn raw_strings<'a>(m: &'a ArgMatches, id: &str) -> impl Iterator<Item = String> + 'a {
    m.try_get_raw(id)
        .ok()
        .flatten()
        .into_iter()
        .flatten()
        .map(|v| v.to_string_lossy().into_owned())
}

fn raw_value(m: &ArgMatches, id: &str) -> Option<Value> {
    let mut values: Vec<String> = raw_strings(m, id).collect();
    match values.len() {
        0 => None,
        1 => values.pop().map(Value::String),
        _ => Some(json!(values)),
    }
}

/// The run being timed in this process (set by [`begin`]).
static PENDING: Mutex<Option<(CliRun, Instant)>> = Mutex::new(None);

/// Start timing this process's command, if it is one that is recorded.
pub fn begin(argv: &[String], command: &Command, matches: &ArgMatches) {
    if let Some(run) = CliRun::new(argv, command, matches) {
        if let Ok(mut pending) = PENDING.lock() {
            *pending = Some((run, Instant::now()));
        }
    }
}

/// Record the command's end: `error` is what `run()` failed with, if it did.
pub fn end(error: Option<String>) {
    finish(error.map_or(Outcome::Exit(0), Outcome::Error));
}

/// Record the command's end, then exit with `code`.
pub fn exit(code: i32) -> ! {
    finish(Outcome::Exit(code));
    std::process::exit(code)
}

/// Record the pending run once; never panics or fails the command.
fn finish(outcome: Outcome) {
    let Some((run, clock)) = PENDING.lock().ok().and_then(|mut p| p.take()) else {
        return;
    };
    let duration = clock.elapsed();
    let recorded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        record_run(&run, &outcome, duration, &CliEnv::from_process())
    }));
    let debug = std::env::var("FALCON_SESSION_DEBUG").is_ok_and(|v| v != "0" && !v.is_empty());
    match recorded {
        Ok(Ok(Some(dir))) if debug => eprintln!("falcon session: recorded in {}", dir.display()),
        Ok(Ok(None)) if debug => {
            eprintln!("falcon session: not recorded (recording off, or no Flutter project)")
        }
        Ok(Err(e)) if debug => eprintln!("falcon session: not recorded: {e:#}"),
        Err(_) if debug => eprintln!("falcon session: not recorded (recorder panicked)"),
        _ => {}
    }
}

/// Write one run to its session; `Ok(None)` when nothing is recorded
/// (recording off, or no Flutter project). Returns the session folder.
pub fn record_run(
    run: &CliRun,
    outcome: &Outcome,
    duration: Duration,
    env: &CliEnv,
) -> Result<Option<PathBuf>> {
    if !env.enabled {
        return Ok(None);
    }
    let Some(project) = flutter_project(run.path.as_deref(), env.cwd.as_deref()) else {
        return Ok(None);
    };
    let sessions_dir = env
        .sessions_dir
        .clone()
        .unwrap_or_else(|| project.join(SESSIONS_DIR));
    let wanted_id = env
        .session_id
        .as_deref()
        .filter(|id| cli_store::valid_session_id(id));
    let mut candidates = Vec::new();
    for out in &run.outputs {
        candidates.extend(env.cwd.iter().map(|cwd| cwd.join(out)));
        candidates.push(project.join(out));
    }
    let images = cli_store::new_pngs(&candidates, run.started);
    let event = build_event(run, outcome, duration);
    let meta = new_meta(&project, run.started);
    cli_store::append(&sessions_dir, meta, wanted_id, event, &images).map(Some)
}

/// The Flutter project `path` (relative to `cwd`) is in, else `cwd`'s.
fn flutter_project(path: Option<&Path>, cwd: Option<&Path>) -> Option<PathBuf> {
    let start = match (path, cwd) {
        (Some(p), Some(cwd)) => cwd.join(p),
        (Some(p), None) => p.to_path_buf(),
        (None, cwd) => cwd?.to_path_buf(),
    };
    project_root_for(&start).filter(|root| root.join("pubspec.yaml").is_file())
}

fn new_meta(project: &Path, started: SystemTime) -> SessionMeta {
    let started_unix_ms = super::recorder::unix_ms(started);
    SessionMeta {
        schema_version: 1,
        id: format!("{}-{}", started_unix_ms / 1000, std::process::id()),
        started_unix_ms,
        ended_unix_ms: None,
        falcon_version: env!("CARGO_PKG_VERSION").to_string(),
        client: Some(json!({"name": CLIENT_NAME, "version": env!("CARGO_PKG_VERSION")})),
        project: project.display().to_string(),
        server_url: None,
        app_theme: super::app_theme::detect(project),
        theme_checked: true,
    }
}

/// The event to write (numbered when appended), with secrets redacted.
fn build_event(run: &CliRun, outcome: &Outcome, duration: Duration) -> SessionEvent {
    let (args, withheld) = super::redact::redact_args(&run.command, &run.args);
    let mut args = super::redact::scrub_value(args, &withheld);
    // `--pin 1234`: a value too short to scrub is still withheld exactly.
    if let Some(argv) = args.get_mut("argv").and_then(Value::as_array_mut) {
        for arg in argv.iter_mut() {
            if arg
                .as_str()
                .is_some_and(|a| withheld.iter().any(|w| w == a))
            {
                *arg = json!(super::redact::REDACTED);
            }
        }
    }
    let (ok, result) = match outcome {
        Outcome::Exit(0) => (true, json!({"exit_code": 0})),
        Outcome::Exit(code) => (false, json!(format!("exit code {code}"))),
        Outcome::Error(e) => (false, json!(e)),
    };
    SessionEvent {
        seq: 0,
        tool: run.command.clone(),
        args,
        ok,
        started_unix_ms: super::recorder::unix_ms(run.started),
        duration_ms: duration.as_millis(),
        result: super::redact::scrub_value(result, &withheld),
        result_truncated: false,
        images: Vec::new(),
    }
}

/// Is this a CLI session still in its idle window (so DevTools shows it
/// live)? MCP sessions are live only while their own server records them.
pub fn is_active(session: &super::Session) -> bool {
    is_active_at(session, super::recorder::unix_ms(SystemTime::now()))
}

fn is_active_at(session: &super::Session, now_ms: u128) -> bool {
    cli_store::is_cli_client(&session.meta)
        && cli_store::within_window(cli_store::session_last_activity_ms(session), now_ms)
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;

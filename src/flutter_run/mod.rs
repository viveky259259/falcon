//! Flutter Run — Launches `flutter run`, captures errors in real-time,
//! writes each distinct error to an incrementally-numbered `error_N.md` file,
//! and sends an OS / webhook notification for every batch of errors found.
//!
//! # Usage (CLI)
//!
//! ```text
//! falcon run [PATH]
//!        [--output-dir <DIR>]        # where to write error_N.md files (default: .)
//!        [--device <DEVICE_ID>]      # passed through to `flutter run -d`
//!        [--flavor <FLAVOR>]         # passed through to `flutter run --flavor`
//!        [--notify]                  # send OS desktop notification on error
//!        [--webhook <URL>]           # POST JSON summary to this URL on error
//! ```

pub mod monitor;
mod notify;
mod stream;

pub use notify::*;
use stream::*;

use anyhow::{Context, Result};
use colored::Colorize;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ─────────────────────────────────────────────────────────────────────────────
// Public types
// ─────────────────────────────────────────────────────────────────────────────

/// Configuration for the `falcon run` command.
#[derive(Debug, Clone)]
pub struct FlutterRunConfig {
    /// Root of the Flutter project.
    pub project_path: PathBuf,
    /// Directory where `error_N.md` files are written (defaults to project root).
    pub output_dir: PathBuf,
    /// Optional `-d <device>` argument forwarded to `flutter run`.
    pub device: Option<String>,
    /// Optional `--flavor <flavor>` argument forwarded to `flutter run`.
    pub flavor: Option<String>,
    /// Send an OS desktop notification when errors are found.
    pub notify: bool,
    /// Optional webhook URL to POST a JSON summary when errors are found.
    pub webhook: Option<String>,
    /// Interval between live monitor snapshots (memory + issue count).
    /// Defaults to 30 seconds.
    pub monitor_interval: Duration,
    /// Whether the live monitor is enabled. Defaults to `true`. Set to `false`
    /// (e.g. via `--no-monitor`) to disable snapshots entirely.
    pub monitor_enabled: bool,
}

impl FlutterRunConfig {
    /// Create a config with sensible defaults rooted at `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        Self {
            output_dir: path.clone(),
            project_path: path,
            device: None,
            flavor: None,
            notify: false,
            webhook: None,
            monitor_interval: Duration::from_secs(monitor::DEFAULT_MONITOR_INTERVAL_SECS),
            monitor_enabled: true,
        }
    }
}

/// A single captured Flutter error / exception.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlutterError {
    /// Sequential 1-based index within this run.
    pub number: usize,
    /// Short one-line description (first meaningful error line).
    pub title: String,
    /// Full raw lines that make up this error block.
    pub body: Vec<String>,
    /// Path to the `error_N.md` file written for this error.
    pub md_path: PathBuf,
}

/// Summary returned after `flutter run` exits (or is interrupted).
#[derive(Debug)]
pub struct FlutterRunReport {
    /// All errors captured during the run.
    pub errors: Vec<FlutterError>,
    /// The raw exit code of `flutter run` (None if the process was killed).
    pub exit_code: Option<i32>,
}

impl FlutterRunReport {
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Core runner
// ─────────────────────────────────────────────────────────────────────────────

/// Launch `flutter run`, stream output line-by-line, collect errors, write
/// markdown files, and notify on completion.
// LCOV_EXCL_START — spawns `flutter` subprocess; integration-tested via `falcon run` smoke; not unit-testable.
pub fn run_flutter_app(config: &FlutterRunConfig) -> Result<FlutterRunReport> {
    if !config.project_path.is_dir() {
        anyhow::bail!(
            "Flutter project directory does not exist: {}",
            config.project_path.display()
        );
    }
    std::fs::create_dir_all(&config.output_dir)
        .context("Failed to create output directory for error reports")?;

    // ── Build the command ────────────────────────────────────────────────────
    let mut cmd = Command::new(crate::program::flutter());
    cmd.arg("run");
    if let Some(device) = &config.device {
        cmd.args(["-d", device]);
    }
    if let Some(flavor) = &config.flavor {
        cmd.args(["--flavor", flavor]);
    }
    cmd.current_dir(&config.project_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    eprintln!(
        "\n  {} Launching Flutter app in {} …\n",
        "▸".bright_cyan().bold(),
        config.project_path.display().to_string().bright_white()
    );

    let mut child = cmd
        .spawn()
        .context("Failed to spawn `flutter run`. Is Flutter installed and on PATH?")?;

    // ── Stream stdout + stderr concurrently via a shared error collector ─────
    let errors: Arc<Mutex<Vec<FlutterError>>> = Arc::new(Mutex::new(Vec::new()));
    let output_dir = config.output_dir.clone();

    // ── Spawn the live monitor (if enabled) — owns its own tokio runtime ────
    // Both pump threads need read-only access to the handle so they can call
    // `notify_vm_uri`. After both pumps exit we'll `try_unwrap` the Arc and
    // call `shutdown` (which joins the monitor thread).
    let monitor_handle = monitor::spawn_monitor(
        config.monitor_enabled,
        config.monitor_interval,
        Arc::clone(&errors),
    );
    let monitor_shared: Arc<Option<monitor::MonitorHandle>> = Arc::new(monitor_handle);

    // Read stdout
    let stdout = child.stdout.take().expect("stdout was piped");
    let errors_stdout = Arc::clone(&errors);
    let output_dir_stdout = output_dir.clone();
    let monitor_stdout = Arc::clone(&monitor_shared);
    let stdout_thread = std::thread::spawn(move || {
        stream_lines(
            BufReader::new(stdout),
            &errors_stdout,
            &output_dir_stdout,
            "stdout",
            monitor_stdout.as_ref().as_ref(),
        );
    });

    // Read stderr
    let stderr = child.stderr.take().expect("stderr was piped");
    let errors_stderr = Arc::clone(&errors);
    let output_dir_stderr = output_dir.clone();
    let monitor_stderr = Arc::clone(&monitor_shared);
    let stderr_thread = std::thread::spawn(move || {
        stream_lines(
            BufReader::new(stderr),
            &errors_stderr,
            &output_dir_stderr,
            "stderr",
            monitor_stderr.as_ref().as_ref(),
        );
    });

    stdout_thread.join().ok();
    stderr_thread.join().ok();

    let exit_status = child.wait().ok();
    let exit_code = exit_status.and_then(|s| s.code());

    // ── Shut down the monitor before printing the run summary ───────────────
    // Both pump threads have already been joined above so the only remaining
    // Arc reference is `monitor_shared`. If `try_unwrap` ever fails (some
    // future refactor adds another clone) we'll fall back to letting Drop
    // shut the monitor down as the Arc goes out of scope.
    if let Ok(Some(handle)) = Arc::try_unwrap(monitor_shared) {
        handle.shutdown();
    }

    let mut collected = errors.lock().unwrap();

    // Re-number sequentially (threads may have raced on numbering)
    for (i, err) in collected.iter_mut().enumerate() {
        err.number = i + 1;
    }

    let report = FlutterRunReport {
        errors: collected.clone(),
        exit_code,
    };

    // ── Console summary ──────────────────────────────────────────────────────
    print_run_summary(&report);

    // ── Notifications ────────────────────────────────────────────────────────
    if report.has_errors() {
        if config.notify {
            let msg = format!(
                "{} error{} found — see {}",
                report.errors.len(),
                if report.errors.len() == 1 { "" } else { "s" },
                config.output_dir.display()
            );
            send_os_notification("Falcon — Flutter Errors", &msg);
        }

        if let Some(webhook_url) = &config.webhook {
            if let Err(e) = send_webhook(&report, webhook_url, &config.project_path) {
                eprintln!("  {} Webhook notification failed: {}", "!".yellow(), e);
            }
        }
    }

    Ok(report)
}
// LCOV_EXCL_STOP
// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests;

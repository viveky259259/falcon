//! `preflight`: a cheap readiness check to run before any screenshot.
//!
//! In a few seconds, without capturing the screen, it answers: is a Flutter
//! SDK on PATH, which devices are available, is the project ready, is there
//! an app session from `run_app`, and if so is its VM Service reachable and
//! which route it is on. Each check has its own deadline; one that cannot
//! answer in time is reported as `unknown` with a reason, never as a failure
//! of the whole call. `next_steps` turns the result into concrete actions.

mod probe;
mod project;
mod steps;
mod text;

use serde::Serialize;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub use probe::{clip, parse_devices, parse_sdk_version, summarize_vm_events};
pub use project::check_project;
pub use steps::next_steps;
pub use text::render_text;

/// Deadline for `flutter --version --machine`.
pub const SDK_TIMEOUT: Duration = Duration::from_secs(5);
/// Deadline for `flutter devices --machine` (which itself waits 1s for
/// wireless devices).
pub const DEVICES_TIMEOUT: Duration = Duration::from_secs(6);
/// Deadline for connecting to the VM Service and reading isolate and route.
pub const VM_TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Missing,
    Unknown,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SdkInfo {
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub emulator: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DevicesInfo {
    pub status: Status,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub available: Vec<Device>,
    /// Devices Flutter lists but cannot run this project on.
    #[serde(skip_serializing_if = "is_zero")]
    pub unsupported: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PubGet {
    Done,
    Missing,
    /// pubspec.yaml changed after the last `pub get`.
    Stale,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectInfo {
    pub status: Status,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flutter_app: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pub_get: Option<PubGet>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// What `run_app` last did on `reload`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReloadSummary {
    pub ok: bool,
    pub mode: String,
    pub secs_ago: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// The `run_app` session as the MCP server sees it. Built by
/// `mcp::app_session::preflight_snapshot`; plain data so it can be faked.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSnapshot {
    pub running: bool,
    pub project: PathBuf,
    pub device: Option<String>,
    pub uptime_secs: u64,
    pub vm_service_uri: Option<String>,
    pub log_cursor: u64,
    pub last_reload: Option<ReloadSummary>,
    /// Errors logged since the last reload (or since start).
    pub recent_errors: usize,
    /// The log cursor `recent_errors` counts from, for `logs {"since": …}`.
    pub errors_since: u64,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// No `run_app` session (or not knowable, e.g. from the CLI).
    None,
    Running,
    /// `run_app` started an app that has since exited.
    Exited,
    /// No session, but the caller passed `attach`.
    Attached,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionInfo {
    pub state: SessionState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uptime_secs: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_cursor: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_reload: Option<ReloadSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_errors: Option<usize>,
    /// Log cursor `recent_errors` counts from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors_since: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

/// What the VM Service says about the running app.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppInfo {
    /// `ok` when the VM Service answered, `unknown` when it did not,
    /// `skipped` when there is no app to ask.
    pub vm_service: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// `running`, or `paused (<pause kind>)`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isolate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_frame_secs_ago: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl AppInfo {
    pub fn skipped() -> Self {
        AppInfo {
            vm_service: Status::Skipped,
            route: None,
            isolate: None,
            last_frame_secs_ago: None,
            reason: None,
        }
    }

    pub fn unknown(reason: impl Into<String>) -> Self {
        AppInfo {
            vm_service: Status::Unknown,
            reason: Some(reason.into()),
            ..AppInfo::skipped()
        }
    }

    pub fn is_paused(&self) -> bool {
        self.isolate.as_deref().is_some_and(|s| s != "running")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PreflightReport {
    /// An app is running, its VM Service answers and it is not paused:
    /// widget_tree, interact and screenshot will work.
    pub ready: bool,
    pub elapsed_ms: u64,
    pub sdk: SdkInfo,
    pub devices: DevicesInfo,
    pub project: ProjectInfo,
    pub session: SessionInfo,
    pub app: AppInfo,
    pub next_steps: Vec<String>,
}

pub struct PreflightOptions {
    pub path: PathBuf,
    /// A VM Service URI to probe instead of the session's.
    pub attach: Option<String>,
    /// Run `flutter devices` (the slowest check, about 2s).
    pub list_devices: bool,
    pub session: Option<SessionSnapshot>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Run every check concurrently, each under its own deadline. Never fails.
pub fn run(opts: PreflightOptions) -> PreflightReport {
    let started = Instant::now();
    let project = check_project(&opts.path);
    let session = session_info(opts.session.as_ref(), opts.attach.is_some());
    let uri = opts.attach.clone().or_else(|| {
        opts.session
            .as_ref()
            .filter(|s| s.running)
            .and_then(|s| s.vm_service_uri.clone())
    });
    let cwd = if opts.path.is_dir() {
        opts.path.clone()
    } else {
        std::env::temp_dir()
    };
    let (sdk, devices, app) = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt.block_on(async {
            tokio::join!(
                probe::sdk(&cwd, SDK_TIMEOUT),
                async {
                    if opts.list_devices {
                        probe::devices(&cwd, DEVICES_TIMEOUT).await
                    } else {
                        probe::devices_skipped()
                    }
                },
                async {
                    match &uri {
                        Some(uri) => probe::vm(uri, VM_TIMEOUT).await,
                        None => AppInfo::skipped(),
                    }
                }
            )
        }),
        Err(e) => {
            let reason = format!("could not start async runtime: {e}");
            (
                probe::sdk_unknown(&reason),
                probe::devices_unknown(&reason),
                AppInfo::unknown(reason),
            )
        }
    };
    let mut report = PreflightReport {
        ready: false,
        elapsed_ms: 0,
        sdk,
        devices,
        project,
        session,
        app,
        next_steps: Vec::new(),
    };
    report.ready = is_ready(&report);
    report.next_steps = next_steps(&report, &opts.path);
    report.elapsed_ms = started.elapsed().as_millis() as u64;
    report
}

fn is_ready(r: &PreflightReport) -> bool {
    matches!(
        r.session.state,
        SessionState::Running | SessionState::Attached
    ) && r.app.vm_service == Status::Ok
        && !r.app.is_paused()
}

/// The session part of the report, from the snapshot `run_app` keeps.
pub fn session_info(snapshot: Option<&SessionSnapshot>, attached: bool) -> SessionInfo {
    let empty = |state| SessionInfo {
        state,
        project: None,
        device: None,
        uptime_secs: None,
        log_cursor: None,
        last_reload: None,
        recent_errors: None,
        errors_since: None,
        last_error: None,
    };
    match snapshot {
        None if attached => empty(SessionState::Attached),
        None => empty(SessionState::None),
        Some(s) => SessionInfo {
            state: if s.running {
                SessionState::Running
            } else {
                SessionState::Exited
            },
            project: Some(s.project.display().to_string()),
            device: s.device.clone(),
            uptime_secs: s.running.then_some(s.uptime_secs),
            log_cursor: Some(s.log_cursor),
            last_reload: s.last_reload.clone(),
            recent_errors: Some(s.recent_errors),
            errors_since: Some(s.errors_since),
            last_error: s.last_error.clone(),
        },
    }
}

#[cfg(test)]
mod tests;

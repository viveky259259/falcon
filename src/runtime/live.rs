use super::connection::VmServiceClient;
use super::tools::{
    collect_logging_report, collect_memory_report, collect_network_report, connect_client,
    LoggingToolReport, MemoryToolReport, NetworkToolReport,
};
use anyhow::Result;
use colored::Colorize;
use regex::Regex;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

const DEFAULT_MEMORY_WARN_MB: f64 = 200.0;
const DEFAULT_MEMORY_ERROR_MB: f64 = 350.0;
const DEFAULT_SLOW_REQUEST_MS: f64 = 1500.0;

mod detect;

use detect::*;

/// Print a line of the human-readable session log: to stdout normally, or to
/// stderr when stdout is reserved for the `--json` report.
macro_rules! say {
    ($to_stderr:expr) => {
        if $to_stderr {
            eprintln!()
        } else {
            println!()
        }
    };
    ($to_stderr:expr, $($arg:tt)*) => {
        if $to_stderr {
            eprintln!($($arg)*)
        } else {
            println!($($arg)*)
        }
    };
}

#[derive(Debug, Clone)]
pub struct LiveConfig {
    pub project_path: PathBuf,
    pub attach_uri: Option<String>,
    pub duration: Duration,
    pub interval: Duration,
    pub memory_warn_mb: f64,
    pub memory_error_mb: f64,
    pub slow_request_ms: f64,
    /// Print the session log to stderr so stdout carries only the JSON report.
    pub json: bool,
}

impl Default for LiveConfig {
    fn default() -> Self {
        Self {
            project_path: PathBuf::from("."),
            attach_uri: None,
            duration: Duration::from_secs(30),
            interval: Duration::from_secs(10),
            memory_warn_mb: DEFAULT_MEMORY_WARN_MB,
            memory_error_mb: DEFAULT_MEMORY_ERROR_MB,
            slow_request_ms: DEFAULT_SLOW_REQUEST_MS,
            json: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum LiveIssueSeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum LiveIssueCategory {
    Layout,
    Runtime,
    Network,
    Memory,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveIssue {
    pub fingerprint: String,
    pub severity: LiveIssueSeverity,
    pub category: LiveIssueCategory,
    pub title: String,
    pub summary: String,
    pub evidence: Vec<String>,
    pub suggested_fix: String,
    pub source_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveIterationReport {
    pub iteration: usize,
    pub memory: MemoryToolReport,
    pub network: NetworkToolReport,
    pub logging: LoggingToolReport,
    pub new_issue_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveReport {
    pub vm_service_uri: String,
    pub total_iterations: usize,
    pub issues: Vec<LiveIssue>,
    pub iterations: Vec<LiveIterationReport>,
}

pub async fn run_live_session(config: &LiveConfig) -> Result<LiveReport> {
    let (vm_uri, _) = connect_client(&config.project_path, config.attach_uri.as_deref()).await?;
    let to_stderr = config.json;

    say!(to_stderr);
    say!(
        to_stderr,
        "{}",
        "╔══════════════════════════════════════════════════╗".bright_cyan()
    );
    say!(
        to_stderr,
        "{}",
        "║              FALCON Live Runtime               ║".bright_cyan()
    );
    say!(
        to_stderr,
        "{}",
        "╚══════════════════════════════════════════════════╝".bright_cyan()
    );
    say!(to_stderr);
    say!(to_stderr, "{} {}", "VM Service:".bright_cyan(), vm_uri);
    say!(
        to_stderr,
        "{} {}s (window {}s)",
        "Session:".bright_cyan(),
        config.duration.as_secs(),
        config.interval.as_secs()
    );

    let iterations = std::cmp::max(
        1usize,
        (config.duration.as_secs_f64() / config.interval.as_secs_f64()).ceil() as usize,
    );

    let mut seen = HashSet::new();
    let mut issues = Vec::new();
    let mut iteration_reports = Vec::new();

    for iteration in 0..iterations {
        say!(to_stderr);
        say!(
            to_stderr,
            "{} {}",
            "Window".bright_white().bold(),
            format!("#{}", iteration + 1).bright_white()
        );

        let logging_window = config.interval;
        let network_window = config.interval;

        let (memory, network, logging) = tokio::join!(
            collect_memory_once(&vm_uri),
            collect_network_once(&vm_uri, network_window),
            collect_logging_once(&vm_uri, logging_window),
        );

        let memory = memory?;
        let network = network?;
        let logging = logging?;

        let detected = detect_issues(
            &config.project_path,
            &memory,
            &network,
            &logging,
            config.memory_warn_mb,
            config.memory_error_mb,
            config.slow_request_ms,
        );

        let mut new_issue_count = 0usize;
        for issue in detected {
            if seen.insert(issue.fingerprint.clone()) {
                new_issue_count += 1;
                print_issue(&issue, to_stderr);
                issues.push(issue);
            }
        }

        if new_issue_count == 0 {
            say!(
                to_stderr,
                "{} No new runtime issues detected in this window",
                "✓".green()
            );
        }

        iteration_reports.push(LiveIterationReport {
            iteration: iteration + 1,
            memory,
            network,
            logging,
            new_issue_count,
        });
    }

    say!(to_stderr);
    print_summary(&issues, to_stderr);

    Ok(LiveReport {
        vm_service_uri: vm_uri,
        total_iterations: iterations,
        issues,
        iterations: iteration_reports,
    })
}

async fn collect_memory_once(vm_uri: &str) -> Result<MemoryToolReport> {
    let client = attach_client(vm_uri).await?;
    collect_memory_report(&client, vm_uri).await
}

async fn collect_network_once(vm_uri: &str, duration: Duration) -> Result<NetworkToolReport> {
    let client = attach_client(vm_uri).await?;
    collect_network_report(&client, vm_uri, duration).await
}

async fn collect_logging_once(vm_uri: &str, duration: Duration) -> Result<LoggingToolReport> {
    let client = attach_client(vm_uri).await?;
    collect_logging_report(&client, vm_uri, duration).await
}

async fn attach_client(vm_uri: &str) -> Result<VmServiceClient> {
    let client = VmServiceClient::connect(vm_uri).await?;
    client.enable_extensions().await?;
    Ok(client)
}

fn print_issue(issue: &LiveIssue, to_stderr: bool) {
    let severity = match issue.severity {
        LiveIssueSeverity::Warning => "WARNING".yellow().bold(),
        LiveIssueSeverity::Error => "ERROR".red().bold(),
    };
    say!(
        to_stderr,
        "{} {} [{}]",
        severity,
        issue.title.bold(),
        format!("{:?}", issue.category).to_lowercase()
    );
    say!(to_stderr, "  {}", issue.summary);
    if let Some(source_hint) = &issue.source_hint {
        say!(to_stderr, "  {} {}", "Source:".bright_cyan(), source_hint);
    }
    if !issue.evidence.is_empty() {
        say!(to_stderr, "  {}", "Evidence:".bright_cyan());
        for line in issue.evidence.iter().take(4) {
            say!(to_stderr, "    - {}", line);
        }
    }
    say!(
        to_stderr,
        "  {} {}",
        "Next:".bright_cyan(),
        issue.suggested_fix
    );
}

fn print_summary(issues: &[LiveIssue], to_stderr: bool) {
    let warnings = issues
        .iter()
        .filter(|issue| issue.severity == LiveIssueSeverity::Warning)
        .count();
    let errors = issues
        .iter()
        .filter(|issue| issue.severity == LiveIssueSeverity::Error)
        .count();

    say!(
        to_stderr,
        "{}",
        "Live session summary".bright_white().bold()
    );
    say!(
        to_stderr,
        "  {} {}",
        "Total issues:".bright_cyan(),
        issues.len()
    );
    say!(to_stderr, "  {} {}", "Errors:".bright_cyan(), errors);
    say!(to_stderr, "  {} {}", "Warnings:".bright_cyan(), warnings);
}

#[cfg(test)]
mod tests;

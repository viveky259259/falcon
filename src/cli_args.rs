//! Command-line argument and subcommand definitions (clap).
//!
//! Extracted from `main.rs` to keep the binary entry point thin. These are
//! purely declarative clap definitions; all dispatch logic lives in `main.rs`.

use clap::Parser;

#[derive(Parser)]
#[command(
    name = "falcon",
    version,
    about = "Falcon — Rust-powered static analysis for Flutter/Dart",
    long_about = "A blazing-fast static analysis tool for Flutter and Dart projects.\nAnalyzes code metrics, enforces lint rules, and detects unused code.",
    after_long_help = GROUPED_HELP,
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

const GROUPED_HELP: &str = r#"
SEMANTIC COMMAND GROUPS:

  Analysis          check, graph, metrics, ai-score, cognitive-complexity, codebase-intel
  Code Checks       check-unused-code, check-unused-files, check-cycles, check-async,
                    check-widgets, check-dead-code, check-layers, check-imports,
                    check-platform, check-codegen, check-perf, check-unused-params,
                    check-unused-l10n, check-dependencies, check-promoted-deps
  Comparison        compare-branches, compare-reports, compare, history
  AI Intelligence   ai-score, ai-report, provenance, conventions, drift, predict,
                    discover-rules, refactor-sim, test-gen, vuln-scan
  CI/CD             pr-comment, webhook, export, fix
  Tracking          trends, history, benchmark, score-track, perf-track, fix-track
  Configuration     init, validate, explain, preset, suppress, baseline, self-tune
  App Management    manage, review, watch, runtime-check, live, screenshot, devtools, workspace
  Flutter Quality   asset-audit, theme-audit, l10n-coverage, deeplink-validate,
                    animation-audit, golden-gen
  Integration       mcp, api
  Flutter SDK       flutter (passthrough — every flutter subcommand: run, build, test, pub, doctor, …)
  Enterprise        cloud, enterprise, certify, marketplace
  Setup             init, update

Use 'falcon <command> --help' for details on any command.
"#;
mod args;
mod commands;
mod config_actions;
mod formats;
mod platform_actions;
mod session_actions;
mod x_action;

pub use args::*;
pub use commands::*;
pub use config_actions::*;
pub use formats::*;
pub use platform_actions::*;
pub use session_actions::*;
pub use x_action::*;

/// `--last N` for history listings: zero would list nothing and read as
/// "no data recorded yet".
fn parse_positive_count(raw: &str) -> Result<usize, String> {
    match raw.parse::<usize>() {
        Ok(0) => Err("must be at least 1".to_string()),
        Ok(n) => Ok(n),
        Err(e) => Err(e.to_string()),
    }
}

/// `trends --last N` compares the oldest and newest of N snapshots, so it
/// needs at least two.
fn parse_at_least_two(raw: &str) -> Result<usize, String> {
    match raw.parse::<usize>() {
        Ok(n) if n < 2 => Err("must be at least 2 (trends compare two snapshots)".to_string()),
        Ok(n) => Ok(n),
        Err(e) => Err(e.to_string()),
    }
}

fn parse_non_empty(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        Err("must not be empty".to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests;

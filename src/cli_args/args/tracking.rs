//! Argument structs for the tracking and history subcommands of `Commands`.
//!
//! Each struct holds the flags of one `Commands` variant; doc comments and
//! clap attributes are the variant's original ones, so help text is unchanged.

use clap::Args;
use std::path::PathBuf;

use crate::cli_args::*;

#[derive(Args)]
pub struct FixArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Preview fixes without applying
    #[arg(long)]
    pub preview: bool,

    /// Path to falcon.yaml config
    #[arg(short, long)]
    pub config: Option<PathBuf>,
}

#[derive(Args)]
pub struct TrendsArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Number of recent snapshots to compare (at least 2)
    #[arg(long, default_value = "10", value_parser = parse_at_least_two)]
    pub last: usize,
}

#[derive(Args)]
pub struct RuleImpactArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct BenchmarkArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct HistoryArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct PerfTrackArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Show history instead of recording a new snapshot
    #[arg(long)]
    pub history: bool,

    /// Number of recent entries to show
    #[arg(long, default_value = "20", value_parser = parse_positive_count)]
    pub last: usize,
}

#[derive(Args)]
pub struct BenchmarkDbArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// AI tool name (cursor, copilot, claude, gemini, human); with
    /// --summary, limits the summary to this tool
    #[arg(long, value_parser = parse_non_empty)]
    pub tool: Option<String>,

    /// Show benchmark summary instead of recording
    #[arg(long)]
    pub summary: bool,
}

#[derive(Args)]
pub struct FixTrackArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Rule name (for recording; with --report, limits the report to this rule)
    #[arg(long, value_parser = parse_non_empty)]
    pub rule: Option<String>,

    /// Fix outcome (accepted, rejected, modified)
    #[arg(long)]
    pub outcome: Option<String>,

    /// File where fix was applied
    #[arg(long)]
    pub file: Option<String>,

    /// Show effectiveness report
    #[arg(long)]
    pub report: bool,
}

#[derive(Args)]
pub struct ScoreTrackArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Show history instead of recording a new snapshot
    #[arg(long)]
    pub history: bool,

    /// Number of recent entries to show
    #[arg(long, default_value = "20", value_parser = parse_positive_count)]
    pub last: usize,
}

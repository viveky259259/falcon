//! Argument structs for the AI intelligence, reporting and comparison subcommands of `Commands`.
//!
//! Each struct holds the flags of one `Commands` variant; doc comments and
//! clap attributes are the variant's original ones, so help text is unchanged.

use clap::Args;
use std::path::PathBuf;

use crate::cli_args::*;

#[derive(Args)]
pub struct AiArgs {
    #[command(subcommand)]
    pub action: AiAction,
}

#[derive(Args)]
pub struct ReviewArgs {
    /// Path to project root
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Git ref to diff against (e.g., HEAD~1, main, origin/main)
    #[arg(long, alias = "base-ref", default_value = "HEAD~1")]
    pub diff: String,

    /// Output format
    #[arg(long, default_value = "gh")]
    pub format: ReviewFormat,

    /// Review strictness level
    #[arg(long, default_value = "standard")]
    pub strictness: falcon::review::pr_review::ReviewStrictness,

    /// Only report findings not present in this baseline file
    #[arg(long, value_name = "FILE")]
    pub baseline: Option<PathBuf>,

    /// Rewrite the baseline file with the current review findings
    #[arg(long, value_name = "FILE")]
    pub update_baseline: Option<PathBuf>,

    /// Run dart analyze as a semantic co-pilot and defer same-line Falcon findings
    #[arg(long)]
    pub semantic: bool,

    /// Keep Falcon findings even when dart analyze reports the same line
    #[arg(long = "no-defer-to-analyzer", alias = "no-defer")]
    pub no_defer_to_analyzer: bool,
}

#[derive(Args)]
pub struct PluginArgs {
    #[command(subcommand)]
    pub action: PluginAction,
}

#[derive(Args)]
pub struct DashboardArgs {
    #[command(subcommand)]
    pub action: DashboardAction,
}

#[derive(Args)]
pub struct ExportArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Export format
    #[arg(long, default_value = "json")]
    pub format: ExportFormat,

    /// Output file (optional, prints to stdout if not specified)
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Webhook URL (for webhook format)
    #[arg(long)]
    pub webhook_url: Option<String>,
}

#[derive(Args)]
pub struct MigrateFromDcmArgs {
    /// Path to DCM analysis_options.yaml, or a project directory containing one
    #[arg(default_value = "analysis_options.yaml")]
    pub config_path: PathBuf,

    /// Output path for falcon.yaml
    #[arg(long, default_value = ".")]
    pub output: PathBuf,
}

#[derive(Args)]
pub struct RuleDocsArgs {
    /// Output format (console or markdown)
    #[arg(long, default_value = "console")]
    pub format: DocFormat,

    /// Output file for markdown format
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

#[derive(Args)]
pub struct CompareArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct CompareReportsArgs {
    /// Path to project (where .falcon-data/ lives)
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Run number for baseline (1-based, from `falcon history`)
    #[arg(long, default_value = "0")]
    pub run1: usize,

    /// Run number for comparison (1-based, 0 = latest)
    #[arg(long, default_value = "0")]
    pub run2: usize,

    /// Output HTML comparison report
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

#[derive(Args)]
pub struct CompareBranchesArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Base branch (e.g. main)
    #[arg(long)]
    pub base: String,

    /// Branch to compare against base
    #[arg(long)]
    pub branch: String,

    /// Output HTML comparison report
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Path to falcon.yaml config
    #[arg(short, long)]
    pub config: Option<PathBuf>,
}

#[derive(Args)]
pub struct ShowcaseArgs {
    /// Paths to projects to analyze
    pub paths: Vec<PathBuf>,

    /// Output format (console or markdown)
    #[arg(long, default_value = "console")]
    pub format: DocFormat,

    /// Output file for markdown format
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

#[derive(Args)]
pub struct CommunityArgs {
    #[command(subcommand)]
    pub action: CommunityAction,
}

#[derive(Args)]
pub struct AiReportArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format (console or markdown)
    #[arg(long, default_value = "console")]
    pub format: DocFormat,

    /// Output file for markdown format
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

#[derive(Args)]
pub struct ProvenanceArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Show per-file details
    #[arg(long)]
    pub verbose: bool,
}

#[derive(Args)]
pub struct PrCommentArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// GitHub repository owner
    #[arg(long)]
    pub owner: Option<String>,

    /// GitHub repository name
    #[arg(long)]
    pub repo: Option<String>,

    /// PR number
    #[arg(long)]
    pub pr: Option<u32>,

    /// Only print the comment body without posting
    #[arg(long)]
    pub dry_run: bool,

    /// Path to falcon.yaml config
    #[arg(short, long)]
    pub config: Option<PathBuf>,
}

#[derive(Args)]
pub struct WebhookArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Webhook URL
    #[arg(long)]
    pub url: String,

    /// Event type (analysis, score, drift)
    #[arg(long, default_value = "analysis")]
    pub event: String,
}

#[derive(Args)]
pub struct RefactorSimArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Refactoring scenario
    #[arg(long)]
    pub scenario: falcon::analysis::refactor_sim::RefactorScenario,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct TestGenArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Write test files to disk
    #[arg(long)]
    pub write: bool,
}

#[derive(Args)]
pub struct VulnScanArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct AiProfileArgs {
    /// Path to project (reads benchmark-db)
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct DiscoverRulesArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct LearnArgs {
    /// Path to project to record
    #[arg(default_value = ".")]
    pub project: PathBuf,

    /// Path to the learning database (defaults to current dir)
    #[arg(long, default_value = ".")]
    pub db: PathBuf,

    /// Show insights instead of recording
    #[arg(long)]
    pub insights: bool,
}

#[derive(Args)]
pub struct PredictArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct UpgradeCheckArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct ConventionsArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

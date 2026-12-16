//! Argument structs for the analysis and graph subcommands of `Commands`.
//!
//! Each struct holds the flags of one `Commands` variant; doc comments and
//! clap attributes are the variant's original ones, so help text is unchanged.

use clap::Args;
use std::path::PathBuf;

use crate::cli_args::*;

#[derive(Args)]
pub struct AnalyzeArgs {
    /// Path to analyze (defaults to current directory)
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(short, long, default_value = "console")]
    pub format: OutputFormat,

    /// Output file path (for file-based formats). Defaults to the
    /// project's .falcon-data/outputs/reports/, or falcon-report.html
    /// outside a Flutter project
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Path to falcon.yaml config
    #[arg(short, long)]
    pub config: Option<PathBuf>,

    /// Only analyze files changed since this git ref (e.g. HEAD~1, main)
    #[arg(long)]
    pub since: Option<String>,

    /// Only report findings not present in this baseline file
    #[arg(long, value_name = "FILE")]
    pub baseline: Option<PathBuf>,

    /// Rewrite the baseline file with the current findings
    #[arg(long, value_name = "FILE")]
    pub update_baseline: Option<PathBuf>,

    /// Run dart analyze as a semantic co-pilot and defer same-line Falcon findings
    #[arg(long)]
    pub semantic: bool,

    /// Keep Falcon findings even when dart analyze reports the same line
    #[arg(long = "no-defer-to-analyzer", alias = "no-defer")]
    pub no_defer_to_analyzer: bool,

    /// Minimum severity to fail on (error, warning, info)
    #[arg(long, default_value = "error")]
    pub fail_on: FailLevel,

    /// Apply a named rule preset (recommended, strict, flutter, riverpod, bloc, performance, ai-generated)
    #[arg(long)]
    pub preset: Option<String>,

    /// Skip automatic project graph persistence
    #[arg(long, conflicts_with = "graph_output")]
    pub no_graph: bool,

    /// Save the project graph to this path instead of .falcon-data/project-graph.json
    #[arg(long, value_name = "FILE")]
    pub graph_output: Option<PathBuf>,

    /// Do not report unused public declarations (unused-code), for packages whose API is used elsewhere
    #[arg(long)]
    pub exclude_public_api: bool,
}

#[derive(Args)]
pub struct GraphArgs {
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// Write graph JSON to a file instead of stdout
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    #[arg(short, long)]
    pub config: Option<PathBuf>,
}

#[derive(Args)]
pub struct SmellsArgs {
    /// Path to analyze (defaults to current directory)
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(short, long, default_value = "console")]
    pub format: OutputFormat,

    /// Output file path (for file-based formats)
    #[arg(short, long, default_value = "falcon-report.html")]
    pub output: PathBuf,

    /// Path to falcon.yaml config
    #[arg(short, long)]
    pub config: Option<PathBuf>,

    /// Maximum issues to print per category in console output
    #[arg(long, default_value_t = 20)]
    pub limit: usize,
}

#[derive(Args)]
pub struct MetricsArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(short, long, default_value = "console")]
    pub format: OutputFormat,

    /// Output file path (for file-based formats)
    #[arg(short, long, default_value = "falcon-report.html")]
    pub output: PathBuf,

    /// Path to falcon.yaml config
    #[arg(short, long)]
    pub config: Option<PathBuf>,
}

#[derive(Args)]
pub struct ArchMapArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output HTML report path
    #[arg(short, long, default_value = "falcon-arch-map.html")]
    pub output: PathBuf,

    /// Skip HTML report (console only)
    #[arg(long)]
    pub no_html: bool,

    /// Print machine-readable JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct DepGraphArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Show dependents of a specific file
    #[arg(long)]
    pub file: Option<PathBuf>,
}

#[derive(Args)]
pub struct CognitiveComplexityArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Threshold above which functions are flagged
    #[arg(long, default_value = "15")]
    pub threshold: u32,
}

#[derive(Args)]
pub struct CodebaseIntelArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct AiScoreArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Show README badge markdown
    #[arg(long)]
    pub badge: bool,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,

    /// Output format
    #[arg(long, value_enum)]
    pub format: Option<ScoreFormat>,
}

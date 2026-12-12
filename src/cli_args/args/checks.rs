//! Argument structs for the code-check subcommands of `Commands`.
//!
//! Each struct holds the flags of one `Commands` variant; doc comments and
//! clap attributes are the variant's original ones, so help text is unchanged.

use clap::Args;
use std::path::PathBuf;

use crate::cli_args::*;

#[derive(Args)]
pub struct CheckUnusedCodeArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(short, long, default_value = "console")]
    pub format: OutputFormat,

    /// Output file path (for file-based formats)
    #[arg(short, long, default_value = "falcon-report.html")]
    pub output: PathBuf,
}

#[derive(Args)]
pub struct CheckUnusedFilesArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(short, long, default_value = "console")]
    pub format: OutputFormat,

    /// Output file path (for file-based formats)
    #[arg(short, long, default_value = "falcon-report.html")]
    pub output: PathBuf,
}

#[derive(Args)]
pub struct CheckDependenciesArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(short, long, default_value = "console")]
    pub format: OutputFormat,

    /// Output file path (for file-based formats)
    #[arg(short, long, default_value = "falcon-report.html")]
    pub output: PathBuf,
}

#[derive(Args)]
pub struct CheckAssetsArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(long, value_enum, default_value = "text")]
    pub format: falcon::preflight::OutputFormat,
}

#[derive(Args)]
pub struct CheckA11yArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(long, value_enum, default_value = "text")]
    pub format: falcon::preflight::OutputFormat,
}

#[derive(Args)]
pub struct CheckPodsArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(long, value_enum, default_value = "text")]
    pub format: falcon::preflight::OutputFormat,

    /// Accepted for symmetry with check-platform-deps; check-pods keeps no
    /// cache and always reads podspecs from the pub cache
    #[arg(long)]
    pub refresh: bool,
}

#[derive(Args)]
pub struct CheckPlatformDepsArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(long, value_enum, default_value = "text")]
    pub format: falcon::preflight::OutputFormat,

    /// Refresh cached plugin metadata
    #[arg(long)]
    pub refresh: bool,

    /// Platform to check
    #[arg(long, value_enum)]
    pub platform: Option<falcon::preflight::TargetPlatform>,
}

#[derive(Args)]
pub struct CheckCyclesArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct CheckUnusedParamsArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(short, long, default_value = "console")]
    pub format: OutputFormat,

    /// Output file path
    #[arg(short, long, default_value = "falcon-report.html")]
    pub output: PathBuf,
}

#[derive(Args)]
pub struct CheckDeadCodeArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(short, long, default_value = "console")]
    pub format: OutputFormat,

    /// Output file path
    #[arg(short, long, default_value = "falcon-report.html")]
    pub output: PathBuf,
}

#[derive(Args)]
pub struct CheckUnusedL10nArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(short, long, default_value = "console")]
    pub format: OutputFormat,

    /// Output file path
    #[arg(short, long, default_value = "falcon-report.html")]
    pub output: PathBuf,
}

#[derive(Args)]
pub struct CheckPromotedDepsArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output format
    #[arg(short, long, default_value = "console")]
    pub format: OutputFormat,

    /// Output file path
    #[arg(short, long, default_value = "falcon-report.html")]
    pub output: PathBuf,
}

#[derive(Args)]
pub struct CheckUnusedConfidenceArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Minimum confidence threshold (0-100)
    #[arg(long, default_value = "0", value_parser = clap::value_parser!(u8).range(0..=100))]
    pub min_confidence: u8,

    /// Path to falcon.yaml config
    #[arg(short, long)]
    pub config: Option<PathBuf>,
}

#[derive(Args)]
pub struct CheckLayersArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct CheckImportsArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct CheckWidgetsArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct CheckAsyncArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct CheckPlatformArgs {
    /// Path to Flutter project root
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct CheckCodegenArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct CheckPerfArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

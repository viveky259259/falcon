//! Argument structs for the Flutter quality audit subcommands of `Commands`.
//!
//! Each struct holds the flags of one `Commands` variant; doc comments and
//! clap attributes are the variant's original ones, so help text is unchanged.

use clap::Args;
use std::path::PathBuf;

#[derive(Args)]
pub struct AssetAuditArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output HTML report path
    #[arg(short, long, default_value = "falcon-asset-report.html")]
    pub output: PathBuf,

    /// Size threshold in KB above which an image is flagged (default 200)
    #[arg(long, default_value = "200")]
    pub size_threshold_kb: u64,

    /// Skip HTML report
    #[arg(long)]
    pub no_html: bool,
}

#[derive(Args)]
pub struct ThemeAuditArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output HTML report path
    #[arg(short, long, default_value = "falcon-theme-report.html")]
    pub output: PathBuf,

    /// Skip HTML report
    #[arg(long)]
    pub no_html: bool,
}

#[derive(Args)]
pub struct L10nCoverageArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output HTML report path
    #[arg(short, long, default_value = "falcon-l10n-report.html")]
    pub output: PathBuf,

    /// Skip HTML report
    #[arg(long)]
    pub no_html: bool,
}

#[derive(Args)]
pub struct DeeplinkValidateArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output HTML report path
    #[arg(short, long, default_value = "falcon-deeplink-report.html")]
    pub output: PathBuf,

    /// Skip HTML report
    #[arg(long)]
    pub no_html: bool,
}

#[derive(Args)]
pub struct AnimationAuditArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output HTML report path
    #[arg(short, long, default_value = "falcon-animation-report.html")]
    pub output: PathBuf,

    /// Skip HTML report
    #[arg(long)]
    pub no_html: bool,
}

#[derive(Args)]
pub struct GoldenGenArgs {
    /// Path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Directory to write generated test files into (relative paths resolve against <PATH>)
    #[arg(short, long, default_value = "test/golden_generated")]
    pub output_dir: PathBuf,

    /// Preview what would be generated without writing files
    #[arg(long)]
    pub dry_run: bool,

    /// Output HTML report path
    #[arg(long, default_value = "falcon-golden-report.html")]
    pub html_output: PathBuf,

    /// Skip HTML report
    #[arg(long)]
    pub no_html: bool,
}

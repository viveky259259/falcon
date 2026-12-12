//! Argument structs for the configuration and setup subcommands of `Commands`.
//!
//! Each struct holds the flags of one `Commands` variant; doc comments and
//! clap attributes are the variant's original ones, so help text is unchanged.

use clap::Args;
use std::path::PathBuf;

use crate::cli_args::*;

#[derive(Args)]
pub struct InitArgs {
    /// Path where to create falcon.yaml
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct BaselineArgs {
    #[command(subcommand)]
    pub action: BaselineAction,
}

#[derive(Args)]
pub struct DocsArgs {
    /// Output directory for generated docs
    #[arg(default_value = "docs")]
    pub output: PathBuf,
}

#[derive(Args)]
pub struct ValidateArgs {
    /// Path containing falcon.yaml, or the config file itself
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct ExplainArgs {
    /// Rule name to explain (or 'list' to show all rules)
    pub rule: String,
}

#[derive(Args)]
pub struct PresetArgs {
    #[command(subcommand)]
    pub action: PresetAction,
}

#[derive(Args)]
pub struct UpdateArgs {
    /// Target version (e.g. 0.2.0). Omit for latest.
    #[arg(long)]
    pub version: Option<String>,

    /// List all available versions
    #[arg(long, conflicts_with = "version")]
    pub list: bool,
}

#[derive(Args)]
pub struct SuppressArgs {
    #[command(subcommand)]
    pub action: SuppressAction,
}

#[derive(Args)]
pub struct SelfTuneArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct XArgs {
    #[command(subcommand)]
    pub action: XAction,
}

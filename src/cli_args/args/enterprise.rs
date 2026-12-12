//! Argument structs for the cloud and enterprise subcommands of `Commands`.
//!
//! Each struct holds the flags of one `Commands` variant; doc comments and
//! clap attributes are the variant's original ones, so help text is unchanged.

use clap::Args;
use std::path::PathBuf;

use crate::cli_args::*;

#[derive(Args)]
pub struct CloudArgs {
    #[command(subcommand)]
    pub action: CloudAction,
}

#[derive(Args)]
pub struct EnterpriseArgs {
    #[command(subcommand)]
    pub action: EnterpriseAction,
}

#[derive(Args)]
pub struct MarketplaceArgs {
    /// Search query
    #[arg(default_value = "")]
    pub query: String,
}

#[derive(Args)]
pub struct CertifyArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct DriftArgs {
    /// Path to project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Only analyze files changed since this git ref (e.g. HEAD~1, main)
    #[arg(long)]
    pub since: Option<String>,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

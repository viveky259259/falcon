//! Argument structs for the environment diagnosis subcommands of `Commands`.
//!
//! Each struct holds the flags of one `Commands` variant; doc comments and
//! clap attributes are the variant's original ones, so help text is unchanged.

use clap::Args;
use std::path::PathBuf;

use crate::cli_args::*;

#[derive(Args)]
pub struct DoctorArgs {
    /// Path to the Flutter project (defaults to current directory)
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Apply fixes without asking to confirm each one. Any
    /// non-interactive session (CI, a pipe, no TTY) already installs
    /// unattended on --fix alone, answering every question with its
    /// recommended default — --yes is not required for that.
    #[arg(long)]
    pub fix: bool,

    /// Accept the recommended answer to every decision question and never
    /// prompt. Non-interactive sessions (CI, a pipe, no TTY) already
    /// behave this way without --yes; this flag matters only for an
    /// interactive terminal that should not be asked.
    #[arg(long)]
    pub yes: bool,

    /// Print the plan without executing anything
    #[arg(long)]
    pub dry_run: bool,

    /// Only run these checks (flutter, dart, cocoapods, android, xcode)
    #[arg(long, value_delimiter = ',')]
    pub only: Vec<String>,

    /// Skip these checks
    #[arg(long, value_delimiter = ',')]
    pub skip: Vec<String>,

    /// Flutter channel to install
    #[arg(long, value_enum)]
    pub channel: Option<FlutterChannel>,

    /// Flutter version to install (x.y.z, `latest`, or `project`)
    #[arg(long)]
    pub flutter_version: Option<String>,

    /// Directory to install the SDK into
    #[arg(long)]
    pub dir: Option<PathBuf>,

    /// Output format
    #[arg(long, value_enum, default_value = "text")]
    pub format: DoctorFormat,

    /// Skip fetching the Flutter release manifest — no network access.
    /// Diagnosis itself never needs the network; without a manifest,
    /// any offered fix degrades to a manual instruction instead of an
    /// automatic install.
    #[arg(long)]
    pub offline: bool,
}

#[derive(Args)]
pub struct PreflightArgs {
    /// Path to the Flutter project (defaults to current directory)
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// VM Service URI of a running debug app to check
    #[arg(long)]
    pub attach: Option<String>,

    /// Skip `flutter devices` (the slowest check)
    #[arg(long)]
    pub no_devices: bool,

    /// Output format
    #[arg(long, value_enum, default_value = "text")]
    pub format: DoctorFormat,
}

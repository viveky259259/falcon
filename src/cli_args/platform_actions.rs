//! Sub-actions for cloud, enterprise and app-management commands.

use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum CloudAction {
    /// Initialize cloud config for a team
    Init {
        /// Team name
        #[arg(long)]
        team: String,

        /// Config root path
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Register a project
    #[command(name = "add-project")]
    AddProject {
        /// Project name
        #[arg(long)]
        name: String,

        /// Path to the project
        #[arg(long)]
        project_path: String,

        /// Config root path
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Show team dashboard
    Dashboard {
        /// Config root path
        #[arg(default_value = ".")]
        path: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum EnterpriseAction {
    /// Initialize enterprise policies
    Init {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Check policies against project
    Check {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Generate compliance report
    Compliance {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output file
        #[arg(short, long)]
        output: Option<PathBuf>,
    },

    /// Show audit log
    Audit {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Number of entries to show
        #[arg(long, default_value = "20")]
        last: usize,
    },
}

#[derive(Subcommand)]
pub enum ManageAction {
    /// Project health dashboard (unified score across all dimensions)
    Health {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Dependency health analysis (unused, outdated, security)
    Deps {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Architecture governance (layer enforcement, violations, hotspots)
    Arch {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Maintenance advisor (cleanup tasks, tech debt, auto-fix pipeline)
    Maint {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Build optimization (assets, config, code size)
    Build {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Run ALL management analyses at once
    All {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,
    },
}

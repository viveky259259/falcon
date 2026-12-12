//! Sub-actions for configuration, AI, agent and skill management commands.

use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum SuppressAction {
    /// Add a suppression for a rule
    Add {
        /// Rule name
        #[arg(long)]
        rule: String,

        /// File path
        #[arg(long)]
        file: String,

        /// Line number, 1-based (optional)
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
        line: Option<u64>,

        /// Reason for suppression
        #[arg(long)]
        reason: String,

        /// Category: false-positive, wont-fix, acknowledged, deferred
        #[arg(long, default_value = "acknowledged")]
        category: String,

        /// Project root
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },

    /// Show suppression statistics
    Stats {
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// List all suppressions
    List {
        #[arg(default_value = ".")]
        path: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum CommunityAction {
    /// Submit a rule request
    Request {
        /// Rule name
        #[arg(long)]
        name: String,

        /// Description
        #[arg(long)]
        desc: String,

        /// Category (dart, flutter, riverpod, bloc, etc.)
        #[arg(long, default_value = "dart")]
        category: String,

        /// Project root for storing requests
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },

    /// Vote on a rule request
    Vote {
        /// Request ID
        id: String,

        #[arg(long, default_value = ".")]
        path: PathBuf,
    },

    /// List rule requests
    Requests {
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Show community-contributed rules
    Contributed,
}

#[derive(Subcommand)]
pub enum PluginAction {
    /// Create a new plugin scaffold
    Create {
        /// Plugin name
        name: String,

        /// Plugin type (wasm, native or preset)
        #[arg(long, default_value = "wasm", value_parser = ["wasm", "native", "preset"])]
        r#type: String,

        /// Directory to create plugin in
        #[arg(short, long, default_value = ".")]
        dir: PathBuf,
    },

    /// List installed plugins
    List,

    /// Install a plugin from a local path
    Install {
        /// Path to plugin directory
        path: PathBuf,
    },

    /// Search the plugin registry
    Search {
        /// Search query
        #[arg(default_value = "*")]
        query: String,
    },

    /// Test a plugin
    Test {
        /// Path to plugin directory
        #[arg(default_value = ".")]
        path: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum PresetAction {
    /// List available presets
    List,

    /// Show details for a preset
    Show {
        /// Preset name
        name: String,
    },

    /// Apply a preset to falcon.yaml
    Apply {
        /// Preset name
        name: String,

        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum MockAction {
    /// Run a mock HTTP server from a rules file until Ctrl-C
    ///
    /// Each rule maps method + path pattern (+ host, query) to a status,
    /// headers, body and delay; unmatched requests pass through to the real
    /// host. With --attach, a running debug app's dart:io HttpClient is
    /// pointed at the server and restored on Ctrl-C.
    Serve {
        /// YAML or JSON rules file: a list of rules or `{ rules: [...] }`
        #[arg(long)]
        rules: PathBuf,

        /// Host to bind to
        #[arg(long, default_value = "127.0.0.1")]
        host: String,

        /// Port to listen on (0 picks a free one)
        #[arg(long, default_value = "8787")]
        port: u16,

        /// Allow binding to a non-loopback host
        #[arg(long)]
        allow_remote: bool,

        /// Where unmatched requests go when the client does not say,
        /// e.g. https://api.example.com (the --attach hook always says)
        #[arg(long)]
        upstream: Option<String>,

        /// VM Service URI of a running debug app to hook while serving
        #[arg(long)]
        attach: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum DashboardAction {
    /// Capture an analysis snapshot to history
    Snapshot {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Start the local web dashboard
    Serve {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Port number
        #[arg(long, default_value = "8080")]
        port: u16,
    },

    /// Show snapshot history
    History {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Number of entries to show
        #[arg(long, default_value = "10")]
        last: usize,
    },
}

#[derive(Subcommand)]
pub enum AiAction {
    /// Add a default AI configuration block to falcon.yaml
    Setup {
        /// Path containing falcon.yaml
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Show AI configuration status
    Status {
        /// Path containing falcon.yaml
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Triage findings as real vs. false-positive using the embedded SLM
    Triage {
        /// Path to analyze
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output format: text (default) or json
        #[arg(long, default_value = "text", value_parser = ["text", "json"])]
        format: String,
    },
}

#[derive(Subcommand)]
pub enum BaselineAction {
    /// Create a baseline from current analysis
    Create {
        /// Path to analyze
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Path to falcon.yaml config
        #[arg(short, long)]
        config: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub enum AgentsAction {
    /// Write AGENTS.md at the given path (and per-feature files inside Flutter apps)
    Init {
        /// Project root (a Flutter/Dart app, or the falcon repo itself)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Overwrite existing AGENTS.md files
        #[arg(long)]
        force: bool,
    },
    /// List or install the agent skills that ship with Falcon
    Skills {
        #[command(subcommand)]
        action: SkillsAction,
    },
}

#[derive(Subcommand)]
pub enum SkillsAction {
    /// List the skills this Falcon ships
    List,
    /// Write the skills into a project for Claude Code (.claude/skills) and/or
    /// Codex-style agents (.agents/skills)
    Install {
        /// Project root
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Which agents: claude, codex or all
        #[arg(long, default_value = "all")]
        agent: String,

        /// Overwrite skill files that differ from this Falcon's (older skills or local edits)
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
pub enum OutputsAction {
    /// List kept outputs, newest first
    List {
        /// Flutter project
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Only this kind: screenshots, journeys, verify or reports
        #[arg(long)]
        kind: Option<String>,
        /// Print machine-readable JSON
        #[arg(long)]
        json: bool,
    },
    /// Delete all but the newest outputs of each kind
    Prune {
        /// Flutter project
        #[arg(default_value = ".")]
        path: PathBuf,
        /// How many to keep per kind
        #[arg(long, default_value_t = 10)]
        keep: usize,
    },
}

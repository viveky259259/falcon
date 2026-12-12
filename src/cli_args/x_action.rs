//! The `falcon x` namespace subcommands.

use clap::Subcommand;
use std::path::PathBuf;

use super::*;

/// Subcommands exposed under the `falcon x` namespace.
///
/// These all re-dispatch to existing top-level commands without changing
/// behavior or argument shapes. Landing this enum now lets the Sept 1
/// cutover to the 4-verb story (`review`, `check`, `fix`, `score`) flip
/// only the default help surface — no command bodies move.
#[derive(Subcommand)]
pub enum XAction {
    /// AI configuration and tools
    #[command(name = "ai")]
    Ai {
        #[command(subcommand)]
        action: AiAction,
    },

    /// Audit Flutter project assets — find unused, oversized, and WebP-convertible files
    #[command(name = "asset-audit")]
    AssetAudit {
        /// Path to analyze
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output HTML report path
        #[arg(short, long, default_value = "falcon-asset-report.html")]
        output: PathBuf,

        /// Size threshold in KB above which an image is flagged (default 200)
        #[arg(long, default_value = "200")]
        size_threshold_kb: u64,

        /// Skip HTML report
        #[arg(long)]
        no_html: bool,
    },

    /// Audit Flutter theme consistency — hardcoded colors, fonts, missing dark mode
    #[command(name = "theme-audit")]
    ThemeAudit {
        /// Path to analyze
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output HTML report path
        #[arg(short, long, default_value = "falcon-theme-report.html")]
        output: PathBuf,

        /// Skip HTML report
        #[arg(long)]
        no_html: bool,
    },

    /// Analyze localization coverage across ARB, slang or easy_localization JSON locales
    #[command(name = "l10n-coverage")]
    L10nCoverage {
        /// Path to analyze
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output HTML report path
        #[arg(short, long, default_value = "falcon-l10n-report.html")]
        output: PathBuf,

        /// Skip HTML report
        #[arg(long)]
        no_html: bool,
    },

    /// Validate deep link configuration across Android, iOS, and Flutter routes
    #[command(name = "deeplink-validate")]
    DeeplinkValidate {
        /// Path to analyze
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output HTML report path
        #[arg(short, long, default_value = "falcon-deeplink-report.html")]
        output: PathBuf,

        /// Skip HTML report
        #[arg(long)]
        no_html: bool,
    },

    /// Audit Flutter animations for anti-patterns, missing disposal, and jank risks
    #[command(name = "animation-audit")]
    AnimationAudit {
        /// Path to analyze
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output HTML report path
        #[arg(short, long, default_value = "falcon-animation-report.html")]
        output: PathBuf,

        /// Skip HTML report
        #[arg(long)]
        no_html: bool,
    },

    /// Generate golden (snapshot) test stubs for all discoverable widgets
    #[command(name = "golden-gen")]
    GoldenGen {
        /// Path to analyze
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Directory to write generated test files into (relative paths resolve against <PATH>)
        #[arg(short, long, default_value = "test/golden_generated")]
        output_dir: PathBuf,

        /// Preview what would be generated without writing files
        #[arg(long)]
        dry_run: bool,

        /// Output HTML report path
        #[arg(long, default_value = "falcon-golden-report.html")]
        html_output: PathBuf,

        /// Skip HTML report
        #[arg(long)]
        no_html: bool,
    },

    /// Show file dependency graph
    #[command(name = "dep-graph")]
    DepGraph {
        /// Path to analyze
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Show dependents of a specific file
        #[arg(long)]
        file: Option<PathBuf>,
    },

    /// Analyze all packages in a monorepo workspace
    #[command(name = "workspace")]
    Workspace {
        /// Workspace root path
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Generate rule documentation
    #[command(name = "docs")]
    Docs {
        /// Output directory for generated docs
        #[arg(default_value = "docs")]
        output: PathBuf,
    },

    /// Scan for security vulnerabilities and anti-patterns
    #[command(name = "vuln-scan")]
    VulnScan {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Simulate a refactoring and analyze impact
    #[command(name = "refactor-sim")]
    RefactorSim {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Refactoring scenario
        #[arg(long)]
        scenario: falcon::analysis::refactor_sim::RefactorScenario,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Generate test stubs from code analysis
    #[command(name = "test-gen")]
    TestGen {
        /// Path to project
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Write test files to disk
        #[arg(long)]
        write: bool,
    },
}

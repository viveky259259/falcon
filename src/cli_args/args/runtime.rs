//! Argument structs for the app runtime, devices and sessions subcommands of `Commands`.
//!
//! Each struct holds the flags of one `Commands` variant; doc comments and
//! clap attributes are the variant's original ones, so help text is unchanged.

use clap::Args;
use std::path::PathBuf;

use crate::cli_args::*;

#[derive(Args)]
pub struct QrCheckArgs {
    #[arg(long)]
    pub video: PathBuf,
    #[arg(long)]
    pub manifest: PathBuf,
    #[arg(long, default_value = "falcon-qr-proof")]
    pub output_dir: PathBuf,
    #[arg(long, default_value = "120")]
    pub timeout: u64,
    #[arg(long, default_value = "ffmpeg")]
    pub ffmpeg: PathBuf,
    #[arg(long, default_value = "swiftc")]
    pub swiftc: PathBuf,
}

#[derive(Args)]
pub struct VerifyArgs {
    /// Require a physical iOS/Android target; optical assertions still need review
    #[arg(long)]
    pub physical_camera: bool,
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// Integration test file inside integration_test/
    #[arg(long)]
    pub target: PathBuf,
    /// Exact Flutter device ID; never falls back to another device
    #[arg(long)]
    pub device: String,
    /// Total deadline in seconds, including device discovery
    #[arg(long, default_value = "180")]
    pub timeout: u64,
    /// New directory for retained evidence; existing paths are rejected
    #[arg(long, default_value = "falcon-verification")]
    pub output_dir: PathBuf,
    /// Flutter executable or project toolchain wrapper
    #[arg(long, default_value = "flutter")]
    pub flutter: PathBuf,
}

#[derive(Args)]
pub struct WatchArgs {
    /// Path to watch
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Path to falcon.yaml config
    #[arg(short, long)]
    pub config: Option<PathBuf>,
}

#[derive(Args)]
pub struct RunArgs {
    /// Path to the Flutter project
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Directory where error_N.md files are written (defaults to project root)
    #[arg(long, default_value = ".")]
    pub output_dir: PathBuf,

    /// Target device ID passed to `flutter run -d`
    #[arg(long)]
    pub device: Option<String>,

    /// Build flavor passed to `flutter run --flavor`
    #[arg(long)]
    pub flavor: Option<String>,

    /// Send an OS desktop notification when errors are found
    #[arg(long)]
    pub notify: bool,

    /// POST a JSON summary to this webhook URL when errors are found
    #[arg(long)]
    pub webhook: Option<String>,
}

#[derive(Args)]
pub struct FlutterArgs {
    /// Arguments forwarded verbatim to the `flutter` CLI (e.g. `falcon flutter build apk --release`)
    #[arg(num_args = 0.., value_name = "ARGS")]
    pub args: Vec<String>,
}

#[derive(Args)]
pub struct AgentsArgs {
    #[command(subcommand)]
    pub action: AgentsAction,
}

#[derive(Args)]
pub struct FvmArgs {
    /// Arguments forwarded verbatim to the `fvm` CLI
    #[arg(num_args = 0.., value_name = "ARGS")]
    pub args: Vec<String>,
}

#[derive(Args)]
pub struct RuntimeCheckArgs {
    /// Path to the Flutter project (used for `flutter run`)
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Attach to an already-running app by VM Service URI instead of launching
    #[arg(long)]
    pub attach: Option<String>,

    /// Duration in seconds to collect diagnostics
    #[arg(short, long, default_value = "30")]
    pub duration: u64,

    /// Output file path for the HTML dashboard report
    #[arg(short, long, default_value = "falcon-runtime-report.html")]
    pub output: PathBuf,

    /// Memory warning threshold in MB
    #[arg(long, default_value = "150")]
    pub memory_warn_mb: f64,

    /// Frame build time warning threshold in ms
    #[arg(long, default_value = "16")]
    pub frame_warn_ms: f64,

    /// Skip HTML report generation (CLI output only)
    #[arg(long)]
    pub no_html: bool,
}

#[derive(Args)]
pub struct LiveArgs {
    /// Path to the Flutter project (used for `flutter run` when not attaching)
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Attach to an already-running app by VM Service URI instead of launching
    #[arg(long)]
    pub attach: Option<String>,

    /// Total session duration in seconds
    #[arg(short, long, default_value = "30")]
    pub duration: u64,

    /// Collection window in seconds for each iteration
    #[arg(long, default_value = "10")]
    pub interval: u64,

    /// Print machine-readable JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct DevtoolsArgs {
    #[command(subcommand)]
    pub action: DevtoolsAction,
}

#[derive(Args)]
pub struct ScreenshotArgs {
    /// Path to the Flutter project (used for `flutter run` when not attaching)
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// Attach to an already-running app by VM Service URI instead of launching
    #[arg(long, conflicts_with = "window")]
    pub attach: Option<String>,
    /// Output file path for the PNG
    #[arg(short, long, default_value = "falcon-screenshot.png")]
    pub out: PathBuf,
    /// Device ID (from `flutter devices`) for native capture and for the
    /// `flutter screenshot` device-capture fallback
    #[arg(long, conflicts_with = "window")]
    pub device: Option<String>,
    /// Capture the macOS app window rather than the Flutter-rendered app
    #[arg(long, conflicts_with = "json")]
    pub window: bool,
    /// Image source: flutter (what Flutter draws), native (the device
    /// screen via adb, simctl or the macOS window; needs --device) or auto
    /// (both, returning the device screen when a system dialog covers the app)
    #[arg(long, value_enum, default_value = "flutter", conflicts_with = "window")]
    pub source: falcon::runtime::combined_capture::CaptureSource,
    /// Print machine-readable capture metadata
    #[arg(long, conflicts_with = "window")]
    pub json: bool,
}

#[derive(Args)]
pub struct TraceArgs {
    /// Path to the Flutter project (used for `flutter run` when not attaching)
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Attach to an already-running app by VM Service URI instead of launching
    #[arg(long)]
    pub attach: Option<String>,

    /// Window in seconds to record frames + rebuilds
    #[arg(short, long, default_value = "10")]
    pub duration: u64,

    /// Frame build time (ms) above which a frame counts as jank
    #[arg(long, default_value = "16")]
    pub jank_ms: f64,

    /// Print machine-readable JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct JourneyArgs {
    /// Path to the Flutter project (used for `flutter run` when not attaching)
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Attach to an already-running app by VM Service URI instead of launching
    #[arg(long)]
    pub attach: Option<String>,

    /// Target device ID for the screenshot device-capture fallback
    #[arg(long)]
    pub device: Option<String>,

    /// Total recording duration in seconds
    #[arg(short, long, default_value = "30")]
    pub duration: u64,

    /// Seconds between captures
    #[arg(long, default_value = "3")]
    pub interval: u64,

    /// Directory for screenshots + journey.html
    #[arg(short, long, default_value = "falcon-journey")]
    pub output_dir: PathBuf,

    /// Skip HTML report generation
    #[arg(long)]
    pub no_html: bool,

    /// Print machine-readable JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct FlowArgs {
    #[command(subcommand)]
    pub action: FlowAction,
}

#[derive(Args)]
pub struct WorkspaceArgs {
    /// Workspace root path
    #[arg(default_value = ".")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct ManageArgs {
    #[command(subcommand)]
    pub action: ManageAction,
}

#[derive(Args)]
pub struct SessionArgs {
    #[command(subcommand)]
    pub action: SessionAction,
}

#[derive(Args)]
pub struct OutputsArgs {
    #[command(subcommand)]
    pub action: OutputsAction,
}

#[derive(Args)]
pub struct ApiArgs {
    /// Host to bind to
    #[arg(long, default_value = "127.0.0.1")]
    pub host: String,

    /// Port to listen on
    #[arg(long, default_value = "8090")]
    pub port: u16,

    /// Allow binding to a non-loopback host (e.g. 0.0.0.0). Traffic is
    /// plain HTTP, so put a TLS proxy in front of it.
    #[arg(long)]
    pub allow_remote: bool,

    /// Directory that requests may analyze; paths outside it are refused
    #[arg(long, default_value = ".")]
    pub root: PathBuf,
}

#[derive(Args)]
pub struct MockArgs {
    #[command(subcommand)]
    pub action: MockAction,
}

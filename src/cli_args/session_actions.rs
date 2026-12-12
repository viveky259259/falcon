//! Sub-actions for flow, session and devtools commands.

use clap::Subcommand;
use std::path::PathBuf;

use super::*;

#[derive(Subcommand)]
pub enum FlowAction {
    /// Run a flow file against a running debug app.
    /// Exit code: 0 all steps passed, 1 a step failed, 2 bad flow or app unreachable.
    Run {
        /// Flow file (.yaml, .yml or .json)
        file: PathBuf,
        /// VM Service URI of the running debug app, as printed by `flutter run`
        #[arg(long, visible_alias = "uri", value_name = "VM_SERVICE_URI")]
        attach: Option<String>,
        /// Flutter project directory, for the `flutter screenshot` fallback
        #[arg(long, default_value = ".")]
        project: PathBuf,
        /// Device id, for the `flutter screenshot` fallback
        #[arg(long)]
        device: Option<String>,
        /// Set a variable (repeatable); wins over the flow file and its env
        #[arg(long = "var", value_name = "NAME=VALUE")]
        vars: Vec<String>,
        /// Directory for screenshots
        #[arg(short, long, default_value = "falcon-flow")]
        output_dir: PathBuf,
        /// Also write a JUnit XML report (one test case per step) to this file
        #[arg(long, value_name = "FILE")]
        junit: Option<PathBuf>,
        /// Run every step even after one fails
        #[arg(long)]
        continue_on_failure: bool,
        /// Don't take a screenshot when a step fails
        #[arg(long)]
        no_failure_screenshots: bool,
        /// Print the JSON result instead of the step list
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
pub enum SessionAction {
    /// List recorded sessions, newest first
    List {
        /// Flutter project whose .falcon-data/sessions to list
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Print machine-readable JSON
        #[arg(long)]
        json: bool,
    },
    /// Render a session as a DevTools-style HTML page (steps, data, screenshots)
    Report {
        /// A session folder, or a project (its newest session is used)
        #[arg(default_value = ".")]
        target: PathBuf,

        /// Where to write the page (default: report.html inside the session folder)
        #[arg(long)]
        out: Option<PathBuf>,

        /// Inline screenshots so the page is a single shareable file
        #[arg(long)]
        embed: bool,

        /// Print the session data as JSON instead of writing HTML
        #[arg(long)]
        json: bool,
    },
    /// Serve sessions on 127.0.0.1 for the Falcon DevTools extension and the browser
    Serve {
        /// Flutter project whose .falcon-data/sessions to serve
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Port (default: first free port from 9187)
        #[arg(long)]
        port: Option<u16>,
    },
}

#[derive(Subcommand)]
pub enum DevtoolsAction {
    /// Fetch a memory snapshot and allocation summary
    Memory {
        /// Path to the Flutter project (used for `flutter run` when not attaching)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Attach to an already-running app by VM Service URI instead of launching
        #[arg(long)]
        attach: Option<String>,

        /// Print machine-readable JSON
        #[arg(long)]
        json: bool,
    },

    /// Collect network activity through the DevTools HTTP/socket APIs
    Network {
        /// Path to the Flutter project (used for `flutter run` when not attaching)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Attach to an already-running app by VM Service URI instead of launching
        #[arg(long)]
        attach: Option<String>,

        /// Duration in seconds to record network traffic
        #[arg(short, long, default_value = "10")]
        duration: u64,

        /// Print machine-readable JSON
        #[arg(long)]
        json: bool,
    },

    /// Collect timeline-based performance data
    Performance {
        /// Path to the Flutter project (used for `flutter run` when not attaching)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Attach to an already-running app by VM Service URI instead of launching
        #[arg(long)]
        attach: Option<String>,

        /// Duration in seconds to record timeline data
        #[arg(short, long, default_value = "10")]
        duration: u64,

        /// Print machine-readable JSON
        #[arg(long)]
        json: bool,
    },

    /// Collect CPU profiler data
    Profiler {
        /// Path to the Flutter project (used for `flutter run` when not attaching)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Attach to an already-running app by VM Service URI instead of launching
        #[arg(long)]
        attach: Option<String>,

        /// Duration in seconds to record CPU samples
        #[arg(short, long, default_value = "10")]
        duration: u64,

        /// Print machine-readable JSON
        #[arg(long)]
        json: bool,
    },

    /// Inspect debugger state and optionally trigger a debugger action
    Debugger {
        /// Path to the Flutter project (used for `flutter run` when not attaching)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Attach to an already-running app by VM Service URI instead of launching
        #[arg(long)]
        attach: Option<String>,

        /// Optional debugger action: pause, resume, step-over, step-in, step-out
        #[arg(long)]
        action: Option<DebuggerActionArg>,

        /// Print machine-readable JSON
        #[arg(long)]
        json: bool,
    },

    /// Collect stdout, stderr, developer log, GC, and extension stream events
    Logging {
        /// Path to the Flutter project (used for `flutter run` when not attaching)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Attach to an already-running app by VM Service URI instead of launching
        #[arg(long)]
        attach: Option<String>,

        /// Duration in seconds to collect log events
        #[arg(short, long, default_value = "10")]
        duration: u64,

        /// Print machine-readable JSON
        #[arg(long)]
        json: bool,
    },

    /// Show widget rebuild counts (which widgets rebuild most often)
    Rebuilds {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        attach: Option<String>,
        /// Seconds to count rebuilds for (interact with the app meanwhile)
        #[arg(short, long, default_value_t = 3)]
        duration: u64,
        #[arg(long)]
        json: bool,
    },

    /// Inspect the live widget tree (depth, root, currently-selected widget)
    Inspector {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        attach: Option<String>,
        #[arg(long)]
        json: bool,
    },

    /// Diff the widget tree across a settle window (added/removed subtrees)
    TreeDiff {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        attach: Option<String>,
        /// Seconds to wait between the before/after tree snapshots
        #[arg(short, long, default_value = "5")]
        settle: u64,
        #[arg(long)]
        json: bool,
    },

    /// Log navigation/route changes from a running app over a window
    RouteLog {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        attach: Option<String>,
        /// Duration in seconds to record navigation events
        #[arg(short, long, default_value = "15")]
        duration: u64,
        #[arg(long)]
        json: bool,
    },

    /// Trigger a hot reload of the running Flutter app
    Reload {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        attach: Option<String>,
        #[arg(long)]
        json: bool,
    },

    /// Trigger a forced reload of all sources (state-preserving "hot restart")
    Restart {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        attach: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

//! `clap::ValueEnum` types for output formats and other enumerated flags.

/// `falcon doctor` renders a toolchain diagnosis, not static-analysis
/// findings, so it offers only these two formats — SARIF has nothing to
/// describe here and is deliberately absent rather than rejected at runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum DoctorFormat {
    Text,
    Json,
}

/// The only channels Flutter actually publishes. A bare `Option<String>`
/// here let `--channel nightly` slip past argument parsing and get baked
/// into an install plan — `channel_has_archives` treats anything that
/// isn't stable/beta as master's git-clone path, so the typo only surfaced
/// as a confusing git failure mid-install. `clap::ValueEnum` rejects it at
/// parse time instead, listing the valid values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum FlutterChannel {
    Stable,
    Beta,
    Master,
}

impl FlutterChannel {
    pub fn as_str(self) -> &'static str {
        match self {
            FlutterChannel::Stable => "stable",
            FlutterChannel::Beta => "beta",
            FlutterChannel::Master => "master",
        }
    }
}

#[derive(Clone, Debug, clap::ValueEnum)]
pub enum OutputFormat {
    Console,
    Json,
    Html,
    Sarif,
    Codeclimate,
    Checkstyle,
    Sonar,
    Gitlab,
}

#[derive(Clone, Debug, clap::ValueEnum)]
pub enum ReviewFormat {
    Gh,
    Json,
    Sarif,
    /// Triaged Markdown review: verdict, must fix, should fix, style counts, checks by hand
    Review,
}

#[derive(Clone, Debug, clap::ValueEnum)]
pub enum ScoreFormat {
    Json,
}

#[derive(Clone, Debug, clap::ValueEnum)]
pub enum FailLevel {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Debug, clap::ValueEnum)]
pub enum DebuggerActionArg {
    Pause,
    Resume,
    StepOver,
    StepIn,
    StepOut,
}

#[derive(Clone, Debug, clap::ValueEnum)]
pub enum ExportFormat {
    Prometheus,
    Json,
    Webhook,
}

#[derive(Clone, Debug, clap::ValueEnum)]
pub enum DocFormat {
    Console,
    Markdown,
}

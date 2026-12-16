//! Android SDK command-line tools and platform packages.
//!
//! Falcon installs the tooling and the packages, then hands the licence
//! agreements back to the user — accepting a legal agreement on someone
//! else's behalf is not Falcon's call.

use super::{skipped, Check, CheckContext};
use crate::doctor::host::HostInfo;
use crate::doctor::types::{
    CheckResult, FixKind, FixOffer, Plan, Probe, Status, Step, StepSummary,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Latest stable platform used when the project's value cannot be read.
const FALLBACK_COMPILE_SDK: u32 = 34;

/// Revision shared across all three per-OS archives Google publishes.
const CMDLINE_TOOLS_REVISION: &str = "11076708";
const LICENSES_DOCS: &str = "https://docs.flutter.dev/get-started/install";

pub struct AndroidCheck;

/// Google publishes three archives for this revision, distinguished only by
/// a `-mac-` / `-linux-` / `-win-` infix. Picking the wrong one means a
/// Linux or Windows host downloads a macOS binary that will not run.
fn cmdline_tools_url(os: &str) -> String {
    let infix = match os {
        "macos" => "mac",
        "windows" => "win",
        _ => "linux",
    };
    format!(
        "https://dl.google.com/android/repository/commandlinetools-{}-{}_latest.zip",
        infix, CMDLINE_TOOLS_REVISION
    )
}

pub fn sdk_root(host: &HostInfo, get_env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(v) = get_env("ANDROID_HOME").or_else(|| get_env("ANDROID_SDK_ROOT")) {
        if !v.is_empty() {
            return Some(PathBuf::from(v));
        }
    }
    let home = host.home.as_ref()?;
    Some(match host.os.as_str() {
        "macos" => home.join("Library").join("Android").join("sdk"),
        "windows" => home
            .join("AppData")
            .join("Local")
            .join("Android")
            .join("Sdk"),
        _ => home.join("Android").join("Sdk"),
    })
}

/// Read `compileSdkVersion 34` / `compileSdk = 35`. Returns `None` when the
/// value is an indirection we cannot resolve — the caller falls back loudly.
pub fn compile_sdk_version(root: &Path) -> Option<u32> {
    let app = root.join("android").join("app");
    for name in ["build.gradle", "build.gradle.kts"] {
        let Ok(text) = std::fs::read_to_string(app.join(name)) else {
            continue;
        };
        for line in text.lines() {
            let t = line.trim();
            let Some(rest) = t
                .strip_prefix("compileSdkVersion")
                .or_else(|| t.strip_prefix("compileSdk"))
            else {
                continue;
            };
            let token = rest.trim().trim_start_matches('=').trim();
            // A literal wins; an indirection (`flutter.compileSdkVersion`)
            // yields None so the caller falls back loudly.
            return token.parse::<u32>().ok();
        }
    }
    None
}

impl Check for AndroidCheck {
    fn id(&self) -> &'static str {
        "android"
    }

    fn probe(&self, ctx: &CheckContext) -> CheckResult {
        if !ctx.root.join("android").is_dir() {
            return skipped(self.id(), "no android/ directory in this project");
        }

        let found = ctx
            .runner
            .run("sdkmanager", &["--version".to_string()], None)
            .ok()
            .filter(|o| o.status == 0)
            .map(|o| o.stdout.trim().to_string())
            .filter(|v| !v.is_empty());

        let status = match &found {
            Some(v) => Status::Ok { version: v.clone() },
            None => Status::Missing,
        };

        let fix = match status {
            Status::Ok { .. } => None,
            _ => Some(FixOffer {
                kind: FixKind::Assisted,
                questions: vec![],
                steps: vec![
                    StepSummary {
                        id: "download-cmdline-tools".into(),
                        describe: "Download the Android command-line tools".into(),
                    },
                    StepSummary {
                        id: "sdk-packages".into(),
                        describe: "Install platform-tools, the platform and build-tools".into(),
                    },
                    StepSummary {
                        id: "licenses".into(),
                        describe: "You accept the SDK licences — Falcon will not do this for you"
                            .into(),
                    },
                ],
            }),
        };

        CheckResult {
            id: self.id().to_string(),
            status,
            required_by: vec!["android/ directory is present, so Android builds must work".into()],
            fix,
        }
    }

    fn plan(&self, ctx: &CheckContext, _d: &HashMap<String, String>) -> Result<Plan, String> {
        let root = sdk_root(&ctx.host, |k| std::env::var(k).ok())
            .ok_or_else(|| "cannot determine the Android SDK location (no HOME)".to_string())?;
        let api = compile_sdk_version(&ctx.root).unwrap_or(FALLBACK_COMPILE_SDK);
        let scratch = std::env::temp_dir().join("falcon-doctor");
        let archive = scratch.join("android-cmdline-tools.zip");
        // The zip's own top-level entry is `cmdline-tools/`, so it is
        // extracted into a scratch location first, then moved into place —
        // extracting it directly into `<sdk>/cmdline-tools` would collide
        // with the `latest` layout `sdkmanager` requires (see below).
        let extract_dir = scratch.join("android-cmdline-tools-extracted");
        let cmdline_tools_root = root.join("cmdline-tools");
        let cmdline_tools_latest = cmdline_tools_root.join("latest");
        // `sdkmanager` derives the SDK root by walking up from its own `bin`
        // directory and requires the `cmdline-tools/<channel>/bin/` layout —
        // run from `cmdline-tools/bin` directly, it resolves the SDK root one
        // level too high and fails with "Could not determine SDK root".
        let sdkmanager = cmdline_tools_latest
            .join("bin")
            .join("sdkmanager")
            .to_string_lossy()
            .to_string();

        Ok(Plan {
            check_id: self.id().to_string(),
            steps: vec![
                Step::Download {
                    id: "download-cmdline-tools".into(),
                    url: cmdline_tools_url(&ctx.host.os),
                    // Google does not publish a checksum alongside this zip,
                    // so this download cannot be integrity-verified. The
                    // executor warns the user about this loudly (see
                    // exec.rs) before extracting it.
                    sha256: String::new(),
                    dest: archive.clone(),
                },
                Step::Extract {
                    id: "extract-cmdline-tools".into(),
                    archive,
                    dest: extract_dir.clone(),
                },
                Step::Run {
                    id: "prepare-sdk-root".into(),
                    program: "mkdir".into(),
                    args: vec![
                        "-p".into(),
                        cmdline_tools_root.to_string_lossy().to_string(),
                    ],
                    cwd: None,
                },
                Step::Run {
                    id: "install-cmdline-tools".into(),
                    program: "mv".into(),
                    args: vec![
                        extract_dir
                            .join("cmdline-tools")
                            .to_string_lossy()
                            .to_string(),
                        cmdline_tools_latest.to_string_lossy().to_string(),
                    ],
                    cwd: None,
                },
                // The licence handoff must come before `sdk-packages`:
                // `sdkmanager "platform-tools" ...` prompts `Accept? (y/N)`
                // for unaccepted licences, and `RealRunner` uses
                // `Command::output()`, which inherits stdin but captures
                // stdout — so that prompt is invisible while the process
                // blocks forever waiting for input nobody knows to give it.
                // The executor stops at the first `AwaitingManual`, so the
                // user accepts the licences and re-runs `falcon doctor
                // --fix`, after which `sdk-packages` proceeds unattended.
                Step::Handoff {
                    id: "licenses".into(),
                    reason: "Android SDK licence agreements must be accepted by you".into(),
                    command: "flutter doctor --android-licenses".into(),
                    docs_url: LICENSES_DOCS.into(),
                    verify: Probe {
                        program: "flutter".into(),
                        args: vec!["doctor".into(), "--android-licenses".into()],
                    },
                },
                Step::Run {
                    id: "sdk-packages".into(),
                    program: sdkmanager,
                    args: vec![
                        "platform-tools".into(),
                        format!("platforms;android-{}", api),
                        format!("build-tools;{}.0.0", api),
                    ],
                    cwd: None,
                },
            ],
        })
    }
}

#[cfg(test)]
mod tests;

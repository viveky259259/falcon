//! Is a usable Flutter SDK present, and if not, what would installing one take?

use super::{Check, CheckContext};
use crate::doctor::flutter::install::default_install_dir;
use crate::doctor::flutter::releases::{ReleaseManifest, CHANNELS};
use crate::doctor::flutter::version::{candidates, read_pubspec_constraints};
use crate::doctor::host::{Arch, HostInfo};
use crate::doctor::types::{CheckResult, Choice, FixKind, FixOffer, Question, Status, StepSummary};
use crate::version_util::satisfies;
use std::path::Path;

pub struct FlutterCheck;

/// Pull `3.24.5` out of `Flutter 3.24.5 • channel stable • …`.
pub fn parse_flutter_version(stdout: &str) -> Option<String> {
    let token = stdout.split_whitespace().nth(1)?;
    token
        .chars()
        .next()
        .filter(|c| c.is_ascii_digit())
        .map(|_| token.to_string())
}

impl Check for FlutterCheck {
    fn id(&self) -> &'static str {
        "flutter"
    }

    fn probe(&self, ctx: &CheckContext) -> CheckResult {
        let required_by = vec!["every Falcon command that builds or runs the app".to_string()];
        let constraints = read_pubspec_constraints(&ctx.root);

        let found = ctx
            .runner
            .run("flutter", &["--version".to_string()], None)
            .ok()
            .filter(|o| o.status == 0)
            .and_then(|o| parse_flutter_version(&o.stdout));

        let status = match &found {
            None => Status::Missing,
            Some(v) => match &constraints.flutter {
                Some(c) if !satisfies(v, c) => Status::Outdated {
                    found: v.clone(),
                    needed: c.clone(),
                },
                _ => Status::Ok { version: v.clone() },
            },
        };

        let fix = match &status {
            Status::Ok { .. } => None,
            // `Status::Outdated` is only ever produced above when `found`
            // is `Some` — i.e. a Flutter binary is already on PATH. Offering
            // the same fresh-install plan here either hard-refuses (the
            // default install dir is occupied by the SDK we just found) or
            // silently lands a second SDK in a directory PATH never
            // resolves, leaving the machine looking untouched. A real
            // in-place upgrade is a follow-up; for now, say what actually
            // works.
            Status::Outdated { .. } => Some(FixOffer {
                kind: FixKind::Manual,
                questions: vec![],
                steps: vec![StepSummary {
                    id: "manual-upgrade".into(),
                    describe: "Run `flutter upgrade` to update the SDK already on PATH".into(),
                }],
            }),
            _ => Some(build_offer(
                &ctx.root,
                ctx.manifest.as_ref(),
                ctx.arch,
                &ctx.host,
            )),
        };

        CheckResult {
            id: self.id().to_string(),
            status,
            required_by,
            fix,
        }
    }

    fn plan(
        &self,
        ctx: &CheckContext,
        decisions: &std::collections::HashMap<String, String>,
    ) -> Result<crate::doctor::types::Plan, String> {
        let manifest = ctx.manifest.as_ref().ok_or_else(|| {
            "Flutter release manifest unavailable; install manually from \
             https://docs.flutter.dev/get-started/install"
                .to_string()
        })?;
        let dir = decisions
            .get("flutter.dir")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                crate::doctor::flutter::install::default_install_dir(ctx.host.home.as_deref())
            });
        let channel = decisions
            .get("flutter.channel")
            .cloned()
            .unwrap_or_else(|| "stable".into());
        // The CLI's `--channel` flag is a `clap::ValueEnum` and rejects a
        // typo before this ever runs, but the MCP `doctor` tool takes
        // `decisions` as free-form strings — that surface has no such
        // gate. Left unchecked, `channel_has_archives` returns false for
        // any unrecognised channel and the plan falls straight through to
        // a `git clone -b <channel>` against a branch that does not exist,
        // and the typo only surfaces as a confusing git failure mid-install.
        if !CHANNELS.contains(&channel.as_str()) {
            return Err(format!(
                "unknown Flutter channel {:?} — valid channels are: {}",
                channel,
                CHANNELS.join(", ")
            ));
        }
        let requested_version = decisions
            .get("flutter.version")
            .cloned()
            .unwrap_or_else(|| "latest".into());
        let version = resolve_version(&requested_version, &channel, &ctx.root, manifest, ctx.arch)?;
        let install_decisions = crate::doctor::flutter::install::InstallDecisions {
            channel,
            version,
            dir,
        };
        let scratch = std::env::temp_dir().join("falcon-doctor");
        crate::doctor::flutter::install::build_plan(
            manifest,
            &ctx.host,
            ctx.arch,
            &install_decisions,
            &scratch,
        )
    }
}

/// Resolve the `--flutter-version` sentinels `latest` and `project` into a
/// concrete version string before handing decisions to `build_plan`, which
/// only ever does an exact `manifest.find(channel, version, arch)` lookup.
/// Left unresolved, the literal string `"latest"` (the CLI's own documented
/// value, and `execute()`'s silent fallback when an MCP caller answers only
/// `flutter.channel`) is passed straight through and fails with "no latest
/// arm64 build for macos on the stable channel" — there is no release
/// literally named `latest`.
fn resolve_version(
    version: &str,
    channel: &str,
    root: &Path,
    manifest: &ReleaseManifest,
    arch: Arch,
) -> Result<String, String> {
    match version {
        "latest" => manifest
            .latest(channel, arch)
            .map(|r| r.version.clone())
            .ok_or_else(|| {
                format!(
                    "no releases found for the {} channel ({})",
                    channel,
                    arch.manifest_name()
                )
            }),
        "project" => crate::doctor::flutter::version::candidates(root, manifest, channel, arch)
            .into_iter()
            .next()
            .map(|c| c.version)
            .ok_or_else(|| {
                format!(
                    "no version candidates found for this project on the {} channel",
                    channel
                )
            }),
        exact => Ok(exact.to_string()),
    }
}

fn build_offer(
    root: &Path,
    manifest: Option<&ReleaseManifest>,
    arch: Arch,
    host: &HostInfo,
) -> FixOffer {
    let Some(manifest) = manifest else {
        return FixOffer {
            kind: FixKind::Manual,
            questions: vec![],
            steps: vec![StepSummary {
                id: "manual".into(),
                describe: "Could not reach the Flutter release manifest. \
                           Install manually from https://docs.flutter.dev/get-started/install"
                    .into(),
            }],
        };
    };

    FixOffer {
        kind: FixKind::Automatic,
        questions: flutter_questions(root, manifest, arch, host),
        steps: vec![
            StepSummary {
                id: "download".into(),
                describe: "Download the SDK archive".into(),
            },
            StepSummary {
                id: "extract".into(),
                describe: "Verify its checksum and extract".into(),
            },
            StepSummary {
                id: "prime".into(),
                describe: "Run flutter --version once".into(),
            },
            StepSummary {
                id: "path-hint".into(),
                describe: "Print the PATH line to add".into(),
            },
        ],
    }
}

pub fn flutter_questions(
    root: &Path,
    manifest: &ReleaseManifest,
    arch: Arch,
    host: &HostInfo,
) -> Vec<Question> {
    let channel_q = Question {
        id: "flutter.channel".into(),
        prompt: "Which Flutter channel?".into(),
        options: CHANNELS
            .iter()
            .map(|c| Choice {
                value: c.to_string(),
                label: c.to_string(),
                rationale: match *c {
                    "stable" => "production-ready; what almost every project wants".into(),
                    "beta" => "next release, broadly usable, occasional breakage".into(),
                    _ => "bleeding edge, built from source, not recommended for production".into(),
                },
                recommended: *c == "stable",
            })
            .collect(),
        default: Some("stable".into()),
    };

    // Known limitation: the version list is computed for stable, because the
    // channel question has not been answered yet when the offer is built. If
    // the caller picks beta and then a stable-only version, `build_plan`
    // refuses with an error naming both the version and the channel — the
    // failure is loud, not a wrong install. Widening this to per-channel
    // option groups is a follow-up, not part of this plan.
    let found = candidates(root, manifest, "stable", arch);
    let version_q = Question {
        id: "flutter.version".into(),
        prompt: "Which Flutter version?".into(),
        options: found
            .iter()
            .enumerate()
            .map(|(i, c)| Choice {
                value: c.version.clone(),
                label: c.version.clone(),
                rationale: c.rationale.clone(),
                recommended: i == 0,
            })
            .collect(),
        default: found.first().map(|c| c.version.clone()),
    };

    let dir = default_install_dir(host.home.as_deref());
    let dir_q = Question {
        id: "flutter.dir".into(),
        prompt: "Where should the SDK be installed?".into(),
        options: vec![Choice {
            value: dir.to_string_lossy().to_string(),
            label: dir.to_string_lossy().to_string(),
            rationale: "the location flutter.dev's own instructions use".into(),
            recommended: true,
        }],
        default: Some(dir.to_string_lossy().to_string()),
    };

    vec![channel_q, version_q, dir_q]
}

#[cfg(test)]
mod tests;

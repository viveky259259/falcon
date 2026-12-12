//! `falcon doctor` — diagnose the project's toolchain and repair what we can.

pub mod checks;
pub mod exec;
pub mod flutter;
pub mod host;
pub mod prompt;
pub mod report;
pub mod types;

pub use types::*;

use crate::doctor::checks::{Check, CheckContext};
use crate::doctor::exec::{execute_plan, CurlDownloader, HandoffPolicy, RealRunner};
use crate::doctor::flutter::install::dir_is_usable;
use crate::doctor::flutter::releases::{manifest_url, ReleaseManifest};
use anyhow::Result;
use colored::Colorize;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Default)]
pub struct DoctorOptions {
    pub root: PathBuf,
    pub fix: bool,
    pub yes: bool,
    pub dry_run: bool,
    pub only: Vec<String>,
    pub skip: Vec<String>,
    pub channel: Option<String>,
    pub flutter_version: Option<String>,
    pub dir: Option<PathBuf>,
    pub json: bool,
    /// Skip `fetch_manifest` entirely — no release manifest is fetched over
    /// the network. Diagnosis itself never needed the network; without a
    /// manifest, fixes degrade to `FixKind::Manual` the same way they do
    /// when the fetch fails on its own. Set by `--offline`.
    pub offline: bool,
    /// Suppress every stdout write reached while applying a fix. The CLI
    /// (`run()`) never sets this — it always stays `false`, so `run()`'s
    /// printed output is unchanged. The MCP tool sets it, because MCP stdio
    /// speaks JSON-RPC over stdout: any stray `println!` interleaved with a
    /// response line corrupts the transport. Diagnostic failures still go to
    /// stderr regardless of this flag — stderr is not the protocol stream,
    /// and nothing here reads it.
    pub silent: bool,
}

impl DoctorOptions {
    fn wants(&self, id: &str) -> bool {
        if !self.only.is_empty() {
            return self.only.iter().any(|o| o == id);
        }
        !self.skip.iter().any(|s| s == id)
    }

    /// JSON mode and `--yes` both mean "never read stdin".
    fn interactive(&self) -> bool {
        !self.json && !self.yes && std::io::IsTerminal::is_terminal(&std::io::stdin())
    }
}

/// `pub(crate)` (rather than private) so `checks::mod`'s invariant tests can
/// iterate the real registry instead of hard-coding their own copy of it — a
/// duplicated `vec![]` there would let a sixth check silently escape both
/// invariants (no sudo, no auto-accepted licence) with no compile error.
pub(crate) fn registry() -> Vec<Box<dyn Check>> {
    vec![
        Box::new(checks::flutter::FlutterCheck),
        Box::new(checks::dart::DartCheck),
        Box::new(checks::cocoapods::CocoaPodsCheck),
        Box::new(checks::android::AndroidCheck),
        Box::new(checks::xcode::XcodeCheck),
    ]
}

/// The project root must exist and be a directory before anything probes
/// it — otherwise every check either quietly reports `Missing` (there is
/// nothing on that path to find a toolchain in) or errors in a way that
/// looks like a real diagnosis, and `falcon doctor /no/such/path` prints a
/// confident five-row report and exits 0.
fn validate_root(root: &std::path::Path) -> Result<()> {
    if !root.exists() {
        anyhow::bail!("{} does not exist", root.display());
    }
    if !root.is_dir() {
        anyhow::bail!("{} is not a directory", root.display());
    }
    Ok(())
}

/// `--only`/`--skip` must name real checks. Left unvalidated, `--only
/// bogus` restricts the registry to zero checks (`DoctorOptions::wants`
/// matches nothing), which prints an empty table and exits 0 — a silent
/// false-green from a typo, the worst failure mode a diagnostic tool has.
/// Valid ids are derived from `registry()` rather than a second hardcoded
/// list, so a future sixth check is covered automatically.
fn validate_check_names(opts: &DoctorOptions) -> Result<()> {
    let valid: Vec<&'static str> = registry().iter().map(|c| c.id()).collect();
    check_names_known("--only", &opts.only, &valid)?;
    check_names_known("--skip", &opts.skip, &valid)?;
    Ok(())
}

fn check_names_known(flag: &str, names: &[String], valid: &[&str]) -> Result<()> {
    for name in names {
        if !valid.contains(&name.as_str()) {
            anyhow::bail!(
                "{} names an unknown check {:?} — valid checks are: {}",
                flag,
                name,
                valid.join(", ")
            );
        }
    }
    Ok(())
}

/// `None` when `root` looks like a Dart/Flutter project. Called only after
/// `validate_root` has confirmed `root` exists, so "no pubspec.yaml" here
/// means exactly that — not a nonexistent path masquerading as one.
fn project_warning(root: &std::path::Path) -> Option<String> {
    if root.join("pubspec.yaml").exists() {
        return None;
    }
    Some(format!(
        "{} has no pubspec.yaml — this does not look like a Dart/Flutter \
         project. The checks below still ran and report real information \
         (e.g. a missing Flutter SDK is still missing), but do not read \
         this as an ordinary clean bill of health.",
        root.display()
    ))
}

/// Fetch the release manifest. A failure is not fatal — fixes degrade to Manual.
///
/// When `FALCON_DOCTOR_MANIFEST_FILE` is set, the manifest is read from that
/// path instead of curled — this is what makes `tests/doctor_cli.rs` (which
/// runs the real binary, including on `--dry-run`) hermetic, rather than
/// paying a `curl --max-time 20` per test in a network-isolated sandbox.
fn fetch_manifest(host_os: host::Os) -> Option<ReleaseManifest> {
    if let Ok(path) = std::env::var("FALCON_DOCTOR_MANIFEST_FILE") {
        let text = std::fs::read_to_string(&path).ok()?;
        return ReleaseManifest::parse(&text).ok();
    }
    let out = std::process::Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https",
            // See the matching comment in exec.rs's `CurlDownloader::fetch`:
            // `--proto` alone does not stop a redirect from downgrading to
            // plain http.
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--max-time",
            "20",
        ])
        .arg(manifest_url(host_os))
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    ReleaseManifest::parse(&String::from_utf8_lossy(&out.stdout)).ok()
}

/// The context a check probes against. Re-probing after a fix must ask the
/// machine exactly the way the first probe did, so both go through here.
fn context(
    opts: &DoctorOptions,
    host_info: &host::HostInfo,
    arch: host::Arch,
    manifest: &Option<ReleaseManifest>,
) -> CheckContext {
    CheckContext {
        root: opts.root.clone(),
        host: host_info.clone(),
        arch,
        manifest: manifest.clone(),
        runner: Box::new(RealRunner),
    }
}

/// Did this plan actually change the machine? A dry run reports every step
/// `Skipped`, so it completed nothing and must not be treated as a repair.
fn plan_completed(outcomes: &[Outcome]) -> bool {
    outcomes.iter().any(|o| matches!(o, Outcome::Done { .. }))
        && !outcomes
            .iter()
            .any(|o| matches!(o, Outcome::Failed { .. } | Outcome::AwaitingManual { .. }))
}

/// The exit code must describe the machine as it is *now*, not as it was before
/// we repaired it. Any check whose plan ran to completion is asked again rather
/// than assumed fixed — the honest answer comes from the machine, not the plan.
fn settle(
    checks: Vec<CheckResult>,
    applied: &HashMap<String, Vec<Outcome>>,
    reprobe: impl Fn(&str) -> Option<CheckResult>,
) -> Vec<CheckResult> {
    checks
        .into_iter()
        .map(|c| match applied.get(&c.id) {
            Some(outcomes) if plan_completed(outcomes) => reprobe(&c.id).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// Probe every relevant check against one shared host/arch/manifest snapshot.
/// The single loop both `run()` and `diagnose()` build their result on, so
/// the two phases can never drift on what counts as "relevant" or how a
/// check is probed.
fn probe_all(
    opts: &DoctorOptions,
    host_info: &host::HostInfo,
    arch: host::Arch,
    manifest: &Option<ReleaseManifest>,
) -> Diagnosis {
    let mut results = Vec::new();
    for check in registry() {
        if !opts.wants(check.id()) {
            continue;
        }
        results.push(check.probe(&context(opts, host_info, arch, manifest)));
    }
    Diagnosis {
        host: host_info.clone(),
        checks: results,
        project_warning: project_warning(&opts.root),
    }
}

/// Fetch the manifest unless `--offline` asked us not to. Diagnosis never
/// needs the network on its own; without a manifest, fixes degrade to
/// `FixKind::Manual` exactly as they do when a fetch fails on its own.
fn maybe_fetch_manifest(opts: &DoctorOptions, os: host::Os) -> Option<ReleaseManifest> {
    if opts.offline {
        return None;
    }
    fetch_manifest(os)
}

/// Phase one: probe every relevant check. Never mutates anything — safe to
/// call speculatively (this is what the MCP `doctor` tool does by default).
pub fn diagnose(opts: &DoctorOptions) -> Result<Diagnosis> {
    validate_root(&opts.root)?;
    validate_check_names(opts)?;
    let host_info = host::detect();
    let arch = host::current_arch();
    let manifest = maybe_fetch_manifest(opts, host::current_os());
    Ok(probe_all(opts, &host_info, arch, &manifest))
}

/// What an `execute()` call reports back.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExecutionReport {
    pub steps: Vec<Outcome>,
    /// "ok" | "awaiting_manual_step" | "failed"
    pub status: String,
    /// What a CLI user would see printed after a successful install — the
    /// `export PATH=...` line and which shell rc file to add it to. `apply()`
    /// never prints this when `opts.silent`, so a silent (MCP) caller gets it
    /// here as data instead of losing it. In practice at most one entry —
    /// only Flutter's install plan carries a `PathHint` step — but this stays
    /// a `Vec` so a future check that also needs PATH changes isn't dropped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path_hints: Vec<String>,
}

/// Phase two: run every fixable check's plan using the decisions already on
/// `opts` (`channel` / `flutter_version` / `dir`). Never prompts — this is
/// the non-interactive path the MCP `doctor` tool's `execute: true` call
/// uses, so every question it needs must already be answered by the caller.
pub fn execute(opts: &DoctorOptions) -> Result<ExecutionReport> {
    validate_root(&opts.root)?;
    validate_check_names(opts)?;
    let host_info = host::detect();
    let arch = host::current_arch();
    let manifest = maybe_fetch_manifest(opts, host::current_os());
    let diagnosis = probe_all(opts, &host_info, arch, &manifest);

    let mut outcomes = Vec::new();
    let mut path_hints = Vec::new();
    for check in registry() {
        let Some(probed) = diagnosis.checks.iter().find(|c| c.id == check.id()) else {
            continue;
        };
        let Some(offer) = &probed.fix else { continue };
        if offer.kind == FixKind::Manual {
            continue;
        }
        let mut decisions = HashMap::new();
        if let Some(c) = &opts.channel {
            decisions.insert("flutter.channel".to_string(), c.clone());
        }
        if let Some(v) = &opts.flutter_version {
            decisions.insert("flutter.version".to_string(), v.clone());
        }
        if let Some(d) = &opts.dir {
            decisions.insert("flutter.dir".to_string(), d.to_string_lossy().to_string());
        }
        let ctx = context(opts, &host_info, arch, &manifest);
        let (check_outcomes, check_hints) = apply(check.as_ref(), &ctx, &decisions, opts)?;
        outcomes.extend(check_outcomes);
        path_hints.extend(check_hints);
    }

    let status = if outcomes
        .iter()
        .any(|o| matches!(o, Outcome::AwaitingManual { .. }))
    {
        "awaiting_manual_step"
    } else if outcomes.iter().any(|o| matches!(o, Outcome::Failed { .. })) {
        "failed"
    } else {
        "ok"
    };

    Ok(ExecutionReport {
        steps: outcomes,
        status: status.to_string(),
        path_hints,
    })
}

pub fn run(opts: &DoctorOptions) -> Result<i32> {
    // A validation failure here is a *usage* error — the same category as
    // clap's own "invalid value for --channel", which already exits 2 —
    // so it must exit the same way clap does, not propagate as a generic
    // `Err` and hit main.rs's catch-all exit(1). Exit 1 means "warnings";
    // a CI gate written as `falcon doctor "$p"; [ $? -le 1 ] && proceed`
    // would treat a typo'd --only as pass-with-warnings and carry on —
    // the exact false-green this validation exists to prevent, just moved
    // from exit 0 to exit 1. `diagnose()`/`execute()` (the MCP path) still
    // propagate these as a normal `Err` via `?` below unchanged — MCP has
    // no process exit code to get wrong, only an error string.
    if let Err(e) = validate_root(&opts.root).and_then(|_| validate_check_names(opts)) {
        eprintln!("{}: {}", "error".red(), e);
        return Ok(2);
    }
    let host_info = host::detect();
    let arch = host::current_arch();
    let manifest = maybe_fetch_manifest(opts, host::current_os());

    let diagnosis = probe_all(opts, &host_info, arch, &manifest);

    if opts.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report::render_json_with_fix_status(
                &diagnosis, opts.fix
            ))?
        );
        return Ok(exit_code(&diagnosis.checks, &[]));
    }
    print!("{}", report::render_text(&diagnosis));

    let applied = apply_fixes(&diagnosis, &manifest, &host_info, arch, opts)?;
    let settled = settle(diagnosis.checks.clone(), &applied, |id| {
        registry()
            .into_iter()
            .find(|c| c.id() == id)
            .map(|c| c.probe(&context(opts, &host_info, arch, &manifest)))
    });
    let outcomes: Vec<Outcome> = applied.into_values().flatten().collect();
    Ok(exit_code(&settled, &outcomes))
}

/// Offer, confirm and run every fix the diagnosis makes available, keyed by
/// check id so each check's outcomes can be judged on their own.
fn apply_fixes(
    diagnosis: &Diagnosis,
    manifest: &Option<ReleaseManifest>,
    host_info: &host::HostInfo,
    arch: host::Arch,
    opts: &DoctorOptions,
) -> Result<HashMap<String, Vec<Outcome>>> {
    let mut applied: HashMap<String, Vec<Outcome>> = HashMap::new();
    // `apply()` needs the `Check` itself (to call `.plan()`), not just its
    // probed `CheckResult`, so pair each registered check with its result.
    for check in registry() {
        let Some(probed) = diagnosis.checks.iter().find(|c| c.id == check.id()) else {
            continue;
        };
        let Some(offer) = &probed.fix else { continue };
        if offer.kind == FixKind::Manual {
            continue;
        }
        // `--dry-run` alone must still show the plan preview — it executes
        // nothing by construction (see the `dry_run` gate in
        // `execute_plan`), so asking "Fix now?" first buys nothing and the
        // README promises `--dry-run` shows the plan without requiring
        // `--fix` too.
        if !opts.fix && !opts.dry_run && !confirm(&format!("Fix {} now?", probed.id), opts)? {
            if !opts.interactive() && !opts.silent {
                println!(
                    "\n  a fix is available for {} — run with --fix to apply",
                    probed.id
                );
            }
            continue;
        }
        let Some(decisions) = collect_decisions(offer, opts)? else {
            if !opts.silent {
                println!("\n  skipping {}: no answer given", probed.id);
            }
            continue;
        };
        let ctx = context(opts, host_info, arch, manifest);
        let (outcomes, _hints) = apply(check.as_ref(), &ctx, &decisions, opts)?;
        applied.insert(probed.id.clone(), outcomes);
    }
    Ok(applied)
}

fn confirm(question: &str, opts: &DoctorOptions) -> Result<bool> {
    if !opts.interactive() {
        return Ok(false);
    }
    use std::io::Write;
    print!("{} [Y/n]: ", question);
    std::io::stdout().flush()?;
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line)? == 0 {
        return Ok(false);
    }
    Ok(!matches!(
        line.trim().to_ascii_lowercase().as_str(),
        "n" | "no"
    ))
}

/// Ask (or infer) every question the fix needs. `None` means the user bailed.
fn collect_decisions(
    offer: &FixOffer,
    opts: &DoctorOptions,
) -> Result<Option<HashMap<String, String>>> {
    let stdin = std::io::stdin();
    let mut reader = stdin.lock();
    let mut out = std::io::stdout();
    let mut answers = HashMap::new();
    for q in &offer.questions {
        let preset = match q.id.as_str() {
            "flutter.channel" => opts.channel.clone(),
            "flutter.version" => opts.flutter_version.clone(),
            "flutter.dir" => opts.dir.as_ref().map(|d| d.to_string_lossy().to_string()),
            _ => None,
        };
        let Some(value) = prompt::answer(
            q,
            preset.as_deref(),
            !opts.interactive(),
            &mut reader,
            &mut out,
        ) else {
            return Ok(None);
        };
        answers.insert(q.id.clone(), value);
    }
    Ok(Some(answers))
}

/// Build and run one check's fix. Check-agnostic: the plan itself comes from
/// `check.plan()`, so this has no `if check.id == "flutter"` branch — a new
/// check only needs to implement `plan()` to be fixable here.
///
/// Returns the outcomes plus any PATH hint text the plan produced. When
/// `opts.silent` is false (the CLI's only mode) both are also printed, byte
/// for byte the same as before this function returned anything — a silent
/// caller gets the hint text back as data instead of losing it, since it
/// never appears in its terminal.
fn apply(
    check: &dyn Check,
    ctx: &CheckContext,
    decisions: &HashMap<String, String>,
    opts: &DoctorOptions,
) -> Result<(Vec<Outcome>, Vec<String>)> {
    let plan = match check.plan(ctx, decisions) {
        Ok(p) => p,
        Err(e) => return Ok((vec![announced_failure(&e)], vec![])),
    };
    if plan.steps.is_empty() {
        return Ok((vec![], vec![]));
    }

    // Only Flutter's plan carries a `flutter.dir` decision; for every other
    // check this is a no-op, so the check stays generic rather than gated on
    // check id.
    if !opts.dry_run {
        if let Some(dir) = decisions.get("flutter.dir") {
            if let Err(e) = dir_is_usable(std::path::Path::new(dir)) {
                return Ok((vec![announced_failure(&e)], vec![]));
            }
        }
    }

    let policy = if opts.interactive() {
        HandoffPolicy::Prompt
    } else {
        HandoffPolicy::Report
    };
    if opts.dry_run && !opts.silent {
        print!("{}", report::render_plan_preview(&plan));
    }
    let outcomes = execute_plan(&plan, &RealRunner, &CurlDownloader, policy, opts.dry_run);
    announce(&outcomes, opts.silent);
    // A dry run's outcomes are all `Skipped` — nothing was installed, so a
    // PATH hint here would point at an SDK that was never written to disk.
    let hints = if opts.dry_run || outcomes.iter().any(|o| matches!(o, Outcome::Failed { .. })) {
        vec![]
    } else {
        let hints = path_hints(&plan);
        if !opts.silent {
            for hint in &hints {
                print!("{}", hint);
            }
        }
        hints
    };
    Ok((outcomes, hints))
}

/// Build a failure outcome *and* say so on stderr, so a fix that stops early
/// is never silent. Always stderr, never gated on `silent`: it's diagnostic
/// prose, not protocol data, and the failure is already returned as data in
/// the `Outcome` itself for any caller that only reads the response.
fn announced_failure(error: &str) -> Outcome {
    eprintln!("\n  failed: {}", error);
    Outcome::Failed {
        error: error.to_string(),
    }
}

/// Surface the outcomes a user must act on. A failure always goes to
/// stderr — that stays unconditional even when `silent`, since stderr is
/// never the MCP stdio JSON-RPC stream. `AwaitingManual`'s stdout line is
/// suppressed when `silent` because its command is already returned as data
/// in the `Outcome` itself (see `ExecutionReport::steps`); a silent caller
/// must not have it land in the same stream as the JSON-RPC response.
fn announce(outcomes: &[Outcome], silent: bool) {
    for o in outcomes {
        match o {
            Outcome::Failed { error } => eprintln!("\n  failed: {}", error),
            Outcome::AwaitingManual { command } => {
                if !silent {
                    println!("\n  waiting on you to run: {}", command)
                }
            }
            Outcome::Done { .. } | Outcome::Skipped { .. } => {}
        }
    }
}

/// Render the PATH hint for every `PathHint` step in the plan (in practice
/// zero or one — only Flutter's install plan carries one). Falcon prints the
/// export line; it never edits a shell rc file. Text, not a print: shared by
/// `apply()`'s printed hint and `ExecutionReport::path_hints`, so the two
/// can never drift apart on wording.
fn path_hints(plan: &Plan) -> Vec<String> {
    plan.steps
        .iter()
        .filter_map(|step| match step {
            Step::PathHint { dir, rc_file, .. } => {
                let lead = if host::current_os() == host::Os::Windows {
                    "Run this in PowerShell, then open a new terminal"
                } else {
                    "Add this to your shell, then restart it"
                };
                let mut hint =
                    format!("\n{lead}:\n  {}\n", flutter::install::path_export_line(dir));
                if let Some(rc) = rc_file {
                    hint.push_str(&format!("  (your shell reads {})\n", rc.display()));
                }
                hint.push_str("`flutter` will not be on PATH in this shell until you do.\n");
                Some(hint)
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests;

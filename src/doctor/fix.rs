//! Offering, confirming and applying fixes, and reporting what they did.

use super::*;

/// Offer, confirm and run every fix the diagnosis makes available, keyed by
/// check id so each check's outcomes can be judged on their own.
pub(super) fn apply_fixes(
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

pub(super) fn confirm(question: &str, opts: &DoctorOptions) -> Result<bool> {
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
pub(super) fn collect_decisions(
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
pub(super) fn apply(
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
pub(super) fn announced_failure(error: &str) -> Outcome {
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
pub(super) fn announce(outcomes: &[Outcome], silent: bool) {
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
pub(super) fn path_hints(plan: &Plan) -> Vec<String> {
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

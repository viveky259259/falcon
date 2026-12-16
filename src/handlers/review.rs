//! `review` and codebase-intelligence report handlers.

use super::*;

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_review(
    path: PathBuf,
    diff: String,
    format: ReviewFormat,
    strictness: falcon::review::pr_review::ReviewStrictness,
    baseline: Option<PathBuf>,
    update_baseline: Option<PathBuf>,
    semantic: bool,
    no_defer_to_analyzer: bool,
) -> Result<()> {
    if !path.is_dir() {
        anyhow::bail!("project path {} is not a directory", path.display());
    }
    let config = FalconConfig::load(&path)?;
    let changed_files = falcon::review::pr_review::changed_dart_files(&path, &diff)?;
    // `thorough` adds the review observations (error handling, naming,
    // pattern consistency, missing tests) on top of the lint findings.
    let observations = if matches!(
        strictness,
        falcon::review::pr_review::ReviewStrictness::Thorough
    ) {
        falcon::review::pr_review::review_diff(&path, &diff, &config, strictness)?.observations
    } else {
        Vec::new()
    };
    let falcon = Falcon::new(config)?;
    let mut report = falcon.analyze_files_with_project_context(&path, &changed_files)?;
    report.file_count = changed_files.len();
    report.project_path = Some(path.clone());
    report.issues.extend(
        observations
            .into_iter()
            .map(falcon::review::pr_review::ReviewObservation::into_issue),
    );

    if matches!(
        strictness,
        falcon::review::pr_review::ReviewStrictness::Quick
    ) {
        // Quick keeps the bugs: rules whose own default is Error (a rule
        // listed by name runs at Warning at most, so the configured
        // severity can't tell them apart).
        report.issues.retain(|issue| {
            falcon::review::triage::impact(&issue.rule, issue.severity) == Severity::Error
        });
    }

    let should_run_semantic = semantic || falcon::paths::has_package_config(&path);
    if should_run_semantic {
        if let Some(analyzer_diagnostics) = falcon::analyzer_bridge::run_dart_analyze(&path)? {
            let (filtered, _) = falcon::analyzer_bridge::defer_to_analyzer(
                &report.issues,
                &analyzer_diagnostics,
                no_defer_to_analyzer,
            );
            report.issues = filtered;
        }
    }

    let unfiltered_issues = report.issues.clone();
    if let Some(ref baseline_path) = update_baseline {
        Baseline::create_at_path(&unfiltered_issues, &path, baseline_path)?;
    }
    if let Some(ref baseline_path) = baseline {
        let bl = Baseline::load_path(baseline_path)?;
        let aliases = review_baseline_file_aliases(&path, &diff)?;
        report.issues = bl.filter_new_issues_with_file_aliases(report.issues, &path, &aliases);
    }

    render_review_report(&report, &path, format, &changed_files);
    if !report.issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn review_baseline_file_aliases(
    path: &Path,
    diff: &str,
) -> Result<HashMap<String, Vec<String>>> {
    let renames = falcon::review::pr_review::renamed_dart_files(path, diff)?;
    let mut aliases: HashMap<String, Vec<String>> = HashMap::new();
    for (new_path, old_path) in renames {
        let new_rel = new_path
            .strip_prefix(path)
            .unwrap_or(&new_path)
            .to_string_lossy()
            .to_string();
        let old_rel = old_path
            .strip_prefix(path)
            .unwrap_or(&old_path)
            .to_string_lossy()
            .to_string();
        aliases.entry(new_rel).or_default().push(old_rel);
    }
    Ok(aliases)
}

pub(crate) fn render_review_report(
    report: &falcon::reporters::AnalysisReport,
    path: &Path,
    format: ReviewFormat,
    changed_files: &[PathBuf],
) {
    match format {
        ReviewFormat::Review => {
            let sources: Vec<(String, String)> = changed_files
                .iter()
                .filter_map(|f| {
                    let full = if f.is_absolute() {
                        f.clone()
                    } else {
                        path.join(f)
                    };
                    let text = std::fs::read_to_string(&full).ok()?;
                    let rel = full
                        .strip_prefix(path)
                        .unwrap_or(&full)
                        .display()
                        .to_string();
                    Some((rel, text))
                })
                .collect();
            let triage = falcon::review::triage::triage(&report.issues, &sources, path);
            print!("{}", falcon::review::triage::to_markdown(&triage));
        }
        ReviewFormat::Gh => {
            print!(
                "{}",
                falcon::ci::pr_comment::format_pr_comment(report, path)
            );
        }
        ReviewFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&falcon::reporters::json::versioned("review", serde_json::json!({
                    "summary": {
                        "files_analyzed": report.file_count,
                        "errors": report.error_count(),
                        "warnings": report.warning_count(),
                        "info": report.info_count(),
                    },
                    "issues": report.issues.iter().map(|issue| {
                        serde_json::json!({
                            "rule": issue.rule,
                            "message": issue.message,
                            "severity": issue.severity.to_string(),
                            "file": issue.file.strip_prefix(path).unwrap_or(&issue.file).to_string_lossy(),
                            "line": issue.line,
                            "column": issue.column,
                        })
                    }).collect::<Vec<_>>(),
                })))
                .unwrap_or_default()
            );
        }
        ReviewFormat::Sarif => {
            SarifReporter { output_path: None }.report_analysis(report);
        }
    }
}

pub(crate) fn handle_codebase_intel(path: PathBuf) -> Result<()> {
    ensure_path_exists(&path)?;
    let config = load_command_config(&path, None)?;
    let report = falcon::review::codebase_intel::analyze_codebase(&path, &config)?;
    falcon::review::codebase_intel::print_codebase_report(&report, &path);
    Ok(())
}

pub(crate) fn handle_trends(path: PathBuf, last: usize) -> Result<()> {
    let history = falcon::dashboard::snapshot::load_history(&path)?;
    match falcon::dashboard::trends::analyze_trends(&history, last) {
        Some(report) => falcon::dashboard::trends::print_trend_report(&report),
        None => {
            println!(
                "  Need at least 2 snapshots for trends. Run: falcon check or falcon x dashboard snapshot"
            );
        }
    }
    Ok(())
}

pub(crate) fn handle_rule_impact(path: PathBuf) -> Result<()> {
    let history = falcon::dashboard::snapshot::load_history(&path)?;
    if history.is_empty() {
        println!("  No snapshots yet. Run: falcon check or falcon x dashboard snapshot");
    } else {
        let impacts = falcon::dashboard::rule_impact::measure_rule_impact(&history);
        falcon::dashboard::rule_impact::print_rule_impact(&impacts);
        let recs = falcon::dashboard::rule_impact::auto_tune_recommendations(&impacts);
        falcon::dashboard::rule_impact::print_recommendations(&recs);
    }
    Ok(())
}

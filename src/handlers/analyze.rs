//! `analyze`, smells, metrics and preflight check handlers.

use super::*;

// CLI command handlers take all their flags as parameters by design.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_analyze(
    path: PathBuf,
    format: OutputFormat,
    output: Option<PathBuf>,
    config: Option<PathBuf>,
    since: Option<String>,
    baseline: Option<PathBuf>,
    update_baseline: Option<PathBuf>,
    semantic: bool,
    no_defer_to_analyzer: bool,
    fail_on: FailLevel,
    preset: Option<String>,
    no_graph: bool,
    graph_output: Option<PathBuf>,
    exclude_public_api: bool,
) -> Result<()> {
    let mut falcon_config = load_command_config(&path, config.as_deref())?;

    if let Some(ref preset_name) = preset {
        match falcon::plugins::presets::get_preset(preset_name) {
            Some(p) => {
                falcon_config.rules = p.rules;
                eprintln!(
                    "  {} Using preset '{}' ({} rules)",
                    "▸".bright_cyan(),
                    preset_name.bright_white(),
                    falcon_config.rules.len()
                );
            }
            None => {
                eprintln!(
                            "Unknown preset '{}'. Available: recommended, strict, flutter, riverpod, bloc, performance, ai-generated",
                            preset_name
                        );
                process::exit(1);
            }
        }
    }

    let falcon = Falcon::new(falcon_config.clone())?;

    let report = if let Some(ref git_ref) = since {
        run_incremental(&falcon, &path, git_ref, &falcon_config)?
    } else {
        falcon.analyze(&path)?
    };

    if !no_graph && (path.is_dir() || graph_output.is_some()) {
        let graph = falcon.generate_project_graph(&path)?;
        match graph_output {
            Some(output) => graph.write_to(&output)?,
            None => {
                graph.save_project(&path)?;
            }
        }
    }

    let mut issues = report.issues;

    if exclude_public_api {
        // `unused-code` only reports public (non-`_`) declarations, which
        // other packages may use.
        issues.retain(|issue| issue.rule != "unused-code");
    }

    if semantic {
        if let Some(analyzer_diagnostics) = falcon::analyzer_bridge::run_dart_analyze(&path)? {
            let (filtered, _) = falcon::analyzer_bridge::defer_to_analyzer(
                &issues,
                &analyzer_diagnostics,
                no_defer_to_analyzer,
            );
            issues = filtered;
        }
    }

    let (preflight_issues, preflight_exit) =
        run_analyze_preflight_rollup(&path, &falcon_config, &format)?;
    issues.extend(preflight_issues.into_iter().map(|issue| {
        falcon::reporters::Issue {
            rule: issue.rule_id,
            message: format!("{}: {}", issue.title, issue.message),
            severity: issue.severity,
            file: issue
                .file
                .map(|file| path.join(file))
                .unwrap_or_else(|| path.clone()),
            line: issue.line.unwrap_or(1),
            column: 1,
        }
    }));
    let unfiltered_issues = issues.clone();

    if let Some(ref baseline_path) = baseline {
        let bl = Baseline::load_path(baseline_path)?;
        issues = bl.filter_new_issues(issues, &path);
    }

    if let Some(ref baseline_path) = update_baseline {
        let path_written = Baseline::create_at_path(&unfiltered_issues, &path, baseline_path)?;
        eprintln!("Baseline updated: {}", path_written.display());
    }

    let final_report = falcon::reporters::AnalysisReport {
        issues,
        metrics: report.metrics,
        file_count: report.file_count,
        project_path: report.project_path,
    };

    // Only when the user didn't choose a file: an explicit `-o`, even
    // `-o falcon-report.html`, is written exactly there.
    let organized = match &output {
        Some(_) => None,
        None => organized_report_path(&path, &format)?,
    };
    let output = output
        .or_else(|| organized.clone())
        .unwrap_or_else(|| PathBuf::from(DEFAULT_REPORT));
    let writes_file = !matches!(format, OutputFormat::Console | OutputFormat::Json);
    if organized.is_none() && writes_file {
        // An explicit `-o` inside .falcon-data is pinned before it is written,
        // so no prune can delete it or a Falcon folder that holds it.
        falcon::project_data::pin_output_at(&output, "reports", "cli:check").map_err(|e| {
            anyhow::anyhow!(
                "not writing {}: it could not be recorded in .falcon-data, so it \
                 would not be protected from pruning ({e})",
                output.display()
            )
        })?;
    }
    get_reporter(&format, &output).try_report_analysis(&final_report)?;
    if let Some(file) = &organized {
        eprintln!("Report written to {}", file.display());
        if let Err(e) = falcon::project_data::record_output_at(file, "reports", "cli:check", true) {
            eprintln!(
                "warning: could not index the report in .falcon-data ({e}); nothing was pruned"
            );
        }
    }

    // Auto-save snapshot for history tracking
    let snap_root = if path.is_dir() {
        path.clone()
    } else {
        path.parent().unwrap_or(&path).to_path_buf()
    };
    let snapshot =
        falcon::dashboard::snapshot::AnalysisSnapshot::capture(&final_report, &snap_root);
    if let Err(e) = falcon::dashboard::snapshot::save_snapshot(&snap_root, &snapshot) {
        log::debug!("Could not save snapshot: {}", e);
    }

    let mut exit_code = if should_fail(&final_report, &fail_on) {
        1
    } else {
        0
    };
    exit_code = exit_code.max(preflight_exit);

    if exit_code != 0 {
        process::exit(exit_code);
    }
    Ok(())
}

pub(crate) fn run_analyze_preflight_rollup(
    path: &Path,
    config: &FalconConfig,
    format: &OutputFormat,
) -> Result<(Vec<falcon::preflight::PreflightIssue>, i32)> {
    if !config.analyze.preflight.enabled {
        return Ok((Vec::new(), 0));
    }
    let mut issues = Vec::new();
    for check in [
        "check-assets",
        "check-a11y",
        "check-pods",
        "check-platform-deps",
    ] {
        if config
            .analyze
            .preflight
            .skip
            .iter()
            .any(|skip| skip == check)
        {
            continue;
        }
        if matches!(format, OutputFormat::Console) {
            println!("\n── pre-flight: {} ──", check);
        }
        let findings = match check {
            "check-assets" => falcon::check_assets::inspect(path, config)?,
            "check-a11y" => falcon::check_a11y::inspect(path, config)?,
            "check-pods" => falcon::check_pods::inspect(path, config, false)?,
            "check-platform-deps" => {
                falcon::check_platform_deps::inspect(path, config, false, None)?
            }
            _ => unreachable!(),
        };
        issues.extend(findings);
    }
    let exit = falcon::preflight::exit_code_for_issues(&issues);
    Ok((issues, exit))
}

pub(crate) fn handle_smells(
    path: PathBuf,
    format: OutputFormat,
    output: PathBuf,
    config: Option<PathBuf>,
    limit: usize,
) -> Result<()> {
    let falcon_config = load_command_config(&path, config.as_deref())?;
    let falcon = Falcon::new(falcon_config.clone())?;

    // 1. Full analysis (rules + metrics)
    let report = falcon.analyze(&path)?;
    let mut all_issues = report.issues;

    // 2. Dead-code-path detector (in case the rule is gated off)
    let exclude: Vec<glob::Pattern> = falcon_config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();
    all_issues.extend(falcon::resolver::dead_code::detect_dead_code(
        &path, &exclude,
    ));

    // 3. Unused files (so dead-folder rollup has data to work from)
    let resolver = falcon::resolver::ProjectResolver::new(&path, &falcon_config)?;
    let unused_file_issues = resolver.find_unused_files().unwrap_or_default();
    let unused_set: std::collections::HashSet<std::path::PathBuf> =
        unused_file_issues.iter().map(|i| i.file.clone()).collect();
    all_issues.extend(unused_file_issues);

    // Steps 2 and 3 repeat findings the enabled rules already reported.
    let mut seen = std::collections::HashSet::new();
    all_issues.retain(|i| seen.insert((i.rule.clone(), i.file.clone(), i.line, i.column)));

    // 4. Dead-folder rollup
    let dead_folders = falcon::smells::dead_folders::find_dead_folders(&path, &unused_set);

    // 5. Categorize and print
    let summary = falcon::smells::SmellsSummary::from_issues(&all_issues, dead_folders);
    match format {
        OutputFormat::Console | OutputFormat::Json => {
            print_smells_summary(&summary, &path, limit, &format)?
        }
        // File formats carry flat issue lists; write every categorized smell.
        _ => get_reporter(&format, &output).try_report_issues(&all_issues)?,
    }

    if !summary.security_smells.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_metrics(
    path: PathBuf,
    format: OutputFormat,
    output: PathBuf,
    config: Option<PathBuf>,
) -> Result<()> {
    let falcon_config = load_command_config(&path, config.as_deref())?;
    let falcon = Falcon::new(falcon_config)?;
    let metrics = falcon.calculate_metrics(&path)?;

    get_reporter(&format, &output).try_report_metrics(&metrics)?;
    Ok(())
}

pub(crate) fn handle_check_unused_code(
    path: PathBuf,
    format: OutputFormat,
    output: PathBuf,
) -> Result<()> {
    require_existing_path(&path)?;
    let config = FalconConfig::load(&path)?;
    let falcon = Falcon::new(config)?;
    let issues = falcon.check_unused_code(&path)?;

    get_reporter(&format, &output).try_report_issues(&issues)?;

    if !issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_check_unused_files(
    path: PathBuf,
    format: OutputFormat,
    output: PathBuf,
) -> Result<()> {
    require_existing_path(&path)?;
    let config = FalconConfig::load(&path)?;
    let falcon = Falcon::new(config)?;
    let issues = falcon.check_unused_files(&path)?;

    get_reporter(&format, &output).try_report_issues(&issues)?;

    if !issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_check_dependencies(
    path: PathBuf,
    format: OutputFormat,
    output: PathBuf,
) -> Result<()> {
    let config = FalconConfig::load(&path)?;
    let falcon = Falcon::new(config)?;
    let issues = falcon.check_dependencies(&path)?;

    get_reporter(&format, &output).try_report_issues(&issues)?;

    if !issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_check_assets_preflight(
    path: PathBuf,
    format: falcon::preflight::OutputFormat,
) -> Result<()> {
    let config = FalconConfig::load(&path)?;
    let code = falcon::check_assets::run(&path, format, &config)?;
    if code != 0 {
        process::exit(code);
    }
    Ok(())
}

pub(crate) fn handle_check_a11y(
    path: PathBuf,
    format: falcon::preflight::OutputFormat,
) -> Result<()> {
    let config = FalconConfig::load(&path)?;
    let code = falcon::check_a11y::run(&path, format, &config)?;
    if code != 0 {
        process::exit(code);
    }
    Ok(())
}

pub(crate) fn handle_check_pods(
    path: PathBuf,
    format: falcon::preflight::OutputFormat,
    refresh: bool,
) -> Result<()> {
    let config = FalconConfig::load(&path)?;
    let code = falcon::check_pods::run(&path, format, &config, refresh)?;
    if code != 0 {
        process::exit(code);
    }
    Ok(())
}

pub(crate) fn handle_check_platform_deps(
    path: PathBuf,
    format: falcon::preflight::OutputFormat,
    refresh: bool,
    platform: Option<falcon::preflight::TargetPlatform>,
) -> Result<()> {
    let config = FalconConfig::load(&path)?;
    let code = falcon::check_platform_deps::run(&path, format, &config, refresh, platform)?;
    if code != 0 {
        process::exit(code);
    }
    Ok(())
}

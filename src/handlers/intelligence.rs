//! Refactor simulation, test generation and other analysis handlers.

use super::*;

/// Fail with a clear error when a command's input path is missing, instead of
/// scanning nothing and reporting a clean result with exit code 0.
pub(crate) fn require_path(path: &Path) -> Result<()> {
    if !path.exists() {
        anyhow::bail!("Path does not exist: {}", path.display());
    }
    Ok(())
}

pub(crate) fn handle_refactor_sim(
    path: PathBuf,
    scenario: falcon::analysis::refactor_sim::RefactorScenario,
    json: bool,
) -> Result<()> {
    require_path(&path)?;
    let impact = falcon::analysis::refactor_sim::simulate_refactor(&path, &scenario)?;
    if json {
        let j = serde_json::to_string_pretty(&impact)?;
        println!("{}", j);
    } else {
        falcon::analysis::refactor_sim::print_refactor_impact(&impact);
    }
    Ok(())
}

pub(crate) fn handle_test_gen(path: PathBuf, write: bool) -> Result<()> {
    require_path(&path)?;
    let stubs = falcon::analysis::test_gen::generate_test_stubs(&path);
    falcon::analysis::test_gen::print_test_gen_summary(&stubs);

    if write {
        let mut written = 0;
        let base = falcon::analysis::test_gen::output_root(&path);
        for stub in &stubs {
            let test_path = base.join(&stub.test_file);
            if !test_path.exists() && !stub.test_cases.is_empty() {
                if let Some(parent) = test_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let content = falcon::analysis::test_gen::render_test_file(stub);
                if std::fs::write(&test_path, &content).is_ok() {
                    written += 1;
                }
            }
        }
        println!("  {} Wrote {} test file(s)", "✓".green().bold(), written);
    }
    Ok(())
}

pub(crate) fn handle_vuln_scan(path: PathBuf) -> Result<()> {
    require_path(&path)?;
    let findings = falcon::analysis::vuln_radar::scan_vulnerabilities(&path);
    falcon::analysis::vuln_radar::print_vuln_report(&findings);
    if findings
        .iter()
        .any(|f| f.risk_level == falcon::analysis::vuln_radar::RiskLevel::Critical)
    {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_ai_profile(path: PathBuf) -> Result<()> {
    require_path(&path)?;
    let db = falcon::ai_score::benchmark_db::load_benchmark_db(&path)?;
    let profiles = falcon::ai_score::ai_profiling::build_tool_profiles(&db);
    falcon::ai_score::ai_profiling::print_tool_profiles(&profiles);
    Ok(())
}

pub(crate) fn handle_discover_rules(path: PathBuf) -> Result<()> {
    require_path(&path)?;
    let rules = falcon::ai_score::auto_rules::discover_patterns(&path);
    falcon::ai_score::auto_rules::print_proposed_rules(&rules);
    Ok(())
}

pub(crate) fn handle_fix_track(
    path: PathBuf,
    rule: Option<String>,
    outcome: Option<String>,
    file: Option<String>,
    report: bool,
) -> Result<()> {
    if report {
        let history = falcon::ai_score::fix_tracking::load_fix_history(&path)?;
        let mut eff = falcon::ai_score::fix_tracking::compute_effectiveness(&history);
        if let Some(rule) = &rule {
            eff.retain(|e| &e.rule == rule);
            if eff.is_empty() && !history.records.is_empty() {
                println!("  No fixes recorded for rule '{rule}'.");
                return Ok(());
            }
        }
        falcon::ai_score::fix_tracking::print_fix_effectiveness(&eff);
    } else if let (Some(rule), Some(outcome_str), Some(file)) = (rule, outcome, file) {
        let outcome = match outcome_str.as_str() {
            "accepted" | "accept" => falcon::ai_score::fix_tracking::FixOutcome::Accepted,
            "rejected" | "reject" => falcon::ai_score::fix_tracking::FixOutcome::Rejected,
            "modified" | "modify" => falcon::ai_score::fix_tracking::FixOutcome::Modified,
            _ => {
                eprintln!(
                    "Unknown outcome '{}'. Use: accepted, rejected, modified",
                    outcome_str
                );
                process::exit(1);
            }
        };
        falcon::ai_score::fix_tracking::record_fix(&path, &rule, &file, outcome)?;
        println!(
            "  {} Recorded fix outcome for '{}' in {}",
            "✓".green().bold(),
            rule,
            file
        );
    } else {
        eprintln!("Use --report to view, or --rule/--outcome/--file to record");
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_learn(project: PathBuf, db: PathBuf, insights: bool) -> Result<()> {
    if insights {
        let learning_db = falcon::ai_score::cross_project::load_learning_db(&db)?;
        let ins = falcon::ai_score::cross_project::derive_insights(&learning_db);
        falcon::ai_score::cross_project::print_insights(&ins);
    } else {
        let profile = falcon::ai_score::cross_project::record_project(&db, &project)?;
        println!(
            "  {} Recorded project '{}' — {} files, arch: {}, score: {}",
            "✓".green().bold(),
            profile.project_id,
            profile.file_count,
            profile.architecture,
            profile
                .ai_score
                .map_or("N/A".to_string(), |s| format!("{}/100", s))
        );
    }
    Ok(())
}

pub(crate) fn handle_predict(path: PathBuf, json: bool) -> Result<()> {
    let predictions = falcon::ai_score::regression_predict::predict_risks(&path)?;
    if json {
        let j = serde_json::to_string_pretty(&predictions)?;
        println!("{}", j);
    } else {
        falcon::ai_score::regression_predict::print_risk_predictions(&predictions);
    }
    Ok(())
}

pub(crate) fn handle_upgrade_check(path: PathBuf) -> Result<()> {
    require_path(&path)?;
    let findings = falcon::analysis::upgrade_check::check_upgrade_compatibility(&path);
    falcon::analysis::upgrade_check::print_compat_report(&findings);
    if findings.iter().any(|f| f.removed_in.is_some()) {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_marketplace(query: String) -> Result<()> {
    let q = if query.is_empty() {
        None
    } else {
        Some(query.as_str())
    };
    let listings = falcon::platform::marketplace::browse_marketplace(q);
    falcon::platform::marketplace::print_marketplace(&listings, q);
    Ok(())
}

pub(crate) fn handle_certify(path: PathBuf) -> Result<()> {
    let result = falcon::platform::certification::evaluate_certification(&path)?;
    falcon::platform::certification::print_certification(&result);
    Ok(())
}

pub(crate) fn handle_partners() -> Result<()> {
    let partners = falcon::platform::partner::list_partners();
    falcon::platform::partner::print_partners(&partners);
    Ok(())
}

pub(crate) fn handle_check_platform(path: PathBuf) -> Result<()> {
    let issues = falcon::analysis::platform_channels::analyze_platform_channels(&path);
    falcon::analysis::platform_channels::print_platform_summary(&issues);
    if !issues.is_empty() {
        get_reporter(&OutputFormat::Console, &PathBuf::from("")).try_report_issues(&issues)?;
    }
    Ok(())
}

pub(crate) fn handle_check_codegen(path: PathBuf) -> Result<()> {
    let report = falcon::analysis::codegen_quality::analyze_codegen(&path);
    falcon::analysis::codegen_quality::print_codegen_report(&report);
    Ok(())
}

pub(crate) fn handle_check_perf(path: PathBuf) -> Result<()> {
    require_existing_path(&path)?;
    // For a single file, read falcon.yaml from its directory: `load` would
    // otherwise parse the .dart file itself as the config.
    let config_dir = if path.is_dir() {
        path.as_path()
    } else {
        path.parent().unwrap_or_else(|| Path::new("."))
    };
    let config = FalconConfig::load(config_dir)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();
    let report = falcon::analysis::devtools_bridge::analyze_performance_excluding(&path, &exclude);
    falcon::analysis::devtools_bridge::print_perf_report(&report);
    Ok(())
}

pub(crate) fn handle_api(host: String, port: u16, allow_remote: bool, root: PathBuf) -> Result<()> {
    falcon::api::server::start_api_server(&host, port, allow_remote, &root)?;
    Ok(())
}

pub(crate) fn handle_drift(path: PathBuf, since: Option<String>, json: bool) -> Result<()> {
    let report = falcon::ai_score::drift::detect_drift(&path, since.as_deref())?;
    if json {
        let j = serde_json::to_string_pretty(&report)?;
        println!("{}", j);
    } else {
        falcon::ai_score::drift::print_drift_report(&report);
    }
    Ok(())
}

pub(crate) fn handle_self_tune(path: PathBuf) -> Result<()> {
    require_project_dir(&path)?;
    let history = falcon::ai_score::self_tune::record_analysis(&path)?;
    let recs = falcon::ai_score::self_tune::generate_recommendations(&history);
    falcon::ai_score::self_tune::print_tune_recommendations(&recs, &history);
    Ok(())
}

pub(crate) fn handle_score_track(path: PathBuf, history: bool, last: usize) -> Result<()> {
    if history {
        let hist = falcon::ai_score::score_trends::load_score_history(&path)?;
        falcon::ai_score::score_trends::print_score_history(&hist, last);
    } else {
        let snapshot = falcon::ai_score::score_trends::record_score(&path)?;
        println!(
            "  {} Score snapshot recorded: {}/100 (Grade: {}), {} issues",
            "✓".green().bold(),
            snapshot.overall,
            snapshot.grade,
            snapshot.total_issues
        );

        let hist = falcon::ai_score::score_trends::load_score_history(&path)?;
        if hist.snapshots.len() >= 2 {
            let prev = &hist.snapshots[hist.snapshots.len() - 2];
            let delta = falcon::ai_score::score_trends::compare_scores(prev, &snapshot);
            if delta.overall > 0 {
                println!(
                    "    {} Score improved by {} points",
                    "↑".bright_green(),
                    delta.overall
                );
            } else if delta.overall < 0 {
                println!(
                    "    {} Score dropped by {} points",
                    "↓".red(),
                    delta.overall.abs()
                );
            }
        }
    }
    Ok(())
}

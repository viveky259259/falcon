//! Showcase, stability, perf tracking, PR comment and webhook handlers.

use super::*;

pub(crate) fn handle_showcase(
    paths: Vec<PathBuf>,
    format: DocFormat,
    output: Option<PathBuf>,
) -> Result<()> {
    if paths.is_empty() {
        eprintln!("Provide at least one project path to analyze.");
        process::exit(1);
    }
    if output.is_some() && matches!(format, DocFormat::Console) {
        anyhow::bail!("--output writes a markdown report; add --format markdown");
    }

    let mut analyses = Vec::new();
    for path in &paths {
        let name = project_display_name(path);
        match falcon::showcase::analyze_local_project(path, &name) {
            Ok(analysis) => analyses.push(analysis),
            Err(e) => eprintln!(
                "  {} Failed to analyze {}: {}",
                "✗".red(),
                path.display(),
                e
            ),
        }
    }
    if analyses.is_empty() {
        anyhow::bail!(
            "none of the {} project path(s) could be analyzed",
            paths.len()
        );
    }

    let report = falcon::showcase::generate_showcase_report(analyses);

    match format {
        DocFormat::Console => falcon::showcase::print_showcase_report(&report),
        DocFormat::Markdown => {
            let md = falcon::showcase::generate_markdown_report(&report);
            match output {
                Some(out) => {
                    std::fs::write(&out, &md)
                        .map_err(|e| anyhow::anyhow!("Cannot write {}: {}", out.display(), e))?;
                    println!(
                        "  {} Showcase report written to {}",
                        "✓".green().bold(),
                        out.display()
                    );
                }
                None => print!("{}", md),
            }
        }
    }
    Ok(())
}

pub(crate) fn handle_stability_contract() -> Result<()> {
    let contract = falcon::stability::contract::StabilityContract::default();
    falcon::stability::contract::print_stability_contract(&contract);
    Ok(())
}

pub(crate) fn handle_deprecation_status() -> Result<()> {
    falcon::stability::deprecation::print_deprecation_status();
    Ok(())
}

pub(crate) fn handle_perf_track(path: PathBuf, history: bool, last: usize) -> Result<()> {
    if history {
        let hist = falcon::stability::perf_track::load_perf_history(&path)?;
        falcon::stability::perf_track::print_perf_history(&hist, last);
    } else {
        let snapshot = falcon::stability::perf_track::capture_perf_snapshot(&path)?;
        falcon::stability::perf_track::save_perf_snapshot(&path, &snapshot)?;
        println!(
            "  {} Performance snapshot recorded: {} files, {} lines, {}ms",
            "✓".green().bold(),
            snapshot.file_count,
            snapshot.total_lines,
            snapshot.analysis_time_ms
        );

        let hist = falcon::stability::perf_track::load_perf_history(&path)?;
        if let Some(regression) = falcon::stability::perf_track::check_regression(&hist) {
            if regression.is_regression {
                eprintln!(
                    "  {} Performance regression: {:.1}% slower",
                    "⚠".yellow(),
                    regression.time_change_pct
                );
            }
        }
    }
    Ok(())
}

pub(crate) fn handle_mcp() -> Result<()> {
    falcon::mcp::server::run_mcp_server()?;
    Ok(())
}

pub(crate) fn handle_pr_comment(
    path: PathBuf,
    owner: Option<String>,
    repo: Option<String>,
    pr: Option<u32>,
    dry_run: bool,
    config: Option<PathBuf>,
) -> Result<()> {
    let target_flags = [owner.is_some(), repo.is_some(), pr.is_some()];
    if target_flags.contains(&true) && target_flags.contains(&false) {
        anyhow::bail!("--owner, --repo and --pr must be given together");
    }
    let falcon_config = load_command_config(&path, config.as_deref())?;
    let falcon = Falcon::new(falcon_config)?;
    let report = falcon.analyze(&path)?;

    let comment = falcon::ci::pr_comment::format_pr_comment(&report, &path);

    if dry_run {
        println!("{}", comment);
    } else if let (Some(owner), Some(repo), Some(pr)) = (owner, repo, pr) {
        falcon::ci::pr_comment::post_pr_comment(&owner, &repo, pr, &comment)?;
        println!(
            "  {} Posted analysis to {}/{}#{}",
            "✓".green().bold(),
            owner,
            repo,
            pr
        );
    } else {
        falcon::ci::pr_comment::post_comment_auto(&comment)?;
        println!(
            "  {} Posted analysis to PR (auto-detected)",
            "✓".green().bold()
        );
    }

    falcon::ci::pr_comment::write_github_step_summary(&report, &path)?;
    Ok(())
}

pub(crate) fn handle_webhook(path: PathBuf, url: String, event: String) -> Result<()> {
    if !matches!(event.as_str(), "analysis" | "score" | "drift") {
        anyhow::bail!("Unknown event '{}'. Use: analysis, score, drift", event);
    }
    let config = FalconConfig::load(&path)?;
    let falcon_inst = Falcon::new(config)?;
    let report = falcon_inst.analyze(&path)?;
    let project_name = project_display_name(&path);
    let project = project_name.as_str();

    match event.as_str() {
        "analysis" => {
            falcon::ci::webhook::send_analysis_webhook(&url, project, &report)?;
            println!("  {} Sent analysis webhook to {}", "✓".green().bold(), url);
        }
        "score" => {
            let score = falcon::ai_score::score::score_from_report(&report)?;
            falcon::ci::webhook::send_score_webhook(&url, project, &score, None)?;
            println!(
                "  {} Sent score webhook ({}/100) to {}",
                "✓".green().bold(),
                score.overall,
                url
            );
        }
        "drift" => {
            let drift = falcon::ai_score::drift::detect_drift(&path, None)?;
            falcon::ci::webhook::send_drift_webhook(&url, project, &drift)?;
            println!(
                "  {} Sent drift webhook ({:.0}% adherence) to {}",
                "✓".green().bold(),
                drift.drift_score,
                url
            );
        }
        other => {
            eprintln!("Unknown event '{}'. Use: analysis, score, drift", other);
            process::exit(1);
        }
    }
    Ok(())
}

pub(crate) fn handle_benchmark_db(
    path: PathBuf,
    tool: Option<String>,
    summary: bool,
) -> Result<()> {
    if summary {
        let db = falcon::ai_score::benchmark_db::load_benchmark_db(&path)?;
        let mut stats = falcon::ai_score::benchmark_db::compute_tool_stats(&db);
        if let Some(tool_name) = &tool {
            stats.retain(|s| s.tool.eq_ignore_ascii_case(tool_name));
            if stats.is_empty() && !db.entries.is_empty() {
                println!("  No benchmarks recorded for tool '{tool_name}'.");
                return Ok(());
            }
        }
        falcon::ai_score::benchmark_db::print_benchmark_summary(&stats);
    } else if let Some(tool_name) = tool {
        let project = falcon::ai_score::benchmark_db::project_name(&path);
        let entry = falcon::ai_score::benchmark_db::record_benchmark(&path, &project, &tool_name)?;
        println!(
            "  {} Recorded benchmark: {} (tool: {}) — score {}/100",
            "✓".green().bold(),
            entry.project_name,
            entry.ai_tool,
            entry.score
        );
    } else {
        eprintln!("Use --tool <name> to record, or --summary to view benchmarks");
        process::exit(1);
    }
    Ok(())
}

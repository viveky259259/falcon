//! Export, migration, benchmark, compare, history and update handlers.

use super::*;

/// Name a project after its directory, resolving `.` and other relative
/// paths so the name is the real folder name rather than a placeholder.
pub(crate) fn project_display_name(path: &Path) -> String {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    resolved
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or("project")
        .to_string()
}

/// Write `content` to `out`, or print it when no output file was given.
pub(crate) fn write_or_print(content: &str, out: Option<&Path>, what: &str) -> Result<()> {
    match out {
        Some(out) => {
            std::fs::write(out, content)
                .map_err(|e| anyhow::anyhow!("Cannot write {}: {}", out.display(), e))?;
            println!(
                "  {} {} saved to {}",
                "✓".green().bold(),
                what,
                out.display()
            );
        }
        None => {
            print!("{}", content);
            if !content.ends_with('\n') {
                println!();
            }
        }
    }
    Ok(())
}

pub(crate) fn handle_export(
    path: PathBuf,
    format: ExportFormat,
    output: Option<PathBuf>,
    webhook_url: Option<String>,
) -> Result<()> {
    if webhook_url.is_some() && !matches!(format, ExportFormat::Webhook) {
        anyhow::bail!("--webhook-url is only used with --format webhook");
    }
    let config = FalconConfig::load(&path)?;
    let falcon_inst = Falcon::new(config)?;
    let report = falcon_inst.analyze(&path)?;
    let snapshot = falcon::dashboard::snapshot::AnalysisSnapshot::capture(&report, &path);

    match format {
        ExportFormat::Prometheus => {
            let metrics = falcon::dashboard::exports::export_prometheus(&snapshot);
            write_or_print(&metrics, output.as_deref(), "Prometheus metrics")?;
        }
        ExportFormat::Json => {
            let json = falcon::dashboard::exports::export_json(&snapshot)?;
            write_or_print(&json, output.as_deref(), "JSON export")?;
        }
        ExportFormat::Webhook => {
            let project = project_display_name(&path);
            let payload =
                falcon::dashboard::exports::WebhookPayload::from_snapshot(&snapshot, &project);
            match webhook_url {
                Some(url) => {
                    falcon::dashboard::exports::send_webhook(&url, &payload)?;
                    println!(
                        "  {} Sent webhook payload to {}",
                        "✓".green().bold(),
                        url.bright_blue()
                    );
                    if let Some(out) = output.as_deref() {
                        write_or_print(&payload.to_json()?, Some(out), "Webhook payload")?;
                    }
                }
                None => write_or_print(&payload.to_json()?, output.as_deref(), "Webhook payload")?,
            }
        }
    }
    Ok(())
}

pub(crate) fn handle_migrate_from_dcm(config_path: PathBuf, output: PathBuf) -> Result<()> {
    use falcon::migration::dcm::DcmMigration;
    let result = match falcon::migration::dcm::plan_dcm_migration(&config_path)? {
        DcmMigration::Migrated(result) => result,
        DcmMigration::NoConfig { reason } => {
            println!(
                "  {} No DCM configuration to migrate ({}). Nothing written.",
                "✓".green().bold(),
                reason
            );
            return Ok(());
        }
    };
    falcon::migration::dcm::print_migration_result(&result);

    let output_path = output.join("falcon.yaml");
    std::fs::write(&output_path, &result.falcon_yaml_content)
        .map_err(|e| anyhow::anyhow!("Cannot write {}: {}", output_path.display(), e))?;
    println!(
        "  {} falcon.yaml written to {}",
        "✓".green().bold(),
        output_path.display()
    );
    Ok(())
}

pub(crate) fn handle_feature_gap() -> Result<()> {
    let report = falcon::migration::dcm::feature_gap_report();
    println!("{}", report);
    Ok(())
}

pub(crate) fn handle_benchmark(path: PathBuf) -> Result<()> {
    let result = falcon::benchmark::run_benchmark(&path)?;
    falcon::benchmark::print_benchmark(&result);
    Ok(())
}

pub(crate) fn handle_compare(path: PathBuf) -> Result<()> {
    let result = falcon::benchmark_compare::compare_with_dart_analyze(&path)?;
    falcon::benchmark_compare::print_compare_result(&result);
    Ok(())
}

pub(crate) fn handle_compare_reports(
    path: PathBuf,
    run1: usize,
    run2: usize,
    output: Option<PathBuf>,
) -> Result<()> {
    if !path.is_dir() {
        anyhow::bail!("project path {} is not a directory", path.display());
    }
    let history = falcon::dashboard::snapshot::load_history(&path)?;
    if history.len() < 2 {
        eprintln!(
            "  ❌ {} Need at least 2 analysis runs to compare ({} stored). Run {} first.",
            "error:".bright_red(),
            history.len(),
            "falcon check".bright_blue()
        );
        process::exit(1);
    }

    let idx1 = run_index(run1, history.len() - 2, history.len(), "--run1")?;
    let idx2 = run_index(run2, history.len() - 1, history.len(), "--run2")?;

    let snap1 = &history[idx1];
    let snap2 = &history[idx2];

    let result = falcon::dashboard::compare_reports::compare_snapshots(snap1, snap2);
    falcon::dashboard::compare_reports::print_comparison(&result);

    if let Some(out) = output {
        falcon::dashboard::compare_reports::generate_html_comparison(&result, &out)?;
    }
    Ok(())
}

/// Map a 1-based run number (0 = `default_idx`) to a history index, refusing
/// numbers past the end instead of silently comparing a different run.
pub(crate) fn run_index(run: usize, default_idx: usize, len: usize, flag: &str) -> Result<usize> {
    match run {
        0 => Ok(default_idx),
        n if n <= len => Ok(n - 1),
        n => anyhow::bail!(
            "{} {} is out of range: {} run(s) stored (see `falcon x history`)",
            flag,
            n,
            len
        ),
    }
}

pub(crate) fn handle_compare_branches(
    path: PathBuf,
    base: String,
    branch: String,
    output: Option<PathBuf>,
    config: Option<PathBuf>,
) -> Result<()> {
    let falcon_config = load_command_config(&path, config.as_deref())?;

    let html_out = output.unwrap_or_else(|| path.join("falcon-branch-comparison.html"));

    println!();
    println!(
        "  🦅 {} {}",
        "falcon".bright_blue().bold(),
        "Branch Comparison".bold()
    );
    println!(
        "  🌿 {} {} {}",
        base.bright_cyan(),
        "vs".dimmed(),
        branch.bright_cyan()
    );
    println!();

    match falcon::dashboard::compare_reports::compare_branches(
        &path,
        &base,
        &branch,
        &falcon_config,
        &html_out,
    ) {
        Ok(_) => {}
        Err(e) => {
            eprintln!("  ❌ {} {}", "error:".bright_red(), e);
            process::exit(1);
        }
    }
    Ok(())
}

pub(crate) fn handle_history(path: PathBuf) -> Result<()> {
    falcon::dashboard::compare_reports::list_history(&path)?;
    Ok(())
}

pub(crate) fn handle_update(version: Option<String>, list: bool) -> Result<()> {
    if list {
        falcon::self_update::print_version_info();
        if let Err(e) = falcon::self_update::print_available_versions() {
            eprintln!("  ❌ {} {}", "error:".bright_red(), e);
            process::exit(1);
        }
    } else {
        if let Err(e) = falcon::self_update::run_update(version.as_deref()) {
            eprintln!("  ❌ {} {}", "error:".bright_red(), e);
            process::exit(1);
        }
    }
    Ok(())
}

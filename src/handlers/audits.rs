//! Asset, theme, l10n, deeplink, animation, golden and arch-map audits.

use super::*;

/// Name the report path when an HTML report cannot be written.
pub(crate) fn html_report_error(err: anyhow::Error, path: &std::path::Path) -> anyhow::Error {
    err.context(format!("could not write HTML report to {}", path.display()))
}

pub(crate) fn handle_asset_audit(
    path: PathBuf,
    output: PathBuf,
    size_threshold_kb: u64,
    no_html: bool,
) -> Result<()> {
    eprintln!(
        "  {} Scanning assets in {} …",
        "▸".bright_cyan(),
        path.display()
    );
    let report = falcon::asset_audit::audit_assets_with_threshold(&path, size_threshold_kb)?;
    falcon::asset_audit::print_asset_report(&report);
    if !no_html {
        falcon::asset_audit::write_asset_html_report(&report, &output)
            .map_err(|e| html_report_error(e, &output))?;
        eprintln!(
            "  {} HTML report → {}",
            "✓".green().bold(),
            output.display()
        );
    }
    if report.score < 60 {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_theme_audit(path: PathBuf, output: PathBuf, no_html: bool) -> Result<()> {
    eprintln!(
        "  {} Auditing theme consistency in {} …",
        "▸".bright_cyan(),
        path.display()
    );
    let report = falcon::theme_audit::audit_theme(&path)?;
    falcon::theme_audit::print_theme_report(&report);
    if !no_html {
        falcon::theme_audit::write_theme_html_report(&report, &output)
            .map_err(|e| html_report_error(e, &output))?;
        eprintln!(
            "  {} HTML report → {}",
            "✓".green().bold(),
            output.display()
        );
    }
    if report.score < 60 {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_l10n_coverage(path: PathBuf, output: PathBuf, no_html: bool) -> Result<()> {
    eprintln!(
        "  {} Analysing localization coverage in {} …",
        "▸".bright_cyan(),
        path.display()
    );
    use falcon::l10n_coverage::L10nAudit;
    let (report, format, notes) = match falcon::l10n_coverage::audit_l10n(&path)? {
        L10nAudit::Report {
            report,
            format,
            notes,
        } => (report, format, notes),
        L10nAudit::NothingToCheck => {
            println!(
                "  {} No localization found in {}: no ARB files and no slang or \
                 easy_localization JSON translations. Nothing to check.",
                "✓".green().bold(),
                path.display()
            );
            return Ok(());
        }
        L10nAudit::Unsupported { format, detail } => {
            println!(
                "  {} Detected {} localization, which l10n-coverage can't check yet: {}. \
                 Nothing was checked.",
                "⚠".yellow(),
                format.bright_white(),
                detail
            );
            return Ok(());
        }
    };
    if format != "ARB" {
        println!();
        println!("  {} Format: {}", "▸".bright_cyan(), format.bright_white());
        for note in &notes {
            println!("  {} {}", "ℹ".cyan(), note);
        }
    }
    falcon::l10n_coverage::print_l10n_report(&report);
    if !no_html {
        falcon::l10n_coverage::write_l10n_html_report(&report, &output)
            .map_err(|e| html_report_error(e, &output))?;
        eprintln!(
            "  {} HTML report → {}",
            "✓".green().bold(),
            output.display()
        );
    }
    if report.score < 60 {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_deeplink_validate(
    path: PathBuf,
    output: PathBuf,
    no_html: bool,
) -> Result<()> {
    eprintln!(
        "  {} Validating deep links in {} …",
        "▸".bright_cyan(),
        path.display()
    );
    let report = falcon::deeplink::validate_deeplinks(&path)?;
    falcon::deeplink::print_deeplink_report(&report);
    if !no_html {
        falcon::deeplink::write_deeplink_html_report(&report, &output)
            .map_err(|e| html_report_error(e, &output))?;
        eprintln!(
            "  {} HTML report → {}",
            "✓".green().bold(),
            output.display()
        );
    }
    if report.score < 60 {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_animation_audit(path: PathBuf, output: PathBuf, no_html: bool) -> Result<()> {
    eprintln!(
        "  {} Auditing animations in {} …",
        "▸".bright_cyan(),
        path.display()
    );
    let report = falcon::animation_audit::audit_animations(&path)?;
    falcon::animation_audit::print_animation_report(&report);
    if !no_html {
        falcon::animation_audit::write_animation_html_report(&report, &output)
            .map_err(|e| html_report_error(e, &output))?;
        eprintln!(
            "  {} HTML report → {}",
            "✓".green().bold(),
            output.display()
        );
    }
    if report.score < 60 {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_golden_gen(
    path: PathBuf,
    output_dir: PathBuf,
    dry_run: bool,
    html_output: PathBuf,
    no_html: bool,
) -> Result<()> {
    if dry_run {
        eprintln!(
            "  {} Dry-run: discovering widgets in {} …",
            "▸".bright_cyan(),
            path.display()
        );
    } else {
        eprintln!(
            "  {} Generating golden tests in {} …",
            "▸".bright_cyan(),
            path.display()
        );
    }
    // A relative --output-dir is relative to the project, not the cwd
    // (matches the MCP `generate_tests` tool).
    let output_dir = if output_dir.is_absolute() {
        output_dir
    } else {
        path.join(output_dir)
    };
    let report = falcon::golden_gen::generate_golden_tests(&path, &output_dir, dry_run)?;
    falcon::golden_gen::print_golden_report(&report);
    if !no_html {
        falcon::golden_gen::write_golden_html_report(&report, &html_output)
            .map_err(|e| html_report_error(e, &html_output))?;
        eprintln!(
            "  {} HTML report → {}",
            "✓".green().bold(),
            html_output.display()
        );
    }
    Ok(())
}

pub(crate) fn handle_arch_map(
    path: PathBuf,
    output: PathBuf,
    no_html: bool,
    json: bool,
) -> Result<()> {
    ensure_path_exists(&path)?;
    let config = load_command_config(&path, None)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    let report = falcon::analysis::arch_map::build_arch_map(&path, &exclude);

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        falcon::analysis::arch_map::print_report(&report);
    }

    if !no_html {
        falcon::analysis::arch_map::write_html(&report, &output)?;
        if !json {
            println!(
                "\n{} {}",
                "HTML report:".bright_cyan(),
                output.display().to_string().bright_white()
            );
        }
    }
    Ok(())
}

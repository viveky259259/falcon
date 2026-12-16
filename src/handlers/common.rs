//! Shared helpers used by several command handlers.

use super::*;

pub(crate) fn get_plugin_dir() -> PathBuf {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"));
    match home {
        Ok(dir) => PathBuf::from(dir).join(".falcon").join("plugins"),
        Err(_) => {
            log::warn!("HOME/USERPROFILE not set, using current directory for plugins");
            PathBuf::from(".falcon").join("plugins")
        }
    }
}

pub(crate) fn run_incremental(
    falcon: &Falcon,
    path: &std::path::Path,
    git_ref: &str,
    config: &FalconConfig,
) -> Result<falcon::reporters::AnalysisReport> {
    let git_ref = falcon::git_ref::validate(git_ref)?;
    let output = std::process::Command::new("git")
        .args(["diff", "--name-only", "--end-of-options", git_ref])
        .current_dir(path)
        .output()?;

    if !output.status.success() {
        anyhow::bail!(
            "git diff failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let changed_files: Vec<PathBuf> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.ends_with(".dart"))
        .map(|line| path.join(line))
        .filter_map(|p| p.canonicalize().ok())
        .collect();

    if changed_files.is_empty() {
        eprintln!(
            "{} No Dart files changed since {}",
            "info".bright_blue(),
            git_ref
        );
        return Ok(falcon::reporters::AnalysisReport {
            issues: Vec::new(),
            metrics: Vec::new(),
            file_count: 0,
            project_path: None,
        });
    }

    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    let graph = DependencyGraph::build(path, &exclude);
    let affected = graph.affected_files(&changed_files);
    let affected_vec: Vec<PathBuf> = affected.into_iter().collect();

    eprintln!(
        "{} Incremental: {} changed, {} affected (since {})",
        "info".bright_blue(),
        changed_files.len(),
        affected_vec.len(),
        git_ref,
    );

    let mut cache = AnalysisCache::load(path);
    let report = falcon.analyze_files_with_project_context(path, &affected_vec)?;

    for (file, _) in &report.metrics {
        let file_issues = report.issues.iter().filter(|i| i.file == *file).count();
        let has_errors = report
            .issues
            .iter()
            .any(|i| i.file == *file && i.severity == Severity::Error);
        cache.update_entry(file, file_issues, has_errors);
    }
    let _ = cache.save(path);

    Ok(report)
}

pub(crate) fn should_fail(report: &falcon::reporters::AnalysisReport, level: &FailLevel) -> bool {
    match level {
        FailLevel::Error => report.has_errors(),
        FailLevel::Warning => report.error_count() > 0 || report.warning_count() > 0,
        FailLevel::Info => !report.issues.is_empty(),
    }
}

pub(crate) fn print_smells_summary(
    summary: &falcon::smells::SmellsSummary,
    root: &Path,
    limit: usize,
    format: &OutputFormat,
) -> Result<()> {
    if matches!(format, OutputFormat::Json) {
        let payload = serde_json::json!({
            "dead_code": summary.dead_code.iter().map(issue_to_json).collect::<Vec<_>>(),
            "code_smells": summary.code_smells.iter().map(issue_to_json).collect::<Vec<_>>(),
            "security_smells": summary.security_smells.iter().map(issue_to_json).collect::<Vec<_>>(),
            "other": summary.other.iter().map(issue_to_json).collect::<Vec<_>>(),
            "dead_folders": summary.dead_folders.iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect::<Vec<_>>(),
            "total": summary.total(),
        });
        // Like `check --format json`, JSON goes to stdout.
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    println!();
    println!("  {} Smells", "falcon".bright_cyan().bold());
    println!();
    println!(
        "  {} {}",
        "▸".bright_red(),
        format!("Security Smells ({})", summary.security_smells.len())
            .bright_white()
            .bold()
    );
    print_issue_block(&summary.security_smells, root, limit);

    println!(
        "  {} {}",
        "▸".bright_yellow(),
        format!(
            "Dead Code ({} issues, {} dead folders)",
            summary.dead_code.len(),
            summary.dead_folders.len()
        )
        .bright_white()
        .bold()
    );
    print_issue_block(&summary.dead_code, root, limit);
    if !summary.dead_folders.is_empty() {
        println!("    {} Dead folders:", "└".dimmed());
        for folder in summary.dead_folders.iter().take(limit) {
            let rel = folder.strip_prefix(root).unwrap_or(folder);
            println!("      {}/", rel.display().to_string().bright_yellow());
        }
        if summary.dead_folders.len() > limit {
            println!("      ... and {} more", summary.dead_folders.len() - limit);
        }
        println!();
    }

    println!(
        "  {} {}",
        "▸".bright_blue(),
        format!("Code Smells ({})", summary.code_smells.len())
            .bright_white()
            .bold()
    );
    print_issue_block(&summary.code_smells, root, limit);

    if !summary.other.is_empty() {
        println!(
            "  {} {}",
            "▸".dimmed(),
            format!("Other ({})", summary.other.len()).dimmed()
        );
    }

    println!();
    println!(
        "  {} {} total smells",
        "■".bright_white(),
        summary.total().to_string().bright_white().bold()
    );
    println!();
    Ok(())
}

pub(crate) fn print_issue_block(issues: &[falcon::reporters::Issue], root: &Path, limit: usize) {
    if issues.is_empty() {
        println!("    {} none", "✓".green());
        println!();
        return;
    }
    for issue in issues.iter().take(limit) {
        let rel = issue.file.strip_prefix(root).unwrap_or(&issue.file);
        println!(
            "    {}:{}  [{}] {}",
            rel.display().to_string().bright_white(),
            issue.line,
            issue.rule.dimmed(),
            issue.message
        );
    }
    if issues.len() > limit {
        println!("    ... and {} more", issues.len() - limit);
    }
    println!();
}

pub(crate) fn issue_to_json(issue: &falcon::reporters::Issue) -> serde_json::Value {
    serde_json::json!({
        "rule": issue.rule,
        "message": issue.message,
        "severity": format!("{:?}", issue.severity),
        "file": issue.file.to_string_lossy(),
        "line": issue.line,
        "column": issue.column,
    })
}

/// The report file outside a Flutter project, when `-o` isn't given.
pub(crate) const DEFAULT_REPORT: &str = "falcon-report.html";

/// Where a file-based report goes when `-o` isn't given and `path` is a
/// Flutter project: the project's `.falcon-data/outputs/reports/`.
pub(crate) fn organized_report_path(
    path: &Path,
    format: &OutputFormat,
) -> anyhow::Result<Option<PathBuf>> {
    let ext = match format {
        OutputFormat::Console | OutputFormat::Json => return Ok(None),
        OutputFormat::Html => "html",
        OutputFormat::Sarif => "sarif",
        OutputFormat::Checkstyle => "xml",
        OutputFormat::Codeclimate | OutputFormat::Gitlab | OutputFormat::Sonar => "json",
    };
    let Some(project) = falcon::project_data::project_root(path) else {
        return Ok(None);
    };
    // A project was found: write there or fail, never fall back to the
    // current directory (which could overwrite an unrelated report).
    let file = falcon::project_data::output_path(&project, "reports", "check", ext)
        .map_err(|e| anyhow::anyhow!("could not prepare .falcon-data/outputs/reports: {e}"))?;
    Ok(Some(file))
}

pub(crate) fn get_reporter(format: &OutputFormat, output: &Path) -> Box<dyn Reporter> {
    match format {
        OutputFormat::Console => Box::new(ConsoleReporter),
        OutputFormat::Json => Box::new(JsonReporter),
        OutputFormat::Html => Box::new(HtmlReporter {
            output_path: output.to_path_buf(),
        }),
        OutputFormat::Sarif => Box::new(SarifReporter {
            output_path: Some(output.to_path_buf()),
        }),
        OutputFormat::Codeclimate | OutputFormat::Gitlab => Box::new(CodeClimateReporter {
            output_path: Some(output.to_path_buf()),
        }),
        OutputFormat::Checkstyle => Box::new(CheckstyleReporter {
            output_path: Some(output.to_path_buf()),
        }),
        OutputFormat::Sonar => Box::new(SonarReporter {
            output_path: Some(output.to_path_buf()),
        }),
    }
}

/// Fail early on a missing analysis path; walking it would otherwise report
/// an empty, healthy project.
pub(crate) fn ensure_path_exists(path: &Path) -> Result<()> {
    if !path.exists() {
        anyhow::bail!("Path does not exist: {}", path.display());
    }
    Ok(())
}

/// Commands that read or write project data under `.falcon-data/` need a
/// real project directory: a missing path would otherwise surface as an
/// unrelated OS error (or silently report an empty database), and a file
/// path as "Not a directory".
pub(crate) fn require_project_dir(path: &Path) -> Result<()> {
    if !path.exists() {
        anyhow::bail!("{} does not exist", path.display());
    }
    if !path.is_dir() {
        anyhow::bail!(
            "{} is not a directory; pass the project root",
            path.display()
        );
    }
    Ok(())
}

pub(crate) fn load_command_config(project: &Path, explicit: Option<&Path>) -> Result<FalconConfig> {
    match explicit {
        Some(path) => FalconConfig::load_explicit(path),
        // A single file uses the nearest falcon.yaml above it.
        None => FalconConfig::load(project),
    }
}

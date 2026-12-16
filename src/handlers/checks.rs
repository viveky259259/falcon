//! Static `check-*` command handlers and code-quality checks.

use super::*;

/// Fail with a clear error when a check is pointed at a path that does not
/// exist, instead of silently reporting a clean result.
pub(crate) fn require_existing_path(path: &Path) -> Result<()> {
    if !path.exists() {
        anyhow::bail!("Path does not exist: {}", path.display());
    }
    Ok(())
}

pub(crate) fn handle_check_cycles(path: PathBuf) -> Result<()> {
    require_existing_path(&path)?;
    let config = FalconConfig::load(&path)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    let graph = DependencyGraph::build(&path, &exclude);
    let (issues, cycles) = falcon::resolver::cyclic::detect_cycles(&graph, &path);

    println!(
        "{}",
        falcon::resolver::cyclic::format_cycles(&cycles, &path)
    );

    if !issues.is_empty() {
        // A file can sit on several cycles; count each file once.
        let files: std::collections::HashSet<&PathBuf> = issues.iter().map(|i| &i.file).collect();
        println!(
            "{} {} files involved in cycles",
            "⚠".yellow().bold(),
            files.len()
        );
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_check_unused_params(
    path: PathBuf,
    format: OutputFormat,
    output: PathBuf,
) -> Result<()> {
    require_existing_path(&path)?;
    let config = FalconConfig::load(&path)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    let issues = falcon::resolver::unused_params::detect_unused_params(&path, &exclude);
    get_reporter(&format, &output).try_report_issues(&issues)?;

    if !issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_check_dead_code(
    path: PathBuf,
    format: OutputFormat,
    output: PathBuf,
) -> Result<()> {
    require_existing_path(&path)?;
    let config = FalconConfig::load(&path)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    let issues = falcon::resolver::dead_code::detect_dead_code(&path, &exclude);
    get_reporter(&format, &output).try_report_issues(&issues)?;

    if !issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_check_unused_l10n(
    path: PathBuf,
    format: OutputFormat,
    output: PathBuf,
) -> Result<()> {
    let config = FalconConfig::load(&path)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    let issues = falcon::resolver::unused_l10n::detect_unused_l10n(&path, &exclude);
    get_reporter(&format, &output).try_report_issues(&issues)?;

    if !issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_check_promoted_deps(
    path: PathBuf,
    format: OutputFormat,
    output: PathBuf,
) -> Result<()> {
    let issues = falcon::resolver::cyclic::detect_promoted_deps(&path);
    get_reporter(&format, &output).try_report_issues(&issues)?;

    if !issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_explain(rule: String) -> Result<()> {
    if rule == "list" || rule == "all" {
        falcon::ai::explain::list_all_rules();
    } else if let Some(explanation) = falcon::ai::explain::explain_rule(&rule) {
        falcon::ai::explain::print_explanation(&explanation);
    } else {
        eprintln!(
            "{}: Unknown rule '{}'. Use 'falcon x explain list' to see all rules.",
            "error".red(),
            rule
        );
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_fix(path: PathBuf, preview: bool, config: Option<PathBuf>) -> Result<()> {
    let falcon_config = load_command_config(&path, config.as_deref())?;
    let falcon = Falcon::new(falcon_config)?;
    let report = falcon.analyze(&path)?;

    let fixes = falcon::ai::fix::generate_fixes(&report.issues, &path);

    if preview {
        falcon::ai::fix::preview_fixes(&fixes);
    } else {
        falcon::ai::fix::preview_fixes(&fixes);
        let applied = falcon::ai::fix::apply_fixes(&fixes);
        println!("  {} Applied {} fix(es).", "✓".green().bold(), applied);
    }
    Ok(())
}

pub(crate) fn handle_check_unused_confidence(
    path: PathBuf,
    min_confidence: u8,
    config: Option<PathBuf>,
) -> Result<()> {
    require_existing_path(&path)?;
    let falcon_config = load_command_config(&path, config.as_deref())?;
    let falcon = Falcon::new(falcon_config)?;
    let report = falcon.analyze(&path)?;

    let results = falcon::ai::confidence::score_unused_issues(&report.issues, &path);
    falcon::ai::confidence::print_confidence_results(&results, Some(min_confidence));
    Ok(())
}

pub(crate) fn handle_check_layers(path: PathBuf) -> Result<()> {
    require_existing_path(&path)?;
    let config = FalconConfig::load(&path)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    let layers = falcon::analysis::layer_enforcement::detect_architecture(&path);
    match layers {
        Some(layers) => {
            println!(
                "{} Detected architecture: {} layers",
                "falcon".bright_cyan().bold(),
                layers.len()
            );
            for l in &layers {
                println!(
                    "  {} → can import: [{}]",
                    l.name.bright_white(),
                    if l.allowed_imports.is_empty() {
                        "none".to_string()
                    } else {
                        l.allowed_imports.join(", ")
                    }
                );
            }
            println!();

            let issues =
                falcon::analysis::layer_enforcement::enforce_layers(&path, &layers, &exclude);
            get_reporter(&OutputFormat::Console, &PathBuf::from("")).try_report_issues(&issues)?;

            if !issues.is_empty() {
                process::exit(1);
            }
        }
        None => {
            println!(
                        "{} No recognized architecture pattern detected (domain/, data/, presentation/ or core/, features/).",
                        "info".bright_blue()
                    );
        }
    }
    Ok(())
}

pub(crate) fn handle_check_imports(path: PathBuf) -> Result<()> {
    require_existing_path(&path)?;
    let config = FalconConfig::load(&path)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    let boundary_issues = falcon::analysis::import_rules::check_package_boundaries(&path, &exclude);
    get_reporter(&OutputFormat::Console, &PathBuf::from("")).try_report_issues(&boundary_issues)?;

    if !boundary_issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_cognitive_complexity(path: PathBuf, threshold: u32) -> Result<()> {
    ensure_path_exists(&path)?;
    let config = load_command_config(&path, None)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();
    // Report paths relative to the project, or to the file's folder when a
    // single file is given (stripping the file itself would leave nothing).
    let base = if path.is_file() {
        path.parent().unwrap_or(&path).to_path_buf()
    } else {
        path.clone()
    };

    let mut flagged = 0;
    for entry in walkdir::WalkDir::new(&path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "dart"))
        .filter(|e| {
            let rel = e.path().strip_prefix(&base).unwrap_or(e.path());
            !exclude.iter().any(|p| p.matches_path(rel))
        })
    {
        let source = match std::fs::read_to_string(entry.path()) {
            Ok(s) => s,
            Err(_) => continue,
        };
        let mut parser = match falcon::parser::DartParser::new() {
            Ok(p) => p,
            Err(_) => continue,
        };
        let tree = match parser.parse(&source) {
            Some(t) => t,
            None => continue,
        };

        let results = falcon::analysis::cognitive_complexity::file_cognitive_complexity(
            tree.root_node(),
            &source,
        );

        for (name, complexity, line) in &results {
            if *complexity > threshold {
                let rel = entry.path().strip_prefix(&base).unwrap_or(entry.path());
                println!(
                    "  {} {}:{} {} — cognitive complexity {}",
                    "⚠".yellow(),
                    rel.display(),
                    line,
                    name.bright_white(),
                    complexity.to_string().red().bold()
                );
                flagged += 1;
            }
        }
    }

    if flagged == 0 {
        println!(
            "  {} All functions below cognitive complexity threshold of {}.",
            "✓".green().bold(),
            threshold
        );
    } else {
        println!(
            "\n  {} {} function(s) exceed threshold of {}.",
            "⚠".yellow(),
            flagged,
            threshold
        );
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_check_widgets(path: PathBuf) -> Result<()> {
    require_existing_path(&path)?;
    let config = FalconConfig::load(&path)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    let mut all_issues = Vec::new();
    for entry in walkdir::WalkDir::new(&path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "dart"))
        .filter(|e| {
            let rel = e.path().strip_prefix(&path).unwrap_or(e.path());
            !exclude.iter().any(|p| p.matches_path(rel))
        })
    {
        let source = match std::fs::read_to_string(entry.path()) {
            Ok(s) => s,
            Err(_) => continue,
        };
        let mut parser = match falcon::parser::DartParser::new() {
            Ok(p) => p,
            Err(_) => continue,
        };
        let tree = match parser.parse(&source) {
            Some(t) => t,
            None => continue,
        };

        let issues = falcon::analysis::widget_rebuild::detect_widget_issues(
            tree.root_node(),
            &source,
            entry.path(),
        );
        all_issues.extend(issues);
    }

    get_reporter(&OutputFormat::Console, &PathBuf::from("")).try_report_issues(&all_issues)?;
    if !all_issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_check_async(path: PathBuf) -> Result<()> {
    require_existing_path(&path)?;
    let config = FalconConfig::load(&path)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    let mut all_issues = Vec::new();
    for entry in walkdir::WalkDir::new(&path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "dart"))
        .filter(|e| {
            let rel = e.path().strip_prefix(&path).unwrap_or(e.path());
            !exclude.iter().any(|p| p.matches_path(rel))
        })
    {
        let source = match std::fs::read_to_string(entry.path()) {
            Ok(s) => s,
            Err(_) => continue,
        };
        let mut parser = match falcon::parser::DartParser::new() {
            Ok(p) => p,
            Err(_) => continue,
        };
        let tree = match parser.parse(&source) {
            Some(t) => t,
            None => continue,
        };

        let issues = falcon::analysis::async_antipatterns::detect_async_antipatterns(
            tree.root_node(),
            &source,
            entry.path(),
        );
        all_issues.extend(issues);
    }

    get_reporter(&OutputFormat::Console, &PathBuf::from("")).try_report_issues(&all_issues)?;
    if !all_issues.is_empty() {
        process::exit(1);
    }
    Ok(())
}

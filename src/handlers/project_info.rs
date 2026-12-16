//! Dependency graph, workspace, docs and config validation handlers.

use super::*;

pub(crate) fn handle_dep_graph(path: PathBuf, file: Option<PathBuf>) -> Result<()> {
    ensure_path_exists(&path)?;
    let config = load_command_config(&path, None)?;
    let exclude: Vec<glob::Pattern> = config
        .exclude
        .iter()
        .filter_map(|p| glob::Pattern::new(p).ok())
        .collect();

    // The graph keys are canonical paths; match them for lookups and for
    // printing project-relative names.
    let path = path.canonicalize()?;
    let graph = DependencyGraph::build(&path, &exclude);

    if let Some(target) = file {
        let joined = if target.is_absolute() {
            target.clone()
        } else {
            path.join(&target)
        };
        let abs = joined.canonicalize().unwrap_or(joined);
        if !graph.imports.contains_key(&abs) {
            anyhow::bail!(
                "{} is not a Dart file in the dependency graph of {}",
                target.display(),
                path.display()
            );
        }

        println!(
            "{} Dependencies for: {}",
            "→".bright_cyan(),
            target.display()
        );

        if let Some(imports) = graph.imports.get(&abs) {
            println!("\n  {} ({}):", "Imports".bright_green(), imports.len());
            for imp in imports {
                let rel = imp.strip_prefix(&path).unwrap_or(imp);
                println!("    {}", rel.display());
            }
        }

        if let Some(deps) = graph.dependents.get(&abs) {
            println!("\n  {} ({}):", "Depended on by".bright_yellow(), deps.len());
            for dep in deps {
                let rel = dep.strip_prefix(&path).unwrap_or(dep);
                println!("    {}", rel.display());
            }
        }

        let affected = graph.affected_files(&[abs]);
        println!(
            "\n  {} {} file(s) would need re-analysis if changed",
            "Impact:".bright_red(),
            affected.len()
        );
    } else {
        println!(
            "{} Dependency graph: {} files tracked\n",
            "falcon".bright_cyan().bold(),
            graph.imports.len()
        );

        let mut stats: Vec<(usize, &PathBuf)> = graph
            .dependents
            .iter()
            .map(|(file, deps)| (deps.len(), file))
            .collect();
        stats.sort_by_key(|e| std::cmp::Reverse(e.0));

        println!(
            "  {} (by number of dependents):",
            "Most depended-on files".bright_green()
        );
        for (count, file) in stats.iter().take(20) {
            let rel = file.strip_prefix(&path).unwrap_or(file);
            println!("    {:>4} ← {}", count, rel.display());
        }
    }
    Ok(())
}

pub(crate) fn handle_workspace(path: PathBuf) -> Result<()> {
    let report = falcon::workspace::analyze_workspace(&path)?;
    if report.failed_packages > 0 {
        anyhow::bail!(
            "{} workspace package(s) could not be analyzed",
            report.failed_packages
        );
    }
    if report.total_errors > 0 {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_docs(output: PathBuf) -> Result<()> {
    falcon::docs::generate_rule_docs(&output)?;
    Ok(())
}

pub(crate) fn handle_validate(path: PathBuf) -> Result<()> {
    let errors = falcon::config::validator::validate_config(&path);
    falcon::config::validator::print_validation_results(&errors);
    if errors.iter().any(|e| {
        matches!(
            e.severity,
            falcon::config::validator::ConfigErrorSeverity::Error
        )
    }) {
        process::exit(1);
    }
    Ok(())
}

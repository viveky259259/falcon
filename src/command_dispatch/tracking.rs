use super::*;

pub(super) fn handle_command(command: Commands) -> Result<()> {
    match command {
        Commands::Trends(TrendsArgs { path, last }) => {
            require_project_dir(&path)?;
            handle_trends(path, last)?
        }
        Commands::RuleImpact(RuleImpactArgs { path }) => {
            require_project_dir(&path)?;
            handle_rule_impact(path)?
        }
        Commands::Benchmark(BenchmarkArgs { path }) => {
            require_project_dir(&path)?;
            handle_benchmark(path)?
        }
        Commands::History(HistoryArgs { path }) => {
            require_project_dir(&path)?;
            handle_history(path)?
        }
        Commands::PerfTrack(PerfTrackArgs {
            path,
            history,
            last,
        }) => {
            require_project_dir(&path)?;
            handle_perf_track(path, history, last)?
        }
        Commands::BenchmarkDb(BenchmarkDbArgs {
            path,
            tool,
            summary,
        }) => {
            require_project_dir(&path)?;
            handle_benchmark_db(path, tool, summary)?
        }
        Commands::FixTrack(FixTrackArgs {
            path,
            rule,
            outcome,
            file,
            report,
        }) => {
            require_project_dir(&path)?;
            handle_fix_track(path, rule, outcome, file, report)?
        }
        Commands::ScoreTrack(ScoreTrackArgs {
            path,
            history,
            last,
        }) => {
            require_project_dir(&path)?;
            handle_score_track(path, history, last)?
        }
        Commands::Fix(FixArgs {
            path,
            preview,
            config,
        }) => handle_fix(path, preview, config)?,
        _ => unreachable!("tracking command routed to the wrong handler"),
    }

    Ok(())
}

/// The tracking commands read and write `<project>/.falcon-data/`, so they
/// need an existing project directory. Without this check a typo'd path
/// reported "no history yet" with exit 0, and the recording commands created
/// the misspelled directory.
fn require_project_dir(path: &Path) -> Result<()> {
    if !path.exists() {
        anyhow::bail!("Path does not exist: {}", path.display());
    }
    if !path.is_dir() {
        anyhow::bail!(
            "Expected a project directory, got a file: {}",
            path.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::require_project_dir;

    #[test]
    fn require_project_dir_rejects_missing_and_file_paths() {
        let dir = tempfile::tempdir().unwrap();
        assert!(require_project_dir(dir.path()).is_ok());

        let missing = dir.path().join("nope");
        let err = require_project_dir(&missing).unwrap_err().to_string();
        assert!(err.contains("does not exist"), "{err}");
        assert!(!missing.exists());

        let file = dir.path().join("main.dart");
        std::fs::write(&file, "void main() {}").unwrap();
        let err = require_project_dir(&file).unwrap_err().to_string();
        assert!(err.contains("project directory"), "{err}");
    }
}

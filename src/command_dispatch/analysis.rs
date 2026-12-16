use super::*;

pub(super) fn handle_command(command: Commands) -> Result<()> {
    match command {
        Commands::Analyze(AnalyzeArgs {
            path,
            format,
            output,
            config,
            since,
            baseline,
            update_baseline,
            semantic,
            no_defer_to_analyzer,
            fail_on,
            preset,
            no_graph,
            graph_output,
            exclude_public_api,
        }) => handle_analyze(
            path,
            format,
            output,
            config,
            since,
            baseline,
            update_baseline,
            semantic,
            no_defer_to_analyzer,
            fail_on,
            preset,
            no_graph,
            graph_output,
            exclude_public_api,
        )?,
        Commands::Graph(GraphArgs {
            path,
            output,
            config,
        }) => {
            let engine = Falcon::new(load_command_config(&path, config.as_deref())?)?;
            let graph = engine.generate_project_graph(&path)?;
            if let Some(output) = output {
                graph.write_to(&output)?;
            } else {
                use std::io::Write;
                // Stdout is line-buffered; pretty JSON would flush on every line.
                let mut stdout = std::io::BufWriter::new(std::io::stdout().lock());
                serde_json::to_writer_pretty(&mut stdout, &graph)?;
                writeln!(stdout)?;
                stdout.flush()?;
            }
        }
        Commands::Smells(SmellsArgs {
            path,
            format,
            output,
            config,
            limit,
        }) => handle_smells(path, format, output, config, limit)?,
        Commands::Metrics(MetricsArgs {
            path,
            format,
            output,
            config,
        }) => handle_metrics(path, format, output, config)?,
        Commands::CognitiveComplexity(CognitiveComplexityArgs { path, threshold }) => {
            handle_cognitive_complexity(path, threshold)?
        }
        Commands::CodebaseIntel(CodebaseIntelArgs { path }) => handle_codebase_intel(path)?,
        Commands::DepGraph(DepGraphArgs { path, file }) => handle_dep_graph(path, file)?,
        Commands::ArchMap(ArchMapArgs {
            path,
            output,
            no_html,
            json,
        }) => handle_arch_map(path, output, no_html, json)?,
        Commands::AiScore(AiScoreArgs {
            path,
            badge,
            json,
            format,
        }) => handle_ai_score(
            path,
            badge,
            json || matches!(format, Some(ScoreFormat::Json)),
        )?,
        _ => unreachable!("analysis command routed to the wrong handler"),
    }

    Ok(())
}

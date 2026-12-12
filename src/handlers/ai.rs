//! AI score/report, provenance, agents, skills, baseline and `ai` handlers.

use super::*;

pub(crate) fn handle_ai_score(path: PathBuf, badge: bool, json: bool) -> Result<()> {
    let score = falcon::ai_score::score::calculate_ai_score(&path)?;
    if json {
        let mut value = serde_json::to_value(&score)?;
        if badge {
            // Keep stdout a single JSON document: the badge becomes a field.
            value["badge"] = falcon::ai_score::score::generate_badge(&score).into();
        }
        let doc = falcon::reporters::json::versioned("score", value);
        println!("{}", serde_json::to_string_pretty(&doc)?);
        return Ok(());
    }
    falcon::ai_score::score::print_ai_score(&score);
    if badge {
        println!("{}", falcon::ai_score::score::generate_badge(&score));
    }
    Ok(())
}

pub(crate) fn handle_ai_report(
    path: PathBuf,
    format: DocFormat,
    output: Option<PathBuf>,
) -> Result<()> {
    if output.is_some() && matches!(format, DocFormat::Console) {
        anyhow::bail!("--output writes markdown; add --format markdown");
    }
    let report = falcon::ai_score::report::generate_ai_report(&path)?;
    match format {
        DocFormat::Console => falcon::ai_score::report::print_ai_report(&report),
        DocFormat::Markdown => {
            let md = falcon::ai_score::report::generate_markdown_report(&report);
            match output {
                Some(out) => {
                    std::fs::write(&out, &md)
                        .map_err(|e| anyhow::anyhow!("Failed to write {}: {}", out.display(), e))?;
                    println!(
                        "  {} AI report written to {}",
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

pub(crate) fn handle_provenance(path: PathBuf, verbose: bool) -> Result<()> {
    require_path(&path)?;
    let (files, excluded) = falcon::ai_score::provenance::project_dart_files(&path);
    let results = falcon::ai_score::provenance::analyze_files(&files);
    let summary = falcon::ai_score::provenance::summarize_provenance(&results);
    falcon::ai_score::provenance::print_provenance_summary(&summary);
    falcon::ai_score::provenance::print_excluded_note(excluded);

    if verbose {
        let ai_files: Vec<_> = results
            .iter()
            .filter(|r| r.origin == falcon::ai_score::provenance::CodeOrigin::LikelyAiGenerated)
            .collect();
        if ai_files.is_empty() {
            println!("  No files with AI-generation signals.");
            println!();
        } else {
            println!("  Files with AI-generation signals:");
            for f in &ai_files {
                let file = std::path::Path::new(&f.file);
                // A single-file PATH strips to an empty string; show its name.
                let rel = match file.strip_prefix(&path) {
                    Ok(rel) if !rel.as_os_str().is_empty() => rel,
                    _ => file.file_name().map(Path::new).unwrap_or(file),
                };
                println!(
                    "    {} {} ({:.0}% confidence)",
                    "→".bright_yellow(),
                    rel.display(),
                    f.confidence * 100.0
                );
                for signal in &f.signals {
                    println!("      · {}", signal);
                }
            }
            println!();
        }
    }
    Ok(())
}

pub(crate) fn handle_conventions(path: PathBuf, json: bool) -> Result<()> {
    let report = falcon::ai_score::convention::detect_conventions(&path)?;
    if json {
        let j = serde_json::to_string_pretty(&report)?;
        println!("{}", j);
    } else {
        falcon::ai_score::convention::print_convention_report(&report);
    }
    Ok(())
}

pub(crate) fn handle_agents(action: AgentsAction) -> Result<()> {
    match action {
        AgentsAction::Init { path, force } => {
            let report = falcon::agents::run_init(&path, force)?;
            println!();
            println!("  {} Agents", "falcon".bright_cyan().bold());
            println!();
            if let Some(root) = &report.root_written {
                println!("    {} {}", "✓".green(), root.display());
            }
            for f in &report.feature_files {
                println!("    {} {}", "✓".green(), f.display());
            }
            for s in &report.skipped {
                println!(
                    "    {} {} (already exists — pass --force to overwrite)",
                    "·".dimmed(),
                    s.display()
                );
            }
            println!();
            println!(
                "  {} root: {}, features: {}, skipped: {}",
                "■".bright_white(),
                if report.root_written.is_some() { 1 } else { 0 },
                report.feature_files.len(),
                report.skipped.len()
            );
            println!();
        }
        AgentsAction::Skills { action } => handle_skills(action)?,
    }
    Ok(())
}

pub(crate) fn handle_skills(action: cli_args::SkillsAction) -> Result<()> {
    use falcon::agents::skills::{self, Agent};
    match action {
        cli_args::SkillsAction::List => {
            for skill in skills::SKILLS {
                println!("{}\n  {}\n", skill.name.bold(), skill.description());
            }
        }
        cli_args::SkillsAction::Install { path, agent, force } => {
            let agents = Agent::parse_list(&agent).ok_or_else(|| {
                anyhow::anyhow!("unknown --agent '{agent}': use claude, codex or all")
            })?;
            let report = skills::install(&path, &agents, force)?;
            for f in &report.written {
                println!("  {} {}", "✓".green(), f.display());
            }
            for f in &report.unchanged {
                println!("  {} {} (up to date)", "·".dimmed(), f.display());
            }
            for f in &report.skipped {
                println!(
                    "  {} {} (differs — kept; pass --force to replace)",
                    "!".yellow(),
                    f.display()
                );
            }
            println!(
                "\n  written: {}, up to date: {}, kept: {}",
                report.written.len(),
                report.unchanged.len(),
                report.skipped.len()
            );
        }
    }
    Ok(())
}

pub(crate) fn handle_baseline(action: BaselineAction) -> Result<()> {
    match action {
        BaselineAction::Create { path, config } => {
            require_project_dir(&path)?;
            let falcon_config = load_command_config(&path, config.as_deref())?;
            let falcon = Falcon::new(falcon_config)?;
            let report = falcon.analyze(&path)?;

            let baseline_path = Baseline::create(&report.issues, &path)?;
            println!(
                "{} Baseline created with {} issues at {}",
                "✓".green().bold(),
                report.issues.len(),
                baseline_path.display()
            );
        }
    }
    Ok(())
}

pub(crate) fn handle_ai(action: AiAction) -> Result<()> {
    match action {
        AiAction::Setup { path } => {
            falcon::ai::config::generate_ai_setup(&path)?;
            println!(
                "{} AI configuration added to falcon.yaml",
                "✓".green().bold()
            );
            println!("  Edit falcon.yaml to set your provider and API key.");
            println!("  Supported providers: openai, anthropic, gemini, local (Ollama), embedded (in-process SLM)");
        }
        AiAction::Status { path } => {
            require_path(&path)?;
            let config = FalconConfig::load(&path)?;
            let ai = &config.ai;
            println!();
            println!(
                "  {} AI Configuration Status",
                "falcon".bright_cyan().bold()
            );
            println!();
            println!(
                "  Enabled:   {}",
                if ai.enabled {
                    "yes".green()
                } else {
                    "no".red()
                }
            );
            println!("  Provider:  {:?}", ai.provider);
            println!("  Model:     {}", ai.effective_model());
            println!(
                "  API Key:   {}",
                if ai.resolve_api_key().is_some() {
                    "configured".green()
                } else {
                    "not set".yellow()
                }
            );
            println!(
                "  Available: {}",
                if ai.is_available() {
                    "yes".green()
                } else {
                    "no".red()
                }
            );
            println!();
            println!("  Feature Toggles:");
            println!(
                "    Confidence scoring:      {}",
                if ai.features.confidence_scoring {
                    "on"
                } else {
                    "off"
                }
            );
            println!(
                "    Smart fixes:             {}",
                if ai.features.smart_fixes { "on" } else { "off" }
            );
            println!(
                "    Explanations:            {}",
                if ai.features.explanations {
                    "on"
                } else {
                    "off"
                }
            );
            println!(
                "    False positive reduction: {}",
                if ai.features.false_positive_reduction {
                    "on"
                } else {
                    "off"
                }
            );
            if let Some(ref e) = ai.embedded {
                println!();
                println!("  Embedded model:");
                println!("    Model id:   {}", e.model_id);
                println!("    Model file: {}", e.model_file);
                println!("    Max issues: {}", e.max_issues);
                #[cfg(feature = "ai-local")]
                println!("    Engine:     compiled in (ai-local)");
                #[cfg(not(feature = "ai-local"))]
                println!("    Engine:     NOT compiled (rebuild with --features ai-local)");
            }
            println!();
        }
        AiAction::Triage { path, format } => {
            #[cfg(not(feature = "ai-local"))]
            {
                let _ = (&path, &format);
                if format == "json" {
                    println!(
                        "{}",
                        serde_json::json!({
                            "available": false,
                            "reason": "embedded AI is not compiled in; rebuild with --features ai-local"
                        })
                    );
                } else {
                    println!("{} embedded AI is not compiled in.", "✗".red().bold());
                    println!("  Rebuild with: cargo build --release --features ai-local");
                }
            }
            #[cfg(feature = "ai-local")]
            {
                use falcon::ai::local::engine::LocalEngine;
                use falcon::ai::local::triage::{
                    print_triage_run, triage_issues, triage_run_to_json,
                };

                let falcon_config = FalconConfig::load(&path)?;
                let embedded_cfg = falcon_config.ai.embedded.clone().unwrap_or_default();
                let falcon = Falcon::new(falcon_config)?;
                let report = falcon.analyze(&path)?;

                let mut engine = LocalEngine::load(&embedded_cfg)?;
                let run = triage_issues(&report.issues, &path, &mut engine, &embedded_cfg);

                if format == "json" {
                    println!("{}", triage_run_to_json(&run));
                } else {
                    print_triage_run(&run);
                }
            }
        }
    }
    Ok(())
}

//! Plugin, preset, dashboard and suppression handlers.

use super::*;

pub(crate) fn handle_plugin(action: PluginAction) -> Result<()> {
    match action {
        PluginAction::Create { name, r#type, dir } => {
            let plugin_type = match r#type.as_str() {
                "wasm" => falcon::plugins::manifest::PluginType::Wasm,
                "native" => falcon::plugins::manifest::PluginType::Native,
                "preset" => falcon::plugins::manifest::PluginType::Preset,
                _ => {
                    eprintln!(
                        "Invalid plugin type '{}'. Use: wasm, native, preset",
                        r#type
                    );
                    process::exit(1);
                }
            };
            falcon::plugins::scaffold::create_plugin(&name, &dir, plugin_type)?;
        }
        PluginAction::List => {
            let plugin_dir = get_plugin_dir();
            let plugins = falcon::plugins::scaffold::list_plugins(&plugin_dir)?;
            falcon::plugins::scaffold::print_plugins(&plugins.to_vec());
        }
        PluginAction::Install { path } => {
            let plugin_dir = get_plugin_dir();
            std::fs::create_dir_all(&plugin_dir)?;
            let name = falcon::plugins::scaffold::install_plugin(&path, &plugin_dir)?;
            println!(
                "  {} Installed plugin '{}'",
                "✓".green().bold(),
                name.bright_cyan()
            );
        }
        PluginAction::Search { query } => {
            let results = falcon::plugins::registry::search_registry(&query);
            falcon::plugins::registry::print_search_results(&results, &query);
        }
        PluginAction::Test { path } => {
            let manifest = falcon::plugins::manifest::PluginManifest::load(&path)?;
            println!(
                "  {} Plugin '{}' v{} — manifest valid, {} rule(s) defined",
                "✓".green().bold(),
                manifest.name.bright_cyan(),
                manifest.version,
                manifest.rules.len()
            );

            let rules_path = path.join("rules/rules.yaml");
            if rules_path.exists() {
                let rules = falcon::plugins::wasm_runtime::load_wasm_rules(&rules_path)?;
                println!(
                    "  {} Loaded {} rule definition(s) from rules.yaml",
                    "✓".green().bold(),
                    rules.len()
                );
            }

            let test_path = path.join("test/test_cases.yaml");
            if test_path.exists() {
                println!(
                    "  {} Test cases file found at test/test_cases.yaml",
                    "✓".green().bold()
                );
            }
        }
    }
    Ok(())
}

pub(crate) fn handle_preset(action: PresetAction) -> Result<()> {
    match action {
        PresetAction::List => {
            let presets = falcon::plugins::presets::list_presets();
            falcon::plugins::presets::print_presets(&presets);
        }
        PresetAction::Show { name } => match falcon::plugins::presets::get_preset(&name) {
            Some(preset) => falcon::plugins::presets::print_preset_detail(&preset),
            None => {
                eprintln!("Unknown preset '{}'. Use: falcon x preset list", name);
                process::exit(1);
            }
        },
        PresetAction::Apply { name, path } => match falcon::plugins::presets::get_preset(&name) {
            Some(preset) => {
                require_project_dir(&path)?;
                falcon::plugins::presets::apply_preset(&preset, &path)?
            }
            None => {
                eprintln!("Unknown preset '{}'. Use: falcon x preset list", name);
                process::exit(1);
            }
        },
    }
    Ok(())
}

pub(crate) fn handle_dashboard(action: DashboardAction) -> Result<()> {
    match action {
        DashboardAction::Snapshot { path } => {
            let config = FalconConfig::load(&path)?;
            let falcon = Falcon::new(config)?;
            let report = falcon.analyze(&path)?;
            let snapshot = falcon::dashboard::snapshot::AnalysisSnapshot::capture(&report, &path);
            let saved = falcon::dashboard::snapshot::save_snapshot(&path, &snapshot)?;
            println!(
                "  {} Snapshot saved — health {:.0}/100, {} issues, {} files",
                "✓".green().bold(),
                snapshot.health_score,
                snapshot.issues.total,
                snapshot.file_count,
            );
            println!("    → {}", saved.display());
        }
        DashboardAction::Serve { path, port } => {
            falcon::dashboard::server::start_dashboard(&path, port)?;
        }
        DashboardAction::History { path, last } => {
            if !path.is_dir() {
                anyhow::bail!("project path {} is not a directory", path.display());
            }
            let history = falcon::dashboard::snapshot::load_history(&path)?;
            if history.is_empty() {
                println!("  No snapshots yet. Run: falcon x dashboard snapshot");
            } else {
                println!();
                println!(
                    "  {} Analysis History ({} total, showing last {})",
                    "falcon".bright_cyan().bold(),
                    history.len(),
                    last.min(history.len()),
                );
                println!();
                for snap in history.iter().rev().take(last) {
                    let commit = snap.commit_hash.as_deref().unwrap_or("—");
                    println!(
                        "  {} │ {} │ health {:.0} │ {} issues │ {} files",
                        snap.timestamp,
                        commit.bright_blue(),
                        snap.health_score,
                        snap.issues.total,
                        snap.file_count,
                    );
                }
                println!();
            }
        }
    }
    Ok(())
}

pub(crate) fn handle_suppress(action: SuppressAction) -> Result<()> {
    match action {
        SuppressAction::Add {
            rule,
            file,
            line,
            reason,
            category,
            path,
        } => {
            let cat = match category.as_str() {
                "false-positive" | "fp" => {
                    falcon::stability::suppression::SuppressionCategory::FalsePositive
                }
                "wont-fix" | "wf" => falcon::stability::suppression::SuppressionCategory::WontFix,
                "acknowledged" | "ack" => {
                    falcon::stability::suppression::SuppressionCategory::Acknowledged
                }
                "deferred" | "defer" => {
                    falcon::stability::suppression::SuppressionCategory::Deferred
                }
                _ => {
                    eprintln!("Unknown category '{}'. Use: false-positive, wont-fix, acknowledged, deferred", category);
                    process::exit(1);
                }
            };
            require_project_dir(&path)?;
            if !falcon::rules::all_rule_names().iter().any(|r| r == &rule) {
                eprintln!(
                    "{}: '{}' is not a Falcon lint rule; recording it anyway (see `falcon x explain list`)",
                    "warning".yellow(),
                    rule
                );
            }
            if !path.join(&file).exists() {
                eprintln!(
                    "{}: {} does not exist under {}; recording it anyway",
                    "warning".yellow(),
                    file,
                    path.display()
                );
            }
            falcon::stability::suppression::add_suppression(
                &path,
                &falcon::stability::suppression::SuppressionRequest {
                    rule: &rule,
                    file: &file,
                    line: line.map(|l| l as usize),
                    reason: &reason,
                    category: cat,
                },
            )?;
            println!(
                "  {} Suppression recorded for '{}' in {}",
                "✓".green().bold(),
                rule,
                file
            );
            println!(
                "    Tracked for `falcon x self-tune`; it does not hide the finding. Use `// ignore: {}` or a baseline for that.",
                rule
            );
        }
        SuppressAction::Stats { path } => {
            require_project_dir(&path)?;
            let db = falcon::stability::suppression::load_suppressions(&path)?;
            let stats = falcon::stability::suppression::suppression_stats(&db);
            falcon::stability::suppression::print_suppression_stats(&stats);
        }
        SuppressAction::List { path } => {
            require_project_dir(&path)?;
            let db = falcon::stability::suppression::load_suppressions(&path)?;
            falcon::stability::suppression::print_suppression_list(&db);
        }
    }
    Ok(())
}

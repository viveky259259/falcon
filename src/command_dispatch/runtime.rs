use super::*;

pub(super) fn handle_command(command: Commands) -> Result<()> {
    match command {
        Commands::QrCheck(QrCheckArgs {
            video,
            manifest,
            output_dir,
            timeout,
            ffmpeg,
            swiftc,
        }) => {
            let config = falcon::runtime::qr_check::QrCheckConfig {
                video,
                manifest,
                output_dir,
                timeout: std::time::Duration::from_secs(timeout),
                ffmpeg,
                swiftc,
            };
            let report = tokio::runtime::Runtime::new()?
                .block_on(falcon::runtime::qr_check::check(config))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            if report.status != "passed" {
                anyhow::bail!("QR fixture verification {}", report.status);
            }
        }
        Commands::Verify(VerifyArgs {
            physical_camera,
            path,
            target,
            device,
            timeout,
            output_dir,
            flutter,
        }) => {
            let config = falcon::runtime::verify::VerifyConfig {
                project: path,
                physical_camera,
                target,
                device,
                timeout: std::time::Duration::from_secs(timeout),
                output_dir,
                flutter,
            };
            let report = tokio::runtime::Runtime::new()?
                .block_on(falcon::runtime::verify::verify(config))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            if report.status != "passed" {
                anyhow::bail!("Native verification {}", report.status);
            }
        }
        Commands::Watch(WatchArgs { path, config }) => handle_watch(path, config)?,
        Commands::Run(RunArgs {
            path,
            output_dir,
            device,
            flavor,
            notify,
            webhook,
        }) => handle_run(path, output_dir, device, flavor, notify, webhook)?,
        Commands::Flutter(FlutterArgs { args }) => handle_flutter(args)?,
        Commands::Fvm(FvmArgs { args }) => handle_fvm(args)?,
        Commands::Agents(AgentsArgs { action }) => handle_agents(action)?,
        Commands::RuntimeCheck(RuntimeCheckArgs {
            path,
            attach,
            duration,
            output,
            memory_warn_mb,
            frame_warn_ms,
            no_html,
        }) => handle_runtime_check(
            path,
            attach,
            duration,
            output,
            memory_warn_mb,
            frame_warn_ms,
            no_html,
        )?,
        Commands::Live(LiveArgs {
            path,
            attach,
            duration,
            interval,
            json,
        }) => handle_live(path, attach, duration, interval, json)?,
        Commands::Devtools(DevtoolsArgs { action }) => handle_devtools(action)?,
        Commands::Screenshot(ScreenshotArgs {
            path,
            attach,
            out,
            device,
            window,
            source,
            json,
        }) => handle_screenshot(path, attach, out, device, window, source, json)?,
        Commands::Journey(JourneyArgs {
            path,
            attach,
            device,
            duration,
            interval,
            output_dir,
            no_html,
            json,
        }) => handle_journey(
            path, attach, device, duration, interval, output_dir, no_html, json,
        )?,
        Commands::Flow(FlowArgs { action }) => super::flow::handle_command(action)?,
        Commands::Trace(TraceArgs {
            path,
            attach,
            duration,
            jank_ms,
            json,
        }) => handle_trace(path, attach, duration, jank_ms, json)?,
        Commands::Workspace(WorkspaceArgs { path }) => handle_workspace(path)?,
        Commands::Manage(ManageArgs { action }) => handle_manage(action)?,
        Commands::Mcp => handle_mcp()?,
        Commands::Session(SessionArgs { action }) => handle_session(action)?,
        Commands::Outputs(OutputsArgs { action }) => handle_outputs(action)?,
        Commands::Api(ApiArgs {
            host,
            port,
            allow_remote,
            root,
        }) => handle_api(host, port, allow_remote, root)?,
        Commands::Mock(MockArgs {
            action:
                MockAction::Serve {
                    rules,
                    host,
                    port,
                    allow_remote,
                    upstream,
                    attach,
                },
        }) => falcon::mock_api::cli::serve(falcon::mock_api::cli::ServeOptions {
            rules,
            host,
            port,
            allow_remote,
            upstream,
            attach,
        })?,
        _ => unreachable!("runtime command routed to the wrong handler"),
    }

    Ok(())
}

fn handle_outputs(action: OutputsAction) -> Result<()> {
    use falcon::project_data;
    let root = |path: &std::path::Path| {
        project_data::project_root(path)
            .ok_or_else(|| anyhow::anyhow!("{} is not inside a Flutter project", path.display()))
    };
    match action {
        OutputsAction::List { path, kind, json } => {
            let project = root(&path)?;
            let records = project_data::list_outputs(&project, kind.as_deref());
            if json {
                println!("{}", serde_json::to_string_pretty(&records)?);
            } else if records.is_empty() {
                println!("No outputs kept for {}", project.display());
            } else {
                for r in &records {
                    println!("{:12} {:16} {}", r.kind, r.tool, r.path);
                }
            }
        }
        OutputsAction::Prune { path, keep } => {
            let project = root(&path)?;
            let mut failed = 0;
            for (kind, _) in project_data::OUTPUT_KINDS {
                let pruned = project_data::prune_kind(&project, kind, keep);
                if pruned.removed > 0 {
                    println!("{kind}: removed {}", pruned.removed);
                }
                for (file, why) in &pruned.failed {
                    eprintln!("{kind}: could not remove {}: {why}", file.display());
                }
                failed += pruned.failed.len();
            }
            if failed > 0 {
                anyhow::bail!("{failed} output(s) could not be removed");
            }
        }
    }
    Ok(())
}

fn handle_session(action: SessionAction) -> Result<()> {
    use falcon::session_log::{self, report, Session};
    match action {
        SessionAction::List { path, json } => {
            let sessions: Vec<Session> = session_log::list_sessions(&path)
                .iter()
                .filter_map(|dir| Session::load(dir).ok())
                .collect();
            if json {
                let rows: Vec<_> = sessions
                    .iter()
                    .map(|s| serde_json::json!({"dir": s.dir, "meta": s.meta, "calls": s.events.len()}))
                    .collect();
                println!("{}", serde_json::to_string_pretty(&rows)?);
            } else if sessions.is_empty() {
                println!(
                    "No sessions in {}",
                    path.join(session_log::SESSIONS_DIR).display()
                );
            } else {
                for s in &sessions {
                    let tools: std::collections::BTreeSet<&str> =
                        s.events.iter().map(|e| e.tool.as_str()).collect();
                    println!(
                        "{}  {} calls, {} tools  {}",
                        s.meta.id.bold(),
                        s.events.len(),
                        tools.len(),
                        s.dir.display().to_string().dimmed()
                    );
                }
            }
        }
        SessionAction::Report {
            target,
            out,
            embed,
            json,
        } => {
            let session = Session::load(&session_log::resolve_session_dir(&target)?)?;
            if json {
                let options = report::ReportOptions {
                    embed_images: embed,
                    ..Default::default()
                };
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report::report_data(&session, &options)?)?
                );
            } else {
                let path = report::write_report(&session, out.as_deref(), embed)?;
                println!(
                    "{} {} ({} calls)",
                    "Session report:".green().bold(),
                    path.display(),
                    session.events.len()
                );
            }
        }
        SessionAction::Serve { path, port } => {
            let listener = session_log::server::bind(port)?;
            let url = session_log::server::base_url(&listener)?;
            let count = session_log::list_sessions(&path).len();
            println!(
                "{} {url}  ({count} sessions in {})",
                "Falcon sessions:".green().bold(),
                path.display()
            );
            println!(
                "Open the Falcon tab in Flutter DevTools, or {url}/ in a browser. Ctrl-C to stop."
            );
            session_log::server::serve(listener, vec![path.join(session_log::SESSIONS_DIR)], None);
        }
    }
    Ok(())
}

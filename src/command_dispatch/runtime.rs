use super::*;

pub(super) fn handle_command(command: Commands) -> Result<()> {
    match command {
        Commands::QrCheck {
            video,
            manifest,
            output_dir,
            timeout,
            ffmpeg,
            swiftc,
        } => {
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
        Commands::Verify {
            physical_camera,
            path,
            target,
            device,
            timeout,
            output_dir,
            flutter,
        } => {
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
        Commands::Watch { path, config } => handle_watch(path, config)?,
        Commands::Run {
            path,
            output_dir,
            device,
            flavor,
            notify,
            webhook,
        } => handle_run(path, output_dir, device, flavor, notify, webhook)?,
        Commands::Flutter { args } => handle_flutter(args)?,
        Commands::Fvm { args } => handle_fvm(args)?,
        Commands::Agents { action } => handle_agents(action)?,
        Commands::RuntimeCheck {
            path,
            attach,
            duration,
            output,
            memory_warn_mb,
            frame_warn_ms,
            no_html,
        } => handle_runtime_check(
            path,
            attach,
            duration,
            output,
            memory_warn_mb,
            frame_warn_ms,
            no_html,
        )?,
        Commands::Live {
            path,
            attach,
            duration,
            interval,
            json,
        } => handle_live(path, attach, duration, interval, json)?,
        Commands::Devtools { action } => handle_devtools(action)?,
        Commands::Screenshot {
            path,
            attach,
            out,
            device,
            window,
            source,
            json,
        } => handle_screenshot(path, attach, out, device, window, source, json)?,
        Commands::Journey {
            path,
            attach,
            device,
            duration,
            interval,
            output_dir,
            no_html,
            json,
        } => handle_journey(
            path, attach, device, duration, interval, output_dir, no_html, json,
        )?,
        Commands::Flow { action } => super::flow::handle_command(action)?,
        Commands::Trace {
            path,
            attach,
            duration,
            jank_ms,
            json,
        } => handle_trace(path, attach, duration, jank_ms, json)?,
        Commands::Workspace { path } => handle_workspace(path)?,
        Commands::Manage { action } => handle_manage(action)?,
        Commands::Mcp => handle_mcp()?,
        Commands::Report { action } => handle_report(action)?,
        Commands::Api {
            host,
            port,
            allow_remote,
            root,
        } => handle_api(host, port, allow_remote, root)?,
        Commands::Mock {
            action:
                MockAction::Serve {
                    rules,
                    host,
                    port,
                    allow_remote,
                    upstream,
                    attach,
                },
        } => falcon::mock_api::cli::serve(falcon::mock_api::cli::ServeOptions {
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

fn handle_report(action: ReportAction) -> Result<()> {
    let ReportAction::Session {
        path,
        log,
        output,
        title,
        no_score,
        json,
    } = action;
    let summary = falcon::mcp::report_tool::generate_from_log(
        &path,
        log.as_deref(),
        output,
        !no_score,
        title,
    )?;
    if json {
        println!("{}", serde_json::to_string_pretty(&summary)?);
    } else {
        println!(
            "  {} Session report: {} ({} steps, {} failed)",
            "✓".green().bold(),
            summary["report_path"].as_str().unwrap_or("?"),
            summary["steps"],
            summary["failed"],
        );
    }
    Ok(())
}

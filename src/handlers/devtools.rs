//! Journey, trace, devtools and screenshot command handlers.

use super::*;

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_journey(
    path: PathBuf,
    attach: Option<String>,
    device: Option<String>,
    duration: u64,
    interval: u64,
    output_dir: PathBuf,
    no_html: bool,
    json: bool,
) -> Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
        &path,
        attach.as_deref(),
    ))?;
    let config = falcon::runtime::journey::JourneyConfig {
        project_path: path,
        device,
        duration: std::time::Duration::from_secs(duration),
        interval: std::time::Duration::from_secs(interval),
        output_dir,
        write_html: !no_html,
    };
    let report = rt.block_on(falcon::runtime::journey::record_journey(
        &client, &vm_uri, &config,
    ))?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        falcon::runtime::journey::print_journey_report(&report);
    }
    Ok(())
}

pub(crate) fn handle_trace(
    path: PathBuf,
    attach: Option<String>,
    duration: u64,
    jank_ms: f64,
    json: bool,
) -> Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
        &path,
        attach.as_deref(),
    ))?;
    let report = rt.block_on(falcon::runtime::tools::collect_trace_report(
        &client,
        &vm_uri,
        std::time::Duration::from_secs(duration),
        jank_ms,
    ))?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        falcon::runtime::tools::print_trace_report(&report);
    }
    Ok(())
}

pub(crate) fn handle_devtools(action: DevtoolsAction) -> Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    match action {
        DevtoolsAction::Memory { path, attach, json } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_memory_report(
                &client, &vm_uri,
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_memory_report(&report);
            }
        }
        DevtoolsAction::Network {
            path,
            attach,
            duration,
            json,
        } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_network_report(
                &client,
                &vm_uri,
                std::time::Duration::from_secs(duration),
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_network_report(&report);
            }
        }
        DevtoolsAction::Performance {
            path,
            attach,
            duration,
            json,
        } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_performance_report(
                &client,
                &vm_uri,
                std::time::Duration::from_secs(duration),
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_performance_report(&report);
            }
        }
        DevtoolsAction::Profiler {
            path,
            attach,
            duration,
            json,
        } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_profiler_report(
                &client,
                &vm_uri,
                std::time::Duration::from_secs(duration),
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_profiler_report(&report);
            }
        }
        DevtoolsAction::Debugger {
            path,
            attach,
            action,
            json,
        } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let action = action.map(|action| match action {
                DebuggerActionArg::Pause => falcon::runtime::tools::DebuggerAction::Pause,
                DebuggerActionArg::Resume => falcon::runtime::tools::DebuggerAction::Resume,
                DebuggerActionArg::StepOver => falcon::runtime::tools::DebuggerAction::StepOver,
                DebuggerActionArg::StepIn => falcon::runtime::tools::DebuggerAction::StepIn,
                DebuggerActionArg::StepOut => falcon::runtime::tools::DebuggerAction::StepOut,
            });
            let report = rt.block_on(falcon::runtime::tools::collect_debugger_report(
                &client, &vm_uri, action,
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_debugger_report(&report);
            }
        }
        DevtoolsAction::Logging {
            path,
            attach,
            duration,
            json,
        } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_logging_report(
                &client,
                &vm_uri,
                std::time::Duration::from_secs(duration),
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_logging_report(&report);
            }
        }
        DevtoolsAction::Rebuilds {
            path,
            attach,
            duration,
            json,
        } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_rebuilds_report(
                &client,
                &vm_uri,
                std::time::Duration::from_secs(duration),
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_rebuilds_report(&report);
            }
        }
        DevtoolsAction::Inspector { path, attach, json } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_inspector_report(
                &client, &vm_uri,
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_inspector_report(&report);
            }
        }
        DevtoolsAction::Reload { path, attach, json } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_reload_report(
                &client,
                &vm_uri,
                falcon::runtime::tools::ReloadMode::HotReload,
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_reload_report(&report);
            }
            if !report.success {
                process::exit(1);
            }
        }
        DevtoolsAction::Restart { path, attach, json } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_reload_report(
                &client,
                &vm_uri,
                falcon::runtime::tools::ReloadMode::HotRestart,
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_reload_report(&report);
            }
            if !report.success {
                process::exit(1);
            }
        }
        DevtoolsAction::TreeDiff {
            path,
            attach,
            settle,
            json,
        } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_tree_diff(
                &client,
                &vm_uri,
                std::time::Duration::from_secs(settle),
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_tree_diff(&report);
            }
        }
        DevtoolsAction::RouteLog {
            path,
            attach,
            duration,
            json,
        } => {
            let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
                &path,
                attach.as_deref(),
            ))?;
            let report = rt.block_on(falcon::runtime::tools::collect_route_log(
                &client,
                &vm_uri,
                std::time::Duration::from_secs(duration),
            ))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::runtime::tools::print_route_log(&report);
            }
        }
    }
    Ok(())
}

pub(crate) fn handle_screenshot(
    path: PathBuf,
    attach: Option<String>,
    out: PathBuf,
    device: Option<String>,
    window: bool,
    source: falcon::runtime::combined_capture::CaptureSource,
    json: bool,
) -> Result<()> {
    use falcon::runtime::combined_capture::{self as combined, CaptureSource};
    if window {
        falcon::runtime::screenshot::capture_current_app(&path, &out)?;
        println!("Saved window screenshot: {}", out.display());
        return Ok(());
    }
    if source != CaptureSource::Flutter {
        let (runner, tools) = (
            falcon::runtime::native::SystemRunner,
            falcon::runtime::native::Tools::detect(),
        );
        let report = if source == CaptureSource::Native {
            combined::capture_native(device.as_deref(), &path, &out, &runner, &tools)
        } else {
            let flutter =
                |file: &std::path::Path| -> std::result::Result<combined::FlutterShot, String> {
                    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
                    rt.block_on(async {
                        let (vm_uri, client) =
                            falcon::runtime::tools::connect_client(&path, attach.as_deref())
                                .await?;
                        falcon::runtime::tools::collect_screenshot(
                            &client,
                            &vm_uri,
                            file,
                            &path,
                            device.as_deref(),
                        )
                        .await
                    })
                    .map(combined::FlutterShot::from)
                    .map_err(|e| format!("{e:#}"))
                };
            combined::capture_auto(device.as_deref(), &path, &out, flutter, &runner, &tools)
        }
        .map_err(anyhow::Error::msg)?;
        if json {
            println!("{}", serde_json::to_string_pretty(&report)?);
        } else {
            println!(
                "Saved {} screenshot ({}): {}",
                report.returned, report.method, report.output_path
            );
            if let Some(overlay) = report.native_overlay {
                println!(
                    "Native overlay: {} ({:.0}% of the screen differs)",
                    if overlay.detected { "detected" } else { "none" },
                    overlay.covered_fraction * 100.0
                );
            }
            if let Some(note) = &report.note {
                println!("{note}");
            }
        }
        return Ok(());
    }

    let rt = tokio::runtime::Runtime::new()?;
    let (vm_uri, client) = rt.block_on(falcon::runtime::tools::connect_client(
        &path,
        attach.as_deref(),
    ))?;
    let report = rt.block_on(falcon::runtime::tools::collect_screenshot(
        &client,
        &vm_uri,
        &out,
        &path,
        device.as_deref(),
    ))?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        falcon::runtime::tools::print_screenshot_report(&report);
    }
    Ok(())
}

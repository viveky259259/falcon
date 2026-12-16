//! Project setup, run/watch and runtime command handlers.

use super::*;

pub(crate) fn handle_init(path: PathBuf) -> Result<()> {
    require_project_dir(&path)?;
    falcon::init_config(&path)?;
    println!("Created falcon.yaml in {}", path.display());
    Ok(())
}

pub(crate) fn handle_watch(path: PathBuf, config: Option<PathBuf>) -> Result<()> {
    let falcon_config = load_command_config(&path, config.as_deref())?;
    falcon::incremental::watcher::watch(&path, falcon_config)?;
    Ok(())
}

pub(crate) fn handle_run(
    path: PathBuf,
    output_dir: PathBuf,
    device: Option<String>,
    flavor: Option<String>,
    notify: bool,
    webhook: Option<String>,
) -> Result<()> {
    // Resolve output_dir relative to path when it is the default "."
    let resolved_output = if output_dir.as_os_str() == "." {
        path.clone()
    } else {
        output_dir
    };

    let mut config = falcon::flutter_run::FlutterRunConfig::new(path);
    config.output_dir = resolved_output;
    config.device = device;
    config.flavor = flavor;
    config.notify = notify;
    config.webhook = webhook;

    let report = falcon::flutter_run::run_flutter_app(&config)?;

    if report.has_errors() {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_flutter(args: Vec<String>) -> Result<()> {
    let status = std::process::Command::new(falcon::program::flutter())
        .args(&args)
        .status()
        .map_err(|e| {
            anyhow::anyhow!("failed to invoke `flutter`: {e}. Is the Flutter SDK on your PATH?")
        })?;
    process::exit(status.code().unwrap_or(1));
}

pub(crate) fn handle_fvm(args: Vec<String>) -> Result<()> {
    let status = std::process::Command::new(falcon::program::resolve("fvm"))
                .args(&args)
                .status()
                .map_err(|e| anyhow::anyhow!("failed to invoke `fvm`: {e}. Install FVM (https://fvm.app) or ensure it is on your PATH."))?;
    process::exit(status.code().unwrap_or(1));
}

pub(crate) fn handle_runtime_check(
    path: PathBuf,
    attach: Option<String>,
    duration: u64,
    output: PathBuf,
    memory_warn_mb: f64,
    frame_warn_ms: f64,
    no_html: bool,
) -> Result<()> {
    let config = falcon::runtime::RuntimeCheckConfig {
        project_path: path.clone(),
        duration: std::time::Duration::from_secs(duration),
        attach_uri: attach,
        html_output: if no_html { None } else { Some(output.clone()) },
        thresholds: falcon::runtime::RuntimeThresholds {
            memory_warn_mb,
            frame_warn_ms,
            ..Default::default()
        },
    };

    let rt = tokio::runtime::Runtime::new()?;
    let report = rt.block_on(falcon::runtime::run_runtime_check(&config))?;

    // Console output.
    falcon::runtime::print_console_report(&report);

    // HTML output.
    if !no_html {
        falcon::runtime::write_html_report(&report, &output)?;
        eprintln!(
            "  {} HTML report written to {}",
            "✓".green().bold(),
            output.display().to_string().bright_white()
        );
    }

    if report.error_count() > 0 {
        process::exit(1);
    }
    Ok(())
}

pub(crate) fn handle_live(
    path: PathBuf,
    attach: Option<String>,
    duration: u64,
    interval: u64,
    json: bool,
) -> Result<()> {
    let config = falcon::runtime::live::LiveConfig {
        project_path: path,
        attach_uri: attach,
        duration: std::time::Duration::from_secs(duration),
        interval: std::time::Duration::from_secs(interval.max(1)),
        json,
        ..Default::default()
    };

    let rt = tokio::runtime::Runtime::new()?;
    let report = rt.block_on(falcon::runtime::live::run_live_session(&config))?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    }

    if report
        .issues
        .iter()
        .any(|issue| issue.severity == falcon::runtime::live::LiveIssueSeverity::Error)
    {
        process::exit(1);
    }
    Ok(())
}

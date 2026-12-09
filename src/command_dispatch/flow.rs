//! `falcon flow run`: run a flow file against a running app.
//!
//! Exit codes: 0 when every step passed, 1 when a step failed, 2 when the
//! flow could not be run at all (bad file, undefined variable, no app).

use super::*;
use falcon::runtime::flow::{self, junit, FlowResult, FlowTarget, RunOptions, StepStatus};

const EXIT_STEP_FAILED: i32 = 1;
const EXIT_USAGE: i32 = 2;

pub(super) fn handle_command(action: FlowAction) -> Result<()> {
    let code = match run_flow_file(action) {
        Ok(true) => 0,
        Ok(false) => EXIT_STEP_FAILED,
        Err(e) => {
            eprintln!("{}: {:#}", "error".red(), e);
            EXIT_USAGE
        }
    };
    if code != 0 {
        process::exit(code);
    }
    Ok(())
}

/// Run the flow; `Ok(passed)` once it ran, `Err` when it could not run.
fn run_flow_file(action: FlowAction) -> Result<bool> {
    let FlowAction::Run {
        file,
        attach,
        project,
        device,
        vars,
        output_dir,
        junit: junit_path,
        continue_on_failure,
        no_failure_screenshots,
        json,
    } = action;
    let parsed = flow::load(&file)?;
    let overrides = flow::parse_var_overrides(&vars)?;
    let resolved = flow::prepare_vars(&parsed, &overrides)?;
    let Some(uri) = attach.filter(|u| !u.trim().is_empty()) else {
        anyhow::bail!(
            "No app to run against: start it with `flutter run` and pass the VM Service URI it prints as --attach <uri>"
        );
    };
    let opts = RunOptions {
        continue_on_failure,
        screenshot_dir: output_dir,
        screenshot_on_failure: !no_failure_screenshots,
    };
    let target = FlowTarget {
        uri,
        project,
        device,
    };
    let rt = tokio::runtime::Runtime::new()?;
    let result = rt.block_on(flow::run_on_target(&parsed, &resolved, target, &opts))?;
    if let Some(path) = junit_path {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, junit::render(std::slice::from_ref(&result)))
            .map_err(|e| anyhow::anyhow!("Cannot write {}: {e}", path.display()))?;
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        print_result(&result);
    }
    Ok(result.passed)
}

fn print_result(result: &FlowResult) {
    println!(
        "\n  {} {} ({} steps)\n",
        "Flow".bold(),
        result.flow.bright_white(),
        result.summary.total
    );
    for step in &result.steps {
        let (mark, time) = match step.status {
            StepStatus::Passed => ("✓".green().bold(), format_ms(step.duration_ms)),
            StepStatus::Failed => ("✗".red().bold(), format_ms(step.duration_ms)),
            StepStatus::Skipped => ("-".dimmed(), "skipped".to_string()),
        };
        println!(
            "  {} {:02} {}  {}",
            mark,
            step.index,
            step.name,
            time.dimmed()
        );
        if let Some(error) = &step.error {
            for line in error.lines() {
                println!("       {}", line.red());
            }
        }
        for m in &step.near_matches {
            println!(
                "       near match: {} {:?} ({})",
                m["type"].as_str().unwrap_or("?"),
                m["label"].as_str().unwrap_or(""),
                m["similarity"]
            );
        }
        if let Some(shot) = &step.screenshot {
            println!("       screenshot: {}", shot.dimmed());
        }
    }
    let s = &result.summary;
    let verdict = if result.passed {
        "PASSED".green().bold()
    } else {
        "FAILED".red().bold()
    };
    println!(
        "\n  {}  {} passed, {} failed, {} skipped in {}\n",
        verdict,
        s.passed,
        s.failed,
        s.skipped,
        format_ms(result.duration_ms)
    );
}

fn format_ms(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else {
        format!("{:.1}s", ms as f64 / 1000.0)
    }
}

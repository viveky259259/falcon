//! Running `dart analyze` with a timeout.

use super::*;

/// Run `dart analyze --format=json` in `project_root` and parse results.
///
/// Returns `Ok(None)` if `dart` is not on PATH or there is no
/// `.dart_tool/package_config.json` — the bridge is best-effort, never
/// required.
pub fn run_dart_analyze(project_root: &Path) -> Result<Option<Vec<AnalyzerDiagnostic>>> {
    let timeout = configured_analyzer_timeout();

    // 1. Is dart on PATH?
    let mut probe = Command::new(crate::program::dart());
    probe.arg("--version");
    match command_output_with_timeout(&mut probe, timeout) {
        Ok(Some(out)) if out.status.success() => {}
        Ok(None) => {
            warn_skipped("`dart --version`", timeout);
            return Ok(None);
        }
        _ => {
            log::debug!("analyzer_bridge: `dart` not available, skipping");
            return Ok(None);
        }
    }

    // 2. Is this a resolved Dart/Flutter project?
    if !crate::paths::has_package_config(project_root) {
        log::debug!(
            "analyzer_bridge: {} missing, skipping",
            project_root
                .join(".dart_tool")
                .join("package_config.json")
                .display()
        );
        return Ok(None);
    }

    // 3. Run analyzer. `dart analyze` exits non-zero on findings; that's
    // fine — we care about stdout, not the exit code.
    let mut analyze = Command::new(crate::program::dart());
    analyze
        .arg("analyze")
        .arg("--format=json")
        .current_dir(project_root);
    let Some(output) = command_output_with_timeout(&mut analyze, timeout)
        .context("failed to invoke `dart analyze`")?
    else {
        warn_skipped("`dart analyze`", timeout);
        return Ok(None);
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut diags = parse_dart_analyze_json(&stdout)?;
    normalize_diagnostic_paths(project_root, &mut diags);

    // `dart analyze` exits non-zero when it finds diagnostics — that is
    // normal.  However, if the command failed *and* produced no parseable
    // diagnostics, it likely crashed or the `--format=json` flag is
    // unsupported.  Surface stderr so callers see the bridge failure rather
    // than silently treating it as "no findings" (which would disable deferral
    // without any indication that the bridge is broken).
    if !output.status.success() && diags.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.trim().is_empty() {
            return Err(anyhow::anyhow!(
                "dart analyze failed (exit {:?}): {}",
                output.status.code(),
                stderr.trim()
            ));
        }
    }

    Ok(Some(diags))
}

/// Say on stderr that the analyzer was skipped: without its results Falcon
/// defers nothing, and a silent skip looks like a working bridge.
pub(super) fn warn_skipped(what: &str, timeout: Duration) {
    eprintln!(
        "warning: {what} took longer than {:.1}s, so Falcon ran without the Dart analyzer. \
         Set {ANALYZER_TIMEOUT_ENV} (milliseconds) to wait longer.",
        timeout.as_secs_f64()
    );
}

pub(super) fn configured_analyzer_timeout() -> Duration {
    std::env::var(ANALYZER_TIMEOUT_ENV)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|millis| *millis > 0)
        .map(Duration::from_millis)
        .unwrap_or(DEFAULT_DART_ANALYZE_TIMEOUT)
}

pub(super) fn command_output_with_timeout(
    command: &mut Command,
    timeout: Duration,
) -> Result<Option<Output>> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let stdout = child.stdout.take().expect("stdout was configured as piped");
    let stderr = child.stderr.take().expect("stderr was configured as piped");
    let stdout_reader = read_pipe(stdout);
    let stderr_reader = read_pipe(stderr);

    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let stdout = join_reader(stdout_reader)?;
            let stderr = join_reader(stderr_reader)?;
            return Ok(Some(Output {
                status,
                stdout,
                stderr,
            }));
        }

        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            drop(stdout_reader);
            drop(stderr_reader);
            return Ok(None);
        }

        thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn read_pipe<R: Read + Send + 'static>(
    mut pipe: R,
) -> thread::JoinHandle<std::io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}

pub(super) fn join_reader(handle: thread::JoinHandle<std::io::Result<Vec<u8>>>) -> Result<Vec<u8>> {
    handle
        .join()
        .map_err(|_| anyhow::anyhow!("analyzer subprocess reader panicked"))?
        .context("failed to read analyzer subprocess output")
}

//! Line streaming, error-block detection and `error_N.md` rendering.

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
// Line streaming + error detection
// ─────────────────────────────────────────────────────────────────────────────

/// Patterns that mark the beginning of a Flutter error block.
pub(super) const ERROR_TRIGGERS: &[&str] = &[
    "══╡ EXCEPTION CAUGHT",
    "Error: ",
    "error: ",
    "Unhandled Exception:",
    "Exception:",
    "FlutterError(",
    "══╡ EXCEPTION",
    "EXCEPTION CAUGHT",
    "The following ", // "The following assertion was thrown…"
    "dart:core",      // stack frame prefixes in build errors
    "Failed to compile",
    "Compiler message:",
    "[ERROR]",
    "BUILD FAILED",
];

/// Sentinel that marks the end of a Flutter exception block.
pub(super) const ERROR_END_MARKERS: &[&str] = &[
    "═══════════════════════════════════",
    "════════════════════════",
    "Reloaded",
    "Restarted",
    "Hot reload",
];

pub(super) fn is_error_start(line: &str) -> bool {
    let trimmed = line.trim();
    ERROR_TRIGGERS.iter().any(|t| trimmed.contains(t))
}

pub(super) fn is_short_exception(line: &str) -> bool {
    line.contains("Another exception was thrown:")
}

pub(super) fn is_block_header(line: &str) -> bool {
    line.contains("══╡ EXCEPTION CAUGHT")
}

pub(super) fn is_error_end(line: &str) -> bool {
    let trimmed = line.trim();
    ERROR_END_MARKERS.iter().any(|m| trimmed.contains(m)) || trimmed.starts_with("════")
}

/// Read lines from `reader`, echo them to stderr, accumulate error blocks, and
/// write an `error_N.md` for each one.
///
/// When `monitor` is `Some`, each line is also scanned for a Dart VM Service
/// URI announcement and the monitor is notified so it can begin sampling.
pub(super) fn stream_lines<R: BufRead>(
    reader: R,
    errors: &Arc<Mutex<Vec<FlutterError>>>,
    output_dir: &Path,
    _source: &str,
    monitor: Option<&monitor::MonitorHandle>,
) {
    let mut in_error = false;
    let mut current_block: Vec<String> = Vec::new();

    for raw in reader.lines() {
        let line = match raw {
            Ok(l) => l,
            Err(_) => break,
        };

        // Mirror all output to the terminal
        eprintln!("{}", line);

        // Forward a VM service URI to the live monitor (no-op after first hit).
        if let Some(m) = monitor {
            if let Some(uri) = monitor::parse_vm_service_uri(&line) {
                m.notify_vm_uri(uri);
            }
        }

        // After the first error, Flutter reports repeats as a single line:
        // "Another exception was thrown: …". It has no closing bar, so write
        // it out on its own instead of waiting for one.
        if is_short_exception(&line) {
            if in_error && !current_block.is_empty() {
                flush_error_block(&current_block, errors, output_dir);
            }
            flush_error_block(std::slice::from_ref(&line), errors, output_dir);
            current_block.clear();
            in_error = false;
            continue;
        }
        // A new exception header closes whatever block is still open.
        if in_error && is_block_header(&line) && !current_block.is_empty() {
            flush_error_block(&current_block, errors, output_dir);
            current_block.clear();
            in_error = false;
        }

        if !in_error && is_error_start(&line) {
            in_error = true;
            current_block.clear();
            current_block.push(line.clone());
        } else if in_error {
            if is_error_end(&line) && !current_block.is_empty() {
                // Flush the accumulated block
                flush_error_block(&current_block, errors, output_dir);
                current_block.clear();
                in_error = false;
            } else {
                current_block.push(line.clone());
            }
        }
    }

    // Flush any unterminated block at EOF
    if in_error && !current_block.is_empty() {
        flush_error_block(&current_block, errors, output_dir);
    }
}

/// Persist `block` as a new `error_N.md` and append it to `errors`.
pub(super) fn flush_error_block(
    block: &[String],
    errors: &Arc<Mutex<Vec<FlutterError>>>,
    output_dir: &Path,
) {
    let mut guard = errors.lock().unwrap();
    let number = guard.len() + 1;

    let title = block
        .iter()
        .find(|l| !l.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| format!("Error #{}", number));

    let md_path = output_dir.join(format!("error_{}.md", number));

    let content = render_error_md(number, &title, block);

    if let Err(e) = std::fs::write(&md_path, &content) {
        eprintln!(
            "  {} Could not write {}: {}",
            "!".yellow(),
            md_path.display(),
            e
        );
    } else {
        eprintln!(
            "  {} Error written → {}",
            "✎".bright_yellow().bold(),
            md_path.display().to_string().bright_white()
        );
    }

    guard.push(FlutterError {
        number,
        title: title.trim().to_string(),
        body: block.to_vec(),
        md_path,
    });
}

// ─────────────────────────────────────────────────────────────────────────────
// Markdown rendering
// ─────────────────────────────────────────────────────────────────────────────

pub(super) fn render_error_md(number: usize, title: &str, body: &[String]) -> String {
    let mut md = String::new();

    md.push_str(&format!("# Error #{}\n\n", number));
    md.push_str(&format!("> **{}**\n\n", title.trim().replace('`', "'")));
    md.push_str("## Output\n\n");
    md.push_str("```\n");
    for line in body {
        md.push_str(line);
        md.push('\n');
    }
    md.push_str("```\n\n");
    md.push_str(&format!(
        "---\n*Captured by [Falcon](https://github.com/falcon-lint/falcon) at {}*\n",
        chrono_now()
    ));

    md
}

/// Returns a simple ISO-8601 timestamp without pulling in the `chrono` crate.
pub(super) fn chrono_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Format as "YYYY-MM-DD HH:MM:SS UTC" via manual arithmetic
    let s = secs;
    let mins = s / 60;
    let hours = mins / 60;
    let days_total = hours / 24;
    let sec = s % 60;
    let min = mins % 60;
    let hour = hours % 24;
    // Approximate date (good enough for a log timestamp)
    let days_since_epoch = days_total;
    let year = 1970 + days_since_epoch / 365;
    let day_of_year = days_since_epoch % 365;
    let month = day_of_year / 30 + 1;
    let day = day_of_year % 30 + 1;
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        year,
        month.min(12),
        day.min(31),
        hour,
        min,
        sec
    )
}

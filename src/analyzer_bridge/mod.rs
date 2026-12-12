//! Analyzer bridge — co-pilot mode skeleton.
//!
//! Lets Falcon ingest `dart analyze --format=json` output and defer to it on
//! same-line collisions. The Dart analyzer is the source of truth for things
//! like `unused_import`, `invalid_assignment`, etc.; Falcon's role in
//! co-pilot mode is to add AI-specific checks on top, not to duplicate
//! analyzer diagnostics.
//!
mod classify;
mod parse;
mod run;

pub use classify::*;
pub use parse::*;
pub use run::*;

use anyhow::{Context, Result};
use serde::Deserialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// A cold `dart analyze` (analysis server start-up included) takes about 12s
/// for a new app on a GitHub Windows runner, so 10s skipped it every time.
const DEFAULT_DART_ANALYZE_TIMEOUT: Duration = Duration::from_secs(30);
const ANALYZER_TIMEOUT_ENV: &str = "FALCON_ANALYZER_TIMEOUT_MS";

/// One diagnostic reported by `dart analyze --format=json`.
#[derive(Debug, Clone)]
pub struct AnalyzerDiagnostic {
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
    pub code: String,     // e.g. "unused_import"
    pub severity: String, // "ERROR" | "WARNING" | "INFO"
    pub message: String,
}

/// A trait Falcon findings already implement (or can be adapted to).
/// Anything with (file, line, rule_id) is enough.
pub trait FalconFindingLike {
    fn file(&self) -> &Path;
    fn line(&self) -> usize;
    fn rule_id(&self) -> &str;
}

impl FalconFindingLike for crate::reporters::Issue {
    fn file(&self) -> &Path {
        &self.file
    }

    fn line(&self) -> usize {
        self.line
    }

    fn rule_id(&self) -> &str {
        &self.rule
    }
}

/// Best-effort canonicalization. Falls back to the original path if the
/// filesystem call fails (e.g. the file doesn't exist on disk yet).
fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Filter Falcon findings, dropping any whose (file, line, rule class) collides
/// with an analyzer diagnostic — UNLESS `no_defer` is true.
///
/// Returns `(surviving, suppressed)`. `suppressed` is empty when
/// `no_defer` is true.
pub fn defer_to_analyzer<F: FalconFindingLike + Clone>(
    falcon: &[F],
    analyzer: &[AnalyzerDiagnostic],
    no_defer: bool,
) -> (Vec<F>, Vec<F>) {
    if no_defer {
        return (falcon.to_vec(), Vec::new());
    }

    if analyzer.is_empty() {
        return (falcon.to_vec(), Vec::new());
    }

    // Pre-compute analyzer collision keys.
    let mut keys: std::collections::HashSet<(PathBuf, usize, RuleClass)> =
        std::collections::HashSet::with_capacity(analyzer.len());
    for diag in analyzer {
        keys.insert((
            canonical(&diag.file),
            diag.line,
            analyzer_rule_class(&diag.code),
        ));
    }

    let mut surviving = Vec::with_capacity(falcon.len());
    let mut suppressed = Vec::new();
    for finding in falcon {
        let key = (
            canonical(finding.file()),
            finding.line(),
            falcon_rule_class(finding.rule_id()),
        );
        if keys.contains(&key) {
            suppressed.push(finding.clone());
        } else {
            surviving.push(finding.clone());
        }
    }

    if !suppressed.is_empty() {
        log::info!(
            "analyzer_bridge: deferred {} finding(s) to dart analyze",
            suppressed.len()
        );
    }

    (surviving, suppressed)
}

#[cfg(test)]
mod tests;

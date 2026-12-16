use anyhow::Result;
use colored::Colorize;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimSeverity {
    Error,
    Warning,
    Info,
}

impl AnimSeverity {
    fn score_penalty(&self) -> i32 {
        match self {
            AnimSeverity::Error => -15,
            AnimSeverity::Warning => -8,
            AnimSeverity::Info => -3,
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            AnimSeverity::Error => "ERROR",
            AnimSeverity::Warning => "WARNING",
            AnimSeverity::Info => "INFO",
        }
    }

    fn colored_str(&self) -> String {
        match self {
            AnimSeverity::Error => "ERROR".red().bold().to_string(),
            AnimSeverity::Warning => "WARNING".yellow().to_string(),
            AnimSeverity::Info => "INFO".cyan().to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnimationIssue {
    pub severity: AnimSeverity,
    pub category: &'static str,
    pub file: PathBuf,
    pub line: usize,
    pub snippet: String,
    pub detail: String,
    pub suggestion: String,
}

#[derive(Debug)]
pub struct AnimationAuditReport {
    pub files_scanned: usize,
    pub total_animation_controllers: usize,
    pub issues: Vec<AnimationIssue>,
    pub score: u32,
}

impl AnimationAuditReport {
    fn calculate_score(issues: &[AnimationIssue]) -> u32 {
        let total_penalty: i32 = issues.iter().map(|i| i.severity.score_penalty()).sum();
        let score = 100 + total_penalty;
        (score.max(0)) as u32
    }
}

/// Audits animation code in Dart files for performance anti-patterns
pub fn audit_animations(path: &Path) -> Result<AnimationAuditReport> {
    crate::paths::require_existing(path)?;
    let mut files_scanned = 0;
    let mut total_animation_controllers = 0;
    let mut all_issues = Vec::new();

    for entry in WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "dart") {
            continue;
        }

        // Skip generated and test files for some checks
        let path_str = crate::paths::slash(path);
        if path_str.contains(".g.dart")
            || path_str.contains(".freezed.dart")
            || path_str.contains("/build/")
            || path_str.contains("/.dart_tool/")
        {
            continue;
        }

        match std::fs::read_to_string(path) {
            Ok(content) => {
                files_scanned += 1;
                let file_issues = analyze_file(path, &content);
                let controller_count = count_animation_controllers(&content);
                total_animation_controllers += controller_count;
                all_issues.extend(file_issues);
            }
            Err(e) => {
                log::warn!("Failed to read {}: {}", path.display(), e);
            }
        }
    }

    let score = AnimationAuditReport::calculate_score(&all_issues);

    Ok(AnimationAuditReport {
        files_scanned,
        total_animation_controllers,
        issues: all_issues,
        score,
    })
}

fn count_animation_controllers(content: &str) -> usize {
    content.matches("AnimationController(").count()
}

mod checks;
mod report;

use checks::*;
pub use report::*;

#[cfg(test)]
mod tests;

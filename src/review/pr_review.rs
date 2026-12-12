use crate::config::FalconConfig;
use crate::parser::DartParser;
use colored::Colorize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

mod checks;

use checks::*;

#[derive(Debug, Clone)]
pub struct ReviewObservation {
    pub category: ObservationCategory,
    pub message: String,
    pub file: PathBuf,
    pub line: usize,
    pub suggestion: Option<String>,
    pub severity: ObservationSeverity,
}

#[derive(Debug, Clone)]
pub enum ObservationCategory {
    PatternConsistency,
    NamingConvention,
    ErrorHandling,
    MissingTest,
    CodeStyle,
    Performance,
}

impl ObservationCategory {
    pub fn label(&self) -> &'static str {
        match self {
            Self::PatternConsistency => "Pattern",
            Self::NamingConvention => "Naming",
            Self::ErrorHandling => "Error Handling",
            Self::MissingTest => "Testing",
            Self::CodeStyle => "Style",
            Self::Performance => "Performance",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ObservationSeverity {
    Critical,
    Suggestion,
    Nitpick,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum ReviewStrictness {
    Quick,
    Standard,
    Thorough,
}

pub struct ReviewReport {
    pub observations: Vec<ReviewObservation>,
    pub files_reviewed: usize,
    pub lines_changed: usize,
}

/// Review changed files since a git ref.
pub fn review_diff(
    root: &Path,
    git_ref: &str,
    _config: &FalconConfig,
    strictness: ReviewStrictness,
) -> anyhow::Result<ReviewReport> {
    let dart_files = changed_dart_files(root, git_ref)?;

    if dart_files.is_empty() {
        return Ok(ReviewReport {
            observations: Vec::new(),
            files_reviewed: 0,
            lines_changed: 0,
        });
    }

    let mut observations = Vec::new();
    let mut total_lines = 0;
    let dart_files_relative: Vec<PathBuf> = dart_files
        .iter()
        .map(|file| relative_to_root(root, file))
        .collect();

    let project_patterns = collect_project_patterns(root, &dart_files_relative);

    for (file, relative_file) in dart_files.iter().zip(dart_files_relative.iter()) {
        let source = match std::fs::read_to_string(file) {
            Ok(s) => s,
            Err(_) => continue,
        };

        total_lines += source.lines().count();

        check_error_handling(file, &source, &mut observations);
        check_naming_consistency(file, &source, &project_patterns, &mut observations);

        match strictness {
            ReviewStrictness::Standard | ReviewStrictness::Thorough => {
                check_pattern_consistency(file, &source, &project_patterns, &mut observations);
            }
            ReviewStrictness::Quick => {}
        }

        if matches!(strictness, ReviewStrictness::Thorough) {
            check_missing_tests(root, relative_file, &source, &mut observations);
        }
    }

    Ok(ReviewReport {
        observations,
        files_reviewed: dart_files.len(),
        lines_changed: total_lines,
    })
}

/// Return existing Dart files changed relative to `base_ref...HEAD`.
pub fn changed_dart_files(root: &Path, base_ref: &str) -> anyhow::Result<Vec<PathBuf>> {
    let base_ref = crate::git_ref::validate(base_ref)?;
    ensure_git_work_tree(root)?;
    let output = std::process::Command::new("git")
        .args([
            "diff",
            "--name-only",
            "--diff-filter=ACMR",
            // Paths relative to `root`, so a package inside a larger repo
            // (a monorepo) resolves its own files.
            "--relative",
            "--end-of-options",
            &format!("{}...HEAD", base_ref),
        ])
        .current_dir(root)
        .output()?;

    if !output.status.success() {
        return Err(git_diff_error(root, &output.stderr));
    }

    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.ends_with(".dart"))
        .map(|line| root.join(line))
        .filter(|path| path.is_file())
        .collect())
}

/// Fail with a short, actionable error when `root` is not inside a git work
/// tree. Outside one, `git diff` falls back to `--no-index` mode and prints its
/// whole usage text, which is useless as an error message.
pub fn ensure_git_work_tree(root: &Path) -> anyhow::Result<()> {
    if !root.is_dir() {
        anyhow::bail!("{} is not a directory", root.display());
    }
    let inside = std::process::Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(root)
        .output()
        .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true")
        .unwrap_or(false);
    if !inside {
        anyhow::bail!(
            "{} is not inside a git repository, so there is no diff to lint. \
             Run `git init` and commit a baseline, or use lint_file / review to lint the folder.",
            root.display()
        );
    }
    Ok(())
}

/// Return Dart file renames relative to `base_ref...HEAD` as current path -> old path.
pub fn renamed_dart_files(
    root: &Path,
    base_ref: &str,
) -> anyhow::Result<HashMap<PathBuf, PathBuf>> {
    let base_ref = crate::git_ref::validate(base_ref)?;
    let output = std::process::Command::new("git")
        .args([
            "diff",
            "--name-status",
            "--diff-filter=R",
            "-M",
            "--relative",
            "--end-of-options",
            &format!("{}...HEAD", base_ref),
        ])
        .current_dir(root)
        .output()?;

    if !output.status.success() {
        return Err(git_diff_error(root, &output.stderr));
    }

    let mut renames = HashMap::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let mut parts = line.split('\t');
        let status = parts.next().unwrap_or_default();
        let old = parts.next().unwrap_or_default();
        let new = parts.next().unwrap_or_default();
        if status.starts_with('R') && old.ends_with(".dart") && new.ends_with(".dart") {
            renames.insert(root.join(new), root.join(old));
        }
    }

    Ok(renames)
}

/// Turn a failed `git diff` into a short error. Outside a repository git
/// falls back to `--no-index` mode and prints its whole usage text.
fn git_diff_error(root: &Path, stderr: &[u8]) -> anyhow::Error {
    let stderr = String::from_utf8_lossy(stderr);
    if stderr.contains("Not a git repository") || stderr.contains("not a git repository") {
        return anyhow::anyhow!("{} is not inside a git repository", root.display());
    }
    anyhow::anyhow!("git diff failed: {}", stderr.trim())
}

fn relative_to_root(root: &Path, file: &Path) -> PathBuf {
    file.strip_prefix(root).unwrap_or(file).to_path_buf()
}

impl ReviewObservation {
    /// Convert a review observation into a report issue named
    /// `review-<category>`, so it renders in every review output format.
    pub fn into_issue(self) -> crate::reporters::Issue {
        let severity = match self.severity {
            ObservationSeverity::Critical => crate::config::Severity::Error,
            ObservationSeverity::Suggestion => crate::config::Severity::Warning,
            ObservationSeverity::Nitpick => crate::config::Severity::Info,
        };
        let category = match self.category {
            ObservationCategory::PatternConsistency => "pattern-consistency",
            ObservationCategory::NamingConvention => "naming-convention",
            ObservationCategory::ErrorHandling => "error-handling",
            ObservationCategory::MissingTest => "missing-test",
            ObservationCategory::CodeStyle => "code-style",
            ObservationCategory::Performance => "performance",
        };
        let message = match self.suggestion {
            Some(suggestion) => format!("{} Suggestion: {}", self.message, suggestion),
            None => self.message,
        };
        crate::reporters::Issue {
            rule: format!("review-{}", category),
            message,
            severity,
            file: self.file,
            line: self.line,
            column: 1,
        }
    }
}

#[cfg(test)]
mod tests;

pub fn print_review(report: &ReviewReport) {
    println!();
    println!(
        "  {} PR Review ({} file(s), ~{} lines)",
        "falcon review".bright_cyan().bold(),
        report.files_reviewed,
        report.lines_changed
    );

    if report.observations.is_empty() {
        println!();
        println!("  {} No issues found — LGTM!", "✓".green().bold());
        println!();
        return;
    }

    let critical: Vec<_> = report
        .observations
        .iter()
        .filter(|o| o.severity == ObservationSeverity::Critical)
        .collect();
    let suggestions: Vec<_> = report
        .observations
        .iter()
        .filter(|o| o.severity == ObservationSeverity::Suggestion)
        .collect();
    let nitpicks: Vec<_> = report
        .observations
        .iter()
        .filter(|o| o.severity == ObservationSeverity::Nitpick)
        .collect();

    println!(
        "  {} critical  {} suggestions  {} nitpicks",
        critical.len().to_string().red().bold(),
        suggestions.len().to_string().yellow(),
        nitpicks.len().to_string().dimmed()
    );
    println!();

    for obs in &report.observations {
        let icon = match obs.severity {
            ObservationSeverity::Critical => "🔴",
            ObservationSeverity::Suggestion => "🟡",
            ObservationSeverity::Nitpick => "⚪",
        };

        let rel = obs.file.file_name().and_then(|f| f.to_str()).unwrap_or("?");

        println!(
            "  {} [{}] {}:{} {}",
            icon,
            obs.category.label(),
            rel,
            obs.line,
            obs.message
        );

        if let Some(ref suggestion) = obs.suggestion {
            println!("     {} {}", "→".bright_green(), suggestion);
        }
    }
    println!();
}

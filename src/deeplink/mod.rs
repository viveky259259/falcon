use anyhow::Result;
use colored::Colorize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeeplinkSeverity {
    Error,
    Warning,
    Info,
}

impl std::fmt::Display for DeeplinkSeverity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeeplinkSeverity::Error => write!(f, "Error"),
            DeeplinkSeverity::Warning => write!(f, "Warning"),
            DeeplinkSeverity::Info => write!(f, "Info"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeeplinkIssue {
    pub severity: DeeplinkSeverity,
    pub platform: &'static str,
    pub category: &'static str,
    pub file: PathBuf,
    pub detail: String,
    pub suggestion: String,
}

#[derive(Debug, Clone)]
pub struct DeeplinkReport {
    pub android_schemes: Vec<String>,
    pub ios_schemes: Vec<String>,
    pub flutter_routes: Vec<String>,
    pub issues: Vec<DeeplinkIssue>,
    pub score: u32,
}

pub fn validate_deeplinks(path: &Path) -> Result<DeeplinkReport> {
    crate::paths::require_dir(path)?;
    let mut report = DeeplinkReport {
        android_schemes: Vec::new(),
        ios_schemes: Vec::new(),
        flutter_routes: Vec::new(),
        issues: Vec::new(),
        score: 100,
    };

    // Validate Android manifest
    validate_android_manifest(path, &mut report);

    // Validate iOS Info.plist
    validate_ios_info_plist(path, &mut report);

    // Validate Flutter routes
    validate_flutter_routes(path, &mut report);

    // Cross-platform validations
    validate_cross_platform_consistency(&mut report);

    // Calculate final score
    report.score = calculate_score(&report);

    Ok(report)
}

mod platform;
mod report;
mod routes;

use platform::*;
pub use report::*;
use routes::*;

#[cfg(test)]
mod tests;

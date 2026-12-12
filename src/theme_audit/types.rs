use super::*;

/// Severity level for theme issues
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum ThemeSeverity {
    Info,
    Warning,
    Error,
}

impl ThemeSeverity {
    pub(super) fn score_deduction(&self) -> u32 {
        match self {
            ThemeSeverity::Info => 2,
            ThemeSeverity::Warning => 5,
            ThemeSeverity::Error => 10,
        }
    }

    pub(super) fn symbol(&self) -> &'static str {
        match self {
            ThemeSeverity::Info => "ℹ",
            ThemeSeverity::Warning => "⚠",
            ThemeSeverity::Error => "✕",
        }
    }

    pub(super) fn color_name(&self) -> &'static str {
        match self {
            ThemeSeverity::Info => "blue",
            ThemeSeverity::Warning => "yellow",
            ThemeSeverity::Error => "red",
        }
    }
}

/// Detailed issue with theme consistency
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeIssue {
    pub severity: ThemeSeverity,
    pub category: String,
    pub file: PathBuf,
    pub line: usize,
    pub code_snippet: String,
    pub detail: String,
    pub suggestion: String,
}

/// Summary statistics for theme audit
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeSummary {
    pub hardcoded_colors: usize,
    pub hardcoded_fonts: usize,
    pub hardcoded_padding: usize,
    pub theme_references: usize,
    pub consistency_ratio: f64,
    pub has_dark_theme: bool,
}

/// Complete theme audit report
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeAuditReport {
    pub total_files_scanned: usize,
    pub issues: Vec<ThemeIssue>,
    pub score: u32,
    pub summary: ThemeSummary,
}

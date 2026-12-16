use super::*;

/// Severity level for localization issues
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum L10nSeverity {
    Info,
    Warning,
    Error,
}

impl L10nSeverity {
    pub(super) fn score_deduction(&self) -> u32 {
        match self {
            L10nSeverity::Info => 2,
            L10nSeverity::Warning => 5,
            L10nSeverity::Error => 10,
        }
    }

    pub(super) fn symbol(&self) -> &'static str {
        match self {
            L10nSeverity::Info => "ℹ",
            L10nSeverity::Warning => "⚠",
            L10nSeverity::Error => "✕",
        }
    }

    pub(super) fn color_name(&self) -> &'static str {
        match self {
            L10nSeverity::Info => "cyan",
            L10nSeverity::Warning => "yellow",
            L10nSeverity::Error => "red",
        }
    }
}

/// Detailed issue with localization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct L10nIssue {
    pub severity: L10nSeverity,
    pub category: String, // "Missing", "Extra", "Unused", "Placeholder", "Empty"
    pub locale: String,
    pub key: String,
    pub detail: String,
    pub suggestion: String,
}

/// Per-locale localization report
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocaleReport {
    pub locale: String,
    pub file: PathBuf,
    pub total_keys: usize,
    pub missing_keys: Vec<String>,
    pub extra_keys: Vec<String>,
    pub empty_values: Vec<String>,
    pub placeholder_mismatches: Vec<String>,
    pub coverage_pct: f64,
}

/// Complete localization coverage report
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct L10nCoverageReport {
    pub template_locale: String,
    pub template_key_count: usize,
    pub locales: Vec<LocaleReport>,
    pub unused_keys: Vec<String>,
    pub overall_coverage_pct: f64,
    pub score: u32, // 0-100
    pub issues: Vec<L10nIssue>,
}

/// Represents a parsed ARB file
#[derive(Debug, Clone)]
pub(super) struct ArbFile {
    pub(super) locale: String,
    pub(super) path: PathBuf,
    pub(super) keys: HashMap<String, ArbValue>,
}

/// Represents a value in an ARB file
#[derive(Debug, Clone)]
pub(super) struct ArbValue {
    pub(super) text: String,
    pub(super) placeholders: Vec<String>,
}

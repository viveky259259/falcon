use super::*;

/// Configuration for asset audit thresholds
#[derive(Debug, Clone)]
pub struct AuditConfig {
    /// Maximum file size in bytes before flagging as oversized (default: 200KB)
    pub oversized_threshold_bytes: u64,
    /// Extensions to scan for images
    pub image_extensions: Vec<&'static str>,
    /// Extensions that should have WebP alternatives
    pub webp_conversion_candidates: Vec<&'static str>,
}

impl Default for AuditConfig {
    fn default() -> Self {
        Self {
            oversized_threshold_bytes: 200 * 1024, // 200KB
            image_extensions: vec!["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp"],
            webp_conversion_candidates: vec!["png", "jpg", "jpeg"],
        }
    }
}

/// Severity level for asset issues
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum AssetSeverity {
    Info,
    Warning,
    Error,
}

impl AssetSeverity {
    pub(super) fn score_deduction(&self) -> u32 {
        match self {
            AssetSeverity::Info => 2,
            AssetSeverity::Warning => 5,
            AssetSeverity::Error => 10,
        }
    }

    pub(super) fn symbol(&self) -> &'static str {
        match self {
            AssetSeverity::Info => "ℹ",
            AssetSeverity::Warning => "⚠",
            AssetSeverity::Error => "✕",
        }
    }

    pub(super) fn color_name(&self) -> &'static str {
        match self {
            AssetSeverity::Info => "blue",
            AssetSeverity::Warning => "yellow",
            AssetSeverity::Error => "red",
        }
    }
}

/// Detailed issue with an asset
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetIssue {
    pub severity: AssetSeverity,
    pub category: String,
    pub file: PathBuf,
    pub detail: String,
    pub suggestion: String,
    pub savings_bytes: u64,
}

/// Complete audit report
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetAuditReport {
    pub total_assets: usize,
    pub total_size_bytes: u64,
    pub issues: Vec<AssetIssue>,
    pub potential_savings_bytes: u64,
    pub score: u32,
}

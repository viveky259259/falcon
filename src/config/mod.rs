mod defaults;
pub mod lint;
pub mod validator;

pub use defaults::*;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FalconConfig {
    #[serde(default = "MetricsConfig::default")]
    pub metrics: MetricsConfig,

    /// A missing `rules:` key means the default rule set; an explicit
    /// `rules: []` still disables every rule.
    #[serde(default = "default_rules")]
    pub rules: Vec<RuleConfig>,

    #[serde(default = "UnusedConfig::default")]
    pub unused: UnusedConfig,

    #[serde(default = "default_excludes")]
    pub exclude: Vec<String>,

    #[serde(default)]
    pub ai: crate::ai::config::AiConfig,

    #[serde(default)]
    pub preflight: PreflightConfig,

    #[serde(default)]
    pub analyze: AnalyzeConfig,
}

impl Default for FalconConfig {
    fn default() -> Self {
        Self {
            metrics: MetricsConfig::default(),
            rules: default_rules(),
            unused: UnusedConfig::default(),
            exclude: default_excludes(),
            ai: crate::ai::config::AiConfig::default(),
            preflight: PreflightConfig::default(),
            analyze: AnalyzeConfig::default(),
        }
    }
}

impl FalconConfig {
    /// Load an explicitly requested configuration, rejecting missing paths.
    pub fn load_explicit(path: &Path) -> Result<Self> {
        let file = if path.is_dir() {
            path.join("falcon.yaml")
        } else {
            path.to_path_buf()
        };
        let contents = std::fs::read_to_string(&file)
            .map_err(|e| anyhow::anyhow!("Cannot read config {}: {}", file.display(), e))?;
        Self::parse_checked(&contents, &file)
    }

    /// Load the configuration that applies to `path`.
    ///
    /// - A directory uses its own `falcon.yaml`.
    /// - A `.yaml`/`.yml` file is read as the config itself.
    /// - Any other file (e.g. `lib/main.dart`) uses the nearest `falcon.yaml`
    ///   in its parent directories.
    ///
    /// Falls back to the defaults when no config file is found.
    pub fn load(path: &Path) -> Result<Self> {
        match Self::config_path_for(path) {
            Some(config_path) => {
                let contents = std::fs::read_to_string(&config_path)?;
                Self::parse_checked(&contents, &config_path)
            }
            None => Ok(FalconConfig::default()),
        }
    }

    fn config_path_for(path: &Path) -> Option<std::path::PathBuf> {
        if !path.is_file() {
            let candidate = path.join("falcon.yaml");
            return candidate.is_file().then_some(candidate);
        }
        let is_yaml = matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("yaml" | "yml")
        );
        if is_yaml {
            return Some(path.to_path_buf());
        }
        // Walk up from the absolute path, so `main.dart` given inside `lib/`
        // still reaches the project's `falcon.yaml` one level up.
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        absolute
            .ancestors()
            .skip(1)
            .map(|dir| dir.join("falcon.yaml"))
            .find(|candidate| candidate.is_file())
    }

    /// Parse config text, then report unknown keys and rule names (warnings,
    /// or an error when `FALCON_STRICT_CONFIG` is set).
    fn parse_checked(contents: &str, source: &Path) -> Result<Self> {
        let config: FalconConfig = serde_yaml::from_str(contents)?;
        let raw: serde_yaml::Value = serde_yaml::from_str(contents)?;
        lint::report(source, &lint::lint(&raw, &config))?;
        Ok(config)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricsConfig {
    #[serde(default = "defaults::cyclomatic_complexity")]
    pub cyclomatic_complexity: u32,

    #[serde(default = "defaults::lines_of_code")]
    pub lines_of_code: u32,

    #[serde(default = "defaults::number_of_parameters")]
    pub number_of_parameters: u32,

    #[serde(default = "defaults::maximum_nesting_level")]
    pub maximum_nesting_level: u32,

    #[serde(default = "defaults::number_of_methods")]
    pub number_of_methods: u32,

    #[serde(default = "defaults::maintainability_index")]
    pub maintainability_index: u32,

    #[serde(default = "defaults::source_lines_of_code")]
    pub source_lines_of_code: u32,
}

impl Default for MetricsConfig {
    fn default() -> Self {
        Self {
            cyclomatic_complexity: defaults::cyclomatic_complexity(),
            lines_of_code: defaults::lines_of_code(),
            number_of_parameters: defaults::number_of_parameters(),
            maximum_nesting_level: defaults::maximum_nesting_level(),
            number_of_methods: defaults::number_of_methods(),
            maintainability_index: defaults::maintainability_index(),
            source_lines_of_code: defaults::source_lines_of_code(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RuleConfig {
    Simple(String),
    WithSeverity {
        #[serde(flatten)]
        entries: HashMap<String, RuleSettings>,
    },
}

impl RuleConfig {
    pub fn name(&self) -> &str {
        match self {
            RuleConfig::Simple(name) => name,
            RuleConfig::WithSeverity { entries } => {
                entries.keys().next().map(|s| s.as_str()).unwrap_or("")
            }
        }
    }

    /// The configured severity, with a rule listed by name alone shown as
    /// Warning. To get the severity a rule actually runs at, use
    /// [`RuleConfig::effective_severity`].
    pub fn severity(&self) -> Severity {
        self.explicit_severity().unwrap_or(Severity::Warning)
    }

    /// The severity written in the config, or `None` for a rule listed by
    /// name alone.
    pub fn explicit_severity(&self) -> Option<Severity> {
        match self {
            RuleConfig::Simple(_) => None,
            RuleConfig::WithSeverity { entries } => entries.values().next().map(|s| s.severity),
        }
    }

    /// The severity the rule runs at. A rule listed by name alone keeps its
    /// own default (`rule_default`), capped at Warning: style rules that
    /// default to Info stay Info, and Error is only ever opted into.
    pub fn effective_severity(&self, rule_default: Severity) -> Severity {
        self.explicit_severity().unwrap_or(match rule_default {
            Severity::Info => Severity::Info,
            Severity::Warning | Severity::Error => Severity::Warning,
        })
    }

    pub fn options(&self) -> HashMap<String, serde_yaml::Value> {
        match self {
            RuleConfig::Simple(_) => HashMap::new(),
            RuleConfig::WithSeverity { entries } => entries
                .values()
                .next()
                .map(|s| s.options.clone())
                .unwrap_or_default(),
        }
    }

    pub fn simple(name: String, severity: Severity) -> Self {
        if severity == Severity::Warning {
            RuleConfig::Simple(name)
        } else {
            let mut entries = HashMap::new();
            entries.insert(
                name,
                RuleSettings {
                    severity,
                    options: HashMap::new(),
                },
            );
            RuleConfig::WithSeverity { entries }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleSettings {
    #[serde(default = "default_severity")]
    pub severity: Severity,

    #[serde(flatten)]
    pub options: HashMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl std::fmt::Display for Severity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Severity::Error => write!(f, "error"),
            Severity::Warning => write!(f, "warning"),
            Severity::Info => write!(f, "info"),
        }
    }
}

fn default_severity() -> Severity {
    Severity::Warning
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnusedConfig {
    #[serde(default = "bool_true")]
    pub enabled: bool,

    #[serde(default = "default_unused_excludes")]
    pub exclude: Vec<String>,
}

impl Default for UnusedConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            exclude: default_unused_excludes(),
        }
    }
}

/// Configuration for pre-flight checks (check-assets, check-a11y, check-pods,
/// check-platform-deps).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PreflightConfig {
    /// Issues to skip entirely.
    #[serde(default)]
    pub suppress: Vec<PreflightSuppression>,

    /// Tuning knobs per check, free-form so each command can read its own keys.
    #[serde(default)]
    pub config: HashMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreflightSuppression {
    pub rule_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub reason: String,
}

/// Configuration controlling how `falcon analyze` invokes the four pre-flight checks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AnalyzeConfig {
    #[serde(default)]
    pub preflight: AnalyzePreflightConfig,
}

/// Tuning for the analyze-rollup of pre-flight checks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AnalyzePreflightConfig {
    /// Whether to run the four pre-flight checks during `falcon analyze`.
    /// Default: false (soft-rollout default in v0.5; will flip to true in v0.6).
    #[serde(default)]
    pub enabled: bool,
    /// List of check names to skip. Valid values: "check-assets", "check-a11y",
    /// "check-pods", "check-platform-deps".
    #[serde(default)]
    pub skip: Vec<String>,
}

fn bool_true() -> bool {
    true
}

fn default_unused_excludes() -> Vec<String> {
    vec![
        "**/*.g.dart".to_string(),
        "**/*.freezed.dart".to_string(),
        "**/*.gen.dart".to_string(),
    ]
}

pub fn default_excludes() -> Vec<String> {
    vec![
        "build/**".to_string(),
        ".dart_tool/**".to_string(),
        "**/*.g.dart".to_string(),
        "**/*.freezed.dart".to_string(),
    ]
}

#[cfg(test)]
mod tests {

    #[test]
    fn missing_rules_key_uses_the_default_rules() {
        let config: FalconConfig =
            serde_yaml::from_str("metrics:\n  cyclomatic_complexity: 20\n").unwrap();
        assert_eq!(config.rules.len(), default_rules().len());
    }

    #[test]
    fn explicit_empty_rules_list_disables_rules() {
        let config: FalconConfig = serde_yaml::from_str("rules: []\n").unwrap();
        assert!(config.rules.is_empty());
    }

    use super::*;

    const CUSTOM_CONFIG: &str = "metrics:\n  cyclomatic_complexity: 7\n";

    fn write(path: &Path, contents: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }

    #[test]
    fn load_dart_file_uses_nearest_ancestor_config() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("falcon.yaml"), CUSTOM_CONFIG);
        let dart = tmp.path().join("lib/src/main.dart");
        write(
            &dart,
            "import 'package:flutter/material.dart';\nvoid main() {}\n",
        );

        let cfg = FalconConfig::load(&dart).unwrap();
        assert_eq!(cfg.metrics.cyclomatic_complexity, 7);
    }

    #[test]
    fn load_dart_file_without_config_uses_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let dart = tmp.path().join("lib/main.dart");
        write(&dart, "class Bad {}\n");

        let cfg = FalconConfig::load(&dart).unwrap();
        let defaults = FalconConfig::default();
        assert_eq!(
            cfg.metrics.cyclomatic_complexity,
            defaults.metrics.cyclomatic_complexity
        );
    }

    #[test]
    fn load_yaml_file_reads_it_as_config() {
        let tmp = tempfile::tempdir().unwrap();
        let yaml = tmp.path().join("custom.yaml");
        write(&yaml, CUSTOM_CONFIG);

        let cfg = FalconConfig::load(&yaml).unwrap();
        assert_eq!(cfg.metrics.cyclomatic_complexity, 7);
    }

    #[test]
    fn load_directory_reads_its_falcon_yaml() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("falcon.yaml"), CUSTOM_CONFIG);

        let cfg = FalconConfig::load(tmp.path()).unwrap();
        assert_eq!(cfg.metrics.cyclomatic_complexity, 7);
    }

    #[test]
    fn preflight_config_default_is_empty() {
        let cfg = FalconConfig::default();
        assert!(cfg.preflight.suppress.is_empty());
        assert!(cfg.preflight.config.is_empty());
    }

    #[test]
    fn preflight_config_parses_from_yaml() {
        let yaml = r#"
preflight:
  suppress:
    - rule_id: assets/missing-file
      reason: "Bootstrap step documented in README."
  config:
    check-assets:
      warn_on_empty_directory: false
"#;
        let cfg: FalconConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(cfg.preflight.suppress.len(), 1);
        assert_eq!(cfg.preflight.suppress[0].rule_id, "assets/missing-file");
        assert!(cfg.preflight.config.contains_key("check-assets"));
    }

    #[test]
    fn analyze_preflight_default_is_disabled_no_skips() {
        let cfg = FalconConfig::default();
        assert!(!cfg.analyze.preflight.enabled);
        assert!(cfg.analyze.preflight.skip.is_empty());
    }

    #[test]
    fn analyze_preflight_parses_disabled() {
        let yaml = "analyze:\n  preflight:\n    enabled: false\n";
        let cfg: FalconConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(!cfg.analyze.preflight.enabled);
    }

    #[test]
    fn analyze_preflight_parses_skip_list() {
        let yaml = "analyze:\n  preflight:\n    skip: [check-pods, check-platform-deps]\n";
        let cfg: FalconConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(!cfg.analyze.preflight.enabled); // still default-false
        assert_eq!(
            cfg.analyze.preflight.skip,
            vec!["check-pods", "check-platform-deps"]
        );
    }
}

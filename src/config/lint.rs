//! Find `falcon.yaml` mistakes that deserialization silently ignores.
//!
//! serde skips unknown keys and the rule registry skips unknown rule names, so
//! a typo such as `metric:` or `avoid-dynamics` quietly turns a setting or a
//! rule off. This module reports both, suggesting the closest valid name.
//!
//! Valid keys come from serializing `FalconConfig::default()`, so the check
//! follows the config types instead of a hand-maintained list. Maps that are
//! empty by default (free-form tuning maps) and values that default to null
//! are not checked inside; neither are lists other than `rules`.

use super::FalconConfig;
use serde_yaml::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Set to `1` or `true` to turn config warnings into errors.
pub const STRICT_ENV: &str = "FALCON_STRICT_CONFIG";

/// One problem found in a config file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigWarning {
    /// Dotted location, such as `metrics.cyclomatic_complexty` or `rules[3]`.
    pub path: String,
    pub message: String,
}

/// Check the raw YAML of a config file and the config parsed from it.
pub fn lint(raw: &Value, config: &FalconConfig) -> Vec<ConfigWarning> {
    let mut warnings = Vec::new();
    let reference = serde_yaml::to_value(FalconConfig::default()).unwrap_or(Value::Null);
    unknown_keys(raw, &reference, "", &mut warnings);
    if raw.get("rules").is_some() {
        unknown_rules(config, &mut warnings);
    }
    warnings
}

/// True when `FALCON_STRICT_CONFIG` asks for config warnings to be errors.
pub fn strict_mode() -> bool {
    std::env::var(STRICT_ENV)
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

/// Report warnings for `source`: an error in strict mode, otherwise one
/// stderr message per file per process (configs are loaded repeatedly).
pub fn report(source: &Path, warnings: &[ConfigWarning]) -> anyhow::Result<()> {
    report_with(source, warnings, strict_mode())
}

fn report_with(source: &Path, warnings: &[ConfigWarning], strict: bool) -> anyhow::Result<()> {
    if warnings.is_empty() {
        return Ok(());
    }
    let lines: Vec<String> = warnings
        .iter()
        .map(|w| format!("  {}", w.message))
        .collect();
    if strict {
        anyhow::bail!(
            "{} has {} problem(s) ({} is set):\n{}",
            source.display(),
            warnings.len(),
            STRICT_ENV,
            lines.join("\n")
        );
    }
    static REPORTED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
    let first_time = REPORTED
        .lock()
        .map(|mut seen| {
            seen.get_or_insert_with(HashSet::new)
                .insert(source.to_path_buf())
        })
        .unwrap_or(true);
    if first_time {
        eprintln!(
            "warning: {} has {} problem(s):",
            source.display(),
            warnings.len()
        );
        for line in &lines {
            eprintln!("{line}");
        }
        eprintln!("  (set {STRICT_ENV}=1 to make these errors)");
    }
    Ok(())
}

fn unknown_keys(raw: &Value, reference: &Value, path: &str, out: &mut Vec<ConfigWarning>) {
    let (Some(map), Some(ref_map)) = (raw.as_mapping(), reference.as_mapping()) else {
        return;
    };
    if ref_map.is_empty() {
        return; // free-form map: any key is allowed
    }
    let known: Vec<&str> = ref_map.keys().filter_map(Value::as_str).collect();
    for (key, value) in map {
        let Some(key) = key.as_str() else { continue };
        let child = if path.is_empty() {
            key.to_string()
        } else {
            format!("{path}.{key}")
        };
        if child == "rules" {
            continue;
        }
        match ref_map.get(key) {
            Some(child_reference) => unknown_keys(value, child_reference, &child, out),
            None => out.push(ConfigWarning {
                message: format!("unknown key `{child}`{}", suggestion(key, &known)),
                path: child,
            }),
        }
    }
}

fn unknown_rules(config: &FalconConfig, out: &mut Vec<ConfigWarning>) {
    let known = crate::rules::all_rule_names();
    let known_refs: Vec<&str> = known.iter().map(String::as_str).collect();
    for (index, rule) in config.rules.iter().enumerate() {
        let name = rule.name();
        if !known.iter().any(|k| k == name) {
            out.push(ConfigWarning {
                path: format!("rules[{index}]"),
                message: format!(
                    "unknown rule `{name}` will not run{}",
                    suggestion(name, &known_refs)
                ),
            });
        }
    }
}

fn suggestion(word: &str, candidates: &[&str]) -> String {
    let limit = (word.len() / 3).max(2);
    candidates
        .iter()
        .map(|c| (edit_distance(word, c), *c))
        .filter(|(d, _)| *d <= limit)
        .min()
        .map(|(_, c)| format!(" (did you mean `{c}`?)"))
        .unwrap_or_default()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let current = row[j + 1];
            row[j + 1] = if ca == *cb {
                previous
            } else {
                1 + previous.min(row[j]).min(current)
            };
            previous = current;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lint_yaml(yaml: &str) -> Vec<ConfigWarning> {
        let raw: Value = serde_yaml::from_str(yaml).unwrap();
        let config: FalconConfig = serde_yaml::from_str(yaml).unwrap();
        lint(&raw, &config)
    }

    #[test]
    fn the_default_config_has_no_warnings() {
        let yaml = serde_yaml::to_string(&FalconConfig::default()).unwrap();
        assert_eq!(lint_yaml(&yaml), vec![]);
    }

    #[test]
    fn every_preset_config_has_no_warnings() {
        for preset in crate::plugins::presets::list_presets() {
            let config = FalconConfig {
                rules: preset.rules.clone(),
                ..FalconConfig::default()
            };
            let yaml = serde_yaml::to_string(&config).unwrap();
            assert_eq!(lint_yaml(&yaml), vec![], "preset {}", preset.name);
        }
    }

    #[test]
    fn unknown_top_level_key_is_reported_with_a_suggestion() {
        let w = lint_yaml("metric:\n  cyclomatic_complexity: 20\n");
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].path, "metric");
        assert!(
            w[0].message.contains("did you mean `metrics`"),
            "{}",
            w[0].message
        );
    }

    #[test]
    fn unknown_nested_key_is_reported() {
        let w = lint_yaml("metrics:\n  cyclomatic_complexty: 20\n");
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].path, "metrics.cyclomatic_complexty");
        assert!(
            w[0].message.contains("`cyclomatic_complexity`"),
            "{}",
            w[0].message
        );
    }

    #[test]
    fn unknown_rule_names_are_reported_in_both_rule_forms() {
        let w = lint_yaml(
            "rules:\n  - avoid-dynamics\n  - avoid-dynamic\n  - prefer-trailing-coma:\n      severity: error\n",
        );
        let paths: Vec<&str> = w.iter().map(|w| w.path.as_str()).collect();
        assert_eq!(paths, ["rules[0]", "rules[2]"]);
        assert!(
            w[0].message.contains("did you mean `avoid-dynamic`"),
            "{}",
            w[0].message
        );
        assert!(
            w[1].message.contains("`prefer-trailing-comma`"),
            "{}",
            w[1].message
        );
    }

    #[test]
    fn free_form_and_null_defaults_are_not_checked_inside() {
        let yaml = "preflight:\n  config:\n    anything: 1\n    goes: here\nai:\n  local:\n    whatever: true\n";
        assert_eq!(lint_yaml(yaml), vec![]);
    }

    #[test]
    fn strict_mode_turns_warnings_into_an_error() {
        let warnings = lint_yaml("metric: {}\n");
        let err = report_with(Path::new("falcon.yaml"), &warnings, true).unwrap_err();
        assert!(err.to_string().contains("unknown key `metric`"), "{err}");
        assert!(report_with(Path::new("falcon.yaml"), &warnings, false).is_ok());
        assert!(report_with(Path::new("falcon.yaml"), &[], true).is_ok());
    }

    #[test]
    fn far_off_names_get_no_suggestion() {
        assert_eq!(suggestion("zzzzzzzz", &["metrics", "rules"]), "");
        assert_eq!(edit_distance("kitten", "sitting"), 3);
    }
}

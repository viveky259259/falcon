use colored::Colorize;
use std::path::Path;

#[derive(Debug)]
pub struct ConfigError {
    pub field: String,
    pub message: String,
    pub severity: ConfigErrorSeverity,
}

#[derive(Debug)]
pub enum ConfigErrorSeverity {
    Error,
    Warning,
}

/// Validate falcon.yaml with clear, actionable error messages.
///
/// `path` is a project directory holding `falcon.yaml`, or the config file
/// itself (the same two forms `FalconConfig::load` accepts). A path that
/// does not exist is an error; a directory without `falcon.yaml` gets a
/// warning, since there is nothing to validate and defaults apply.
pub fn validate_config(path: &Path) -> Vec<ConfigError> {
    let config_path = if path.is_file() {
        path.to_path_buf()
    } else {
        path.join("falcon.yaml")
    };
    let mut errors = Vec::new();

    if !path.exists() {
        errors.push(ConfigError {
            field: "path".to_string(),
            message: format!("{} does not exist", path.display()),
            severity: ConfigErrorSeverity::Error,
        });
        return errors;
    }

    if !config_path.exists() {
        errors.push(ConfigError {
            field: "file".to_string(),
            message: format!(
                "no falcon.yaml in {}; nothing to validate, Falcon will use its defaults",
                path.display()
            ),
            severity: ConfigErrorSeverity::Warning,
        });
        return errors;
    }

    let contents = match std::fs::read_to_string(&config_path) {
        Ok(c) => c,
        Err(e) => {
            errors.push(ConfigError {
                field: "file".to_string(),
                message: format!("Cannot read falcon.yaml: {}", e),
                severity: ConfigErrorSeverity::Error,
            });
            return errors;
        }
    };

    let yaml: serde_yaml::Value = match serde_yaml::from_str(&contents) {
        Ok(v) => v,
        Err(e) => {
            errors.push(ConfigError {
                field: "yaml".to_string(),
                message: format!("Invalid YAML syntax: {}", e),
                severity: ConfigErrorSeverity::Error,
            });
            return errors;
        }
    };

    // Unknown keys and rule names come from the same check that every config
    // load runs, so `falcon x validate` and analysis never disagree. In
    // validate they are errors: the command exists to catch them.
    match serde_yaml::from_str::<super::FalconConfig>(&contents) {
        Ok(config) => {
            for warning in super::lint::lint(&yaml, &config) {
                errors.push(ConfigError {
                    field: warning.path,
                    message: warning.message,
                    severity: ConfigErrorSeverity::Error,
                });
            }
        }
        Err(e) => errors.push(ConfigError {
            field: "falcon.yaml".to_string(),
            message: format!("Config does not match the expected structure: {}", e),
            severity: ConfigErrorSeverity::Error,
        }),
    }

    if let Some(metrics) = yaml.get("metrics") {
        let valid_metrics = [
            "cyclomatic_complexity",
            "lines_of_code",
            "number_of_parameters",
            "maximum_nesting_level",
            "number_of_methods",
            "maintainability_index",
            "source_lines_of_code",
        ];
        if let Some(map) = metrics.as_mapping() {
            for key in map.keys() {
                if let Some(key_str) = key.as_str() {
                    if valid_metrics.contains(&key_str) {
                        if let Some(val) = map.get(key) {
                            if !val.is_number() {
                                errors.push(ConfigError {
                                    field: format!("metrics.{}", key_str),
                                    message: format!(
                                        "Metric '{}' must be a number, got: {:?}",
                                        key_str, val
                                    ),
                                    severity: ConfigErrorSeverity::Error,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(rules) = yaml.get("rules") {
        if !rules.is_sequence() {
            errors.push(ConfigError {
                field: "rules".to_string(),
                message: "'rules' must be a list/sequence".to_string(),
                severity: ConfigErrorSeverity::Error,
            });
        }
    }

    if let Some(exclude) = yaml.get("exclude") {
        if !exclude.is_sequence() {
            errors.push(ConfigError {
                field: "exclude".to_string(),
                message: "'exclude' must be a list of glob patterns".to_string(),
                severity: ConfigErrorSeverity::Error,
            });
        }
    }

    errors
}

pub fn print_validation_results(errors: &[ConfigError]) {
    if errors.is_empty() {
        println!("{} falcon.yaml is valid", "✓".green().bold());
        return;
    }

    for error in errors {
        match error.severity {
            ConfigErrorSeverity::Error => {
                println!(
                    "  {} [{}] {}",
                    "✗".red().bold(),
                    error.field.bright_white(),
                    error.message
                );
            }
            ConfigErrorSeverity::Warning => {
                println!(
                    "  {} [{}] {}",
                    "⚠".yellow().bold(),
                    error.field.bright_white(),
                    error.message
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_error(errors: &[ConfigError]) -> bool {
        errors
            .iter()
            .any(|e| matches!(e.severity, ConfigErrorSeverity::Error))
    }

    #[test]
    fn a_missing_path_is_an_error_not_a_valid_config() {
        let dir = tempfile::TempDir::new().unwrap();
        let errors = validate_config(&dir.path().join("does-not-exist"));
        assert!(has_error(&errors), "got {errors:?}");
    }

    #[test]
    fn a_directory_without_falcon_yaml_warns_instead_of_claiming_valid() {
        let dir = tempfile::TempDir::new().unwrap();
        let errors = validate_config(dir.path());
        assert_eq!(errors.len(), 1, "got {errors:?}");
        assert!(matches!(errors[0].severity, ConfigErrorSeverity::Warning));
    }

    #[test]
    fn a_config_file_path_is_validated_directly() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = dir.path().join("falcon.yaml");
        std::fs::write(&file, "rules:\n  - avoid-dynamics\n").unwrap();
        assert!(has_error(&validate_config(&file)));

        std::fs::write(&file, "rules:\n  - avoid-dynamic\n").unwrap();
        assert!(validate_config(&file).is_empty());
    }
}

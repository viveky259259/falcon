
use super::*;

#[test]
fn every_mapping_target_is_a_falcon_rule() {
    let names = crate::rules::all_rule_names();
    for (dcm, falcon) in rule_mapping() {
        assert!(
            names.iter().any(|n| n == falcon),
            "{dcm} maps to unknown Falcon rule {falcon}"
        );
    }
}

#[test]
fn no_unmapped_rule_exists_in_falcon() {
    let names = crate::rules::all_rule_names();
    for rule in unmapped_dcm_rules() {
        assert!(
            !names.iter().any(|n| n == rule),
            "{rule} is listed as unmapped but Falcon ships it"
        );
    }
}

#[test]
fn migrated_config_has_only_known_rules_and_carries_metrics() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("analysis_options.yaml");
    std::fs::write(
            &path,
            "dart_code_metrics:\n  metrics:\n    cyclomatic-complexity: 12\n    number-of-parameters: 7\n    halstead-volume: 150\n  rules:\n    - avoid-unnecessary-setstate\n    - avoid-collection-methods-with-unrelated-types\n    - avoid-throw-in-catch-block\n    - always-override-equals-and-hashcode\n    - prefer-first\n    - prefer-last\n",
        )
        .unwrap();

    let result = migrate_from_dcm(&path).unwrap();
    let config: crate::config::FalconConfig =
        serde_yaml::from_str(&result.falcon_yaml_content).unwrap();

    let names = crate::rules::all_rule_names();
    let rules: Vec<&str> = config.rules.iter().map(|r| r.name()).collect();
    for rule in &rules {
        assert!(names.iter().any(|n| n == rule), "unknown rule {rule}");
    }
    assert_eq!(
        rules.iter().filter(|r| **r == "prefer-first-last").count(),
        1,
        "{rules:?}"
    );
    assert_eq!(config.metrics.cyclomatic_complexity, 12);
    assert_eq!(config.metrics.number_of_parameters, 7);
    assert_eq!(
        result.mapped_metrics,
        vec!["cyclomatic-complexity", "number-of-parameters"]
    );
    assert_eq!(result.unmapped_metrics, vec!["halstead-volume"]);
}

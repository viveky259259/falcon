use super::*;

#[test]
fn test_cloud_config_default_team_name() {
    let cfg = CloudConfig::default();
    assert_eq!(cfg.team_name, "My Team");
}

#[test]
fn test_cloud_config_default_projects_empty() {
    let cfg = CloudConfig::default();
    assert!(cfg.projects.is_empty());
}

#[test]
fn test_cloud_config_default_alerts_count() {
    let cfg = CloudConfig::default();
    assert_eq!(cfg.alerts.len(), 2);
}

#[test]
fn test_cloud_config_default_first_alert_is_score_drop() {
    let cfg = CloudConfig::default();
    assert_eq!(cfg.alerts[0].name, "Score drop");
    assert!(cfg.alerts[0].enabled);
    matches!(cfg.alerts[0].condition, AlertCondition::ScoreDropBelow(70));
}

#[test]
fn test_cloud_config_default_second_alert_is_critical_vuln() {
    let cfg = CloudConfig::default();
    assert_eq!(cfg.alerts[1].name, "Critical vulnerability");
    assert!(cfg.alerts[1].enabled);
    matches!(
        cfg.alerts[1].condition,
        AlertCondition::CriticalVulnerability
    );
}

#[test]
fn test_cloud_config_default_sharing_all_false() {
    let cfg = CloudConfig::default();
    assert!(!cfg.sharing.share_conventions);
    assert!(!cfg.sharing.share_scores);
    assert!(!cfg.sharing.anonymize);
}

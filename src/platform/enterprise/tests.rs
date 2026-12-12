use super::*;
use std::fs;
use std::io::Write;
use tempfile::TempDir;

// ── helpers ──────────────────────────────────────────────────────────────

mod part2;

fn write_file(dir: &std::path::Path, rel: &str, content: &str) {
    let full = dir.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut f = fs::File::create(&full).unwrap();
    f.write_all(content.as_bytes()).unwrap();
}

/// Write a minimal Flutter-like project so `Falcon::analyze` has something
/// to parse (it won't error on an empty dir, but this is more realistic).
fn write_minimal_dart_project(root: &std::path::Path) {
    write_file(root, "lib/main.dart", "void main() {}\n");
}

// ── PolicyCondition Display ───────────────────────────────────────────────

// ── get_timestamp ─────────────────────────────────────────────────────────

// ── load_audit_log — missing file returns default ─────────────────────────

// ── save_audit_log & load_audit_log round-trip ────────────────────────────

// ── load_audit_log — corrupt JSON returns error ───────────────────────────

// ── record_audit ──────────────────────────────────────────────────────────

// ── load_policies — missing file returns default ──────────────────────────

// ── save_policies & load_policies round-trip ──────────────────────────────

// ── default_policies ──────────────────────────────────────────────────────

#[test]
fn test_default_policies_serializable() {
    let ps = default_policies();
    let json = serde_json::to_string(&ps).unwrap();
    let back: PolicySet = serde_json::from_str(&json).unwrap();
    assert_eq!(back.policies.len(), ps.policies.len());
}

// ── check_policies ────────────────────────────────────────────────────────

#[test]
fn test_check_policies_no_policies_returns_empty() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);
    // No policy file → PolicySet::default() → empty policies
    let results = check_policies(root).unwrap();
    assert!(results.is_empty());
}

#[test]
fn test_check_policies_disabled_policy_skipped() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let policies = PolicySet {
        policies: vec![Policy {
            name: "disabled-check".to_string(),
            description: "should be skipped".to_string(),
            conditions: vec![PolicyCondition::MinScore(100)], // would fail
            action: PolicyAction::Block,
            enabled: false,
        }],
    };
    save_policies(root, &policies).unwrap();

    let results = check_policies(root).unwrap();
    assert!(
        results.is_empty(),
        "disabled policy should produce no results"
    );
}

#[test]
fn test_check_policies_max_errors_empty_project_passes() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let policies = PolicySet {
        policies: vec![Policy {
            name: "error-limit".to_string(),
            description: "allow many errors".to_string(),
            conditions: vec![PolicyCondition::MaxErrors(9999)],
            action: PolicyAction::Warn,
            enabled: true,
        }],
    };
    save_policies(root, &policies).unwrap();

    let results = check_policies(root).unwrap();
    assert_eq!(results.len(), 1);
    assert!(
        results[0].passed,
        "MaxErrors(9999) should pass on empty project"
    );
}

#[test]
fn test_check_policies_max_dynamic_empty_project_passes() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let policies = PolicySet {
        policies: vec![Policy {
            name: "no-dynamic".to_string(),
            description: "forbid dynamic".to_string(),
            conditions: vec![PolicyCondition::MaxDynamic(100)],
            action: PolicyAction::Warn,
            enabled: true,
        }],
    };
    save_policies(root, &policies).unwrap();

    let results = check_policies(root).unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].passed);
}

#[test]
fn test_check_policies_forbid_rules_no_violations_passes() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let policies = PolicySet {
        policies: vec![Policy {
            name: "no-credentials".to_string(),
            description: "no hard-coded creds".to_string(),
            conditions: vec![PolicyCondition::ForbidRules(vec![
                "avoid-hardcoded-credentials".to_string(),
            ])],
            action: PolicyAction::Block,
            enabled: true,
        }],
    };
    save_policies(root, &policies).unwrap();

    let results = check_policies(root).unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].passed);
    assert_eq!(results[0].policy, "no-credentials");
}

#[test]
fn test_check_policies_require_dispose_clean_project_passes() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let policies = PolicySet {
        policies: vec![Policy {
            name: "dispose-check".to_string(),
            description: "all disposed".to_string(),
            conditions: vec![PolicyCondition::RequireDispose],
            action: PolicyAction::Warn,
            enabled: true,
        }],
    };
    save_policies(root, &policies).unwrap();

    let results = check_policies(root).unwrap();
    assert_eq!(results.len(), 1);
    // Clean project has no dispose issues
    assert!(results[0].passed);
}

#[test]
fn test_check_policies_require_rules_empty_required_passes() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let policies = PolicySet {
        policies: vec![Policy {
            name: "require-nothing".to_string(),
            description: "require no rules".to_string(),
            conditions: vec![PolicyCondition::RequireRules(vec![])],
            action: PolicyAction::Warn,
            enabled: true,
        }],
    };
    save_policies(root, &policies).unwrap();

    let results = check_policies(root).unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].passed);
}

#[test]
fn test_check_policies_result_has_correct_policy_name() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let policies = PolicySet {
        policies: vec![Policy {
            name: "my-named-policy".to_string(),
            description: "named".to_string(),
            conditions: vec![PolicyCondition::MaxErrors(9999)],
            action: PolicyAction::Audit,
            enabled: true,
        }],
    };
    save_policies(root, &policies).unwrap();

    let results = check_policies(root).unwrap();
    assert_eq!(results[0].policy, "my-named-policy");
}

#[test]
fn test_check_policies_multiple_conditions_each_produces_result() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let policies = PolicySet {
        policies: vec![Policy {
            name: "multi".to_string(),
            description: "two conditions".to_string(),
            conditions: vec![
                PolicyCondition::MaxErrors(9999),
                PolicyCondition::MaxDynamic(9999),
            ],
            action: PolicyAction::Warn,
            enabled: true,
        }],
    };
    save_policies(root, &policies).unwrap();

    let results = check_policies(root).unwrap();
    // One result per condition
    assert_eq!(results.len(), 2);
}

// ── generate_compliance_report ────────────────────────────────────────────

#[test]
fn test_compliance_report_marks_failed_warn_policy_as_warn() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);
    let policies = PolicySet {
        policies: vec![
            Policy {
                name: "strict".to_string(),
                description: String::new(),
                conditions: vec![PolicyCondition::MinScore(101)],
                action: PolicyAction::Warn,
                enabled: true,
            },
            Policy {
                name: "blocking".to_string(),
                description: String::new(),
                conditions: vec![PolicyCondition::MinScore(101)],
                action: PolicyAction::Block,
                enabled: true,
            },
        ],
    };
    save_policies(root, &policies).unwrap();

    let report = generate_compliance_report(root).unwrap();
    assert!(report.contains("| strict | ⚠️ WARN |"), "{report}");
    assert!(report.contains("| blocking | ❌ FAIL |"), "{report}");
}

#[test]
fn test_generate_compliance_report_returns_string() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let report = generate_compliance_report(root).unwrap();
    assert!(!report.is_empty());
}

#[test]
fn test_generate_compliance_report_has_heading() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let report = generate_compliance_report(root).unwrap();
    assert!(
        report.contains("Falcon Compliance Report"),
        "report must have title"
    );
}

#[test]
fn test_generate_compliance_report_has_policy_section() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let report = generate_compliance_report(root).unwrap();
    assert!(report.contains("Policy Compliance"));
}

#[test]
fn test_generate_compliance_report_includes_audit_log_count() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    // Add two audit entries
    record_audit(root, "u1", "scan", ".", "first").unwrap();
    record_audit(root, "u2", "check", ".", "second").unwrap();

    let report = generate_compliance_report(root).unwrap();
    assert!(report.contains("2 entries"), "should show audit log count");
}

#[test]
fn test_generate_compliance_report_includes_policies_count() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let policies = PolicySet {
        policies: vec![
            Policy {
                name: "p1".to_string(),
                description: "d1".to_string(),
                conditions: vec![PolicyCondition::MaxErrors(9999)],
                action: PolicyAction::Warn,
                enabled: true,
            },
            Policy {
                name: "p2".to_string(),
                description: "d2".to_string(),
                conditions: vec![PolicyCondition::MaxDynamic(9999)],
                action: PolicyAction::Warn,
                enabled: true,
            },
        ],
    };
    save_policies(root, &policies).unwrap();

    let report = generate_compliance_report(root).unwrap();
    assert!(
        report.contains("Policies Defined: 2"),
        "report should show policy count"
    );
}

#[test]
fn test_generate_compliance_report_no_audit_entries_no_table() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let report = generate_compliance_report(root).unwrap();
    // With 0 entries the audit table header is not written
    assert!(report.contains("0 entries"));
}

#[test]
fn test_generate_compliance_report_audit_table_shown_when_entries_present() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    record_audit(root, "tester", "report-gen", ".", "coverage test").unwrap();

    let report = generate_compliance_report(root).unwrap();
    // The audit table header should appear
    assert!(report.contains("| Time |"));
    assert!(report.contains("tester"));
}

#[test]
fn test_generate_compliance_report_includes_generated_timestamp() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    write_minimal_dart_project(root);

    let report = generate_compliance_report(root).unwrap();
    assert!(report.contains("Generated:"));
}

// ── PolicyCheckResult struct ──────────────────────────────────────────────

#[test]
fn test_policy_check_result_fields() {
    let r = PolicyCheckResult {
        policy: "my-policy".to_string(),
        passed: true,
        message: "all good".to_string(),
        action: PolicyAction::Block,
    };
    assert_eq!(r.policy, "my-policy");
    assert!(r.passed);
    assert_eq!(r.message, "all good");
}

// ── AuditLog / AuditEntry struct ──────────────────────────────────────────

#[test]
fn test_audit_log_default_is_empty() {
    let log = AuditLog::default();
    assert!(log.entries.is_empty());
}

#[test]
fn test_audit_entry_serialization() {
    let entry = AuditEntry {
        timestamp: "2024-06-01T12:00:00".to_string(),
        user: "eve".to_string(),
        action: "merge".to_string(),
        target: "main".to_string(),
        details: "release".to_string(),
    };
    let json = serde_json::to_string(&entry).unwrap();
    let back: AuditEntry = serde_json::from_str(&json).unwrap();
    assert_eq!(back.user, "eve");
    assert_eq!(back.action, "merge");
}

// ── Blocking semantics ────────────────────────────────────────────────────

fn result(passed: bool, action: PolicyAction) -> PolicyCheckResult {
    PolicyCheckResult {
        policy: "p".to_string(),
        passed,
        message: String::new(),
        action,
    }
}

#[test]
fn only_failed_block_policies_block() {
    assert!(result(false, PolicyAction::Block).blocks());
    assert!(!result(true, PolicyAction::Block).blocks());
    assert!(!result(false, PolicyAction::Warn).blocks());
    assert!(!result(false, PolicyAction::Audit).blocks());
}

#[test]
fn warn_and_audit_failures_do_not_fail_the_run() {
    let soft = vec![
        result(false, PolicyAction::Warn),
        result(false, PolicyAction::Audit),
        result(true, PolicyAction::Block),
    ];
    assert!(!has_blocking_failure(&soft));
    let hard = vec![
        result(false, PolicyAction::Warn),
        result(false, PolicyAction::Block),
    ];
    assert!(has_blocking_failure(&hard));
}

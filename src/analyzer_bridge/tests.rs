
use super::*;

#[derive(Debug, Clone)]
struct TestFinding {
    file: PathBuf,
    line: usize,
    rule_id: String,
}

impl FalconFindingLike for TestFinding {
    fn file(&self) -> &Path {
        &self.file
    }
    fn line(&self) -> usize {
        self.line
    }
    fn rule_id(&self) -> &str {
        &self.rule_id
    }
}

fn finding(file: &str, line: usize, rule: &str) -> TestFinding {
    TestFinding {
        file: PathBuf::from(file),
        line,
        rule_id: rule.to_string(),
    }
}

fn diag(file: &str, line: usize, code: &str) -> AnalyzerDiagnostic {
    AnalyzerDiagnostic {
        file: PathBuf::from(file),
        line,
        column: 1,
        code: code.to_string(),
        severity: "WARNING".to_string(),
        message: format!("{} at {}:{}", code, file, line),
    }
}

#[test]
fn parse_combined_envelope_json() {
    let blob = r#"{
            "version": 1,
            "diagnostics": [
                {
                    "code": "unused_import",
                    "severity": "INFO",
                    "type": "HINT",
                    "problemMessage": "Unused import: 'dart:async'.",
                    "location": {
                        "file": "/tmp/proj/lib/main.dart",
                        "range": { "start": { "line": 3, "column": 1 } }
                    }
                }
            ]
        }"#;
    let diags = parse_dart_analyze_json(blob).expect("parse ok");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "unused_import");
    assert_eq!(diags[0].line, 3);
    assert_eq!(diags[0].column, 1);
    assert_eq!(diags[0].file, PathBuf::from("/tmp/proj/lib/main.dart"));
    assert!(diags[0].message.contains("Unused import"));
}

#[test]
fn parse_ndjson_multiple_lines() {
    // Two envelopes on separate lines, plus a blank line and a junk line
    // that should be skipped gracefully.
    let blob = "\
{\"diagnostics\":[{\"code\":\"a\",\"location\":{\"file\":\"/a.dart\",\"range\":{\"start\":{\"line\":1,\"column\":1}}}}]}

not-json-at-all
{\"diagnostics\":[{\"code\":\"b\",\"location\":{\"file\":\"/b.dart\",\"range\":{\"start\":{\"line\":7,\"column\":2}}}}]}
";
    let diags = parse_dart_analyze_json(blob).expect("parse ok");
    assert_eq!(diags.len(), 2);
    let codes: Vec<_> = diags.iter().map(|d| d.code.as_str()).collect();
    assert!(codes.contains(&"a"));
    assert!(codes.contains(&"b"));
}

#[test]
fn parse_empty_blob_returns_empty() {
    assert!(parse_dart_analyze_json("").unwrap().is_empty());
    assert!(parse_dart_analyze_json("   \n\n").unwrap().is_empty());
}

#[test]
fn parse_top_level_array() {
    let blob = r#"[
            {"code":"x","location":{"file":"/x.dart","range":{"start":{"line":2,"column":3}}}},
            {"code":"y","location":{"file":"/y.dart","range":{"start":{"line":4,"column":5}}}}
        ]"#;
    let diags = parse_dart_analyze_json(blob).expect("parse ok");
    assert_eq!(diags.len(), 2);
    assert_eq!(diags[0].file, PathBuf::from("/x.dart"));
    assert_eq!(diags[1].line, 4);
}

#[test]
fn parse_ignores_unknown_fields() {
    let blob = r#"{
            "extra_top_level": "ignored",
            "diagnostics": [
                {
                    "code": "z",
                    "weird_field": 42,
                    "location": {
                        "file": "/z.dart",
                        "range": { "start": { "line": 5, "column": 6 } }
                    }
                }
            ]
        }"#;
    let diags = parse_dart_analyze_json(blob).expect("parse ok");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "z");
}

#[test]
fn defer_empty_inputs() {
    let (surviving, suppressed) = defer_to_analyzer::<TestFinding>(&[], &[], false);
    assert!(surviving.is_empty());
    assert!(suppressed.is_empty());
}

#[test]
fn defer_no_overlap_keeps_all() {
    let falcon = vec![finding("/proj/lib/a.dart", 10, "avoid-unused-parameters")];
    let analyzer = vec![diag("/proj/lib/b.dart", 10, "unused_import")];
    let (surviving, suppressed) = defer_to_analyzer(&falcon, &analyzer, false);
    assert_eq!(surviving.len(), 1);
    assert!(suppressed.is_empty());
}

#[test]
fn defer_exact_line_and_class_overlap_suppresses() {
    let falcon = vec![
        finding("/proj/lib/a.dart", 10, "avoid-print-in-production"),
        finding("/proj/lib/a.dart", 12, "avoid-print-in-production"),
    ];
    let analyzer = vec![diag("/proj/lib/a.dart", 10, "avoid_print")];
    let (surviving, suppressed) = defer_to_analyzer(&falcon, &analyzer, false);
    assert_eq!(surviving.len(), 1);
    assert_eq!(surviving[0].line, 12);
    assert_eq!(suppressed.len(), 1);
    assert_eq!(suppressed[0].line, 10);
}

#[test]
fn defer_same_line_different_class_keeps_behavioral_finding() {
    let falcon = vec![finding("/proj/lib/a.dart", 10, "set-state-after-dispose")];
    let analyzer = vec![diag("/proj/lib/a.dart", 10, "avoid_print")];
    let (surviving, suppressed) = defer_to_analyzer(&falcon, &analyzer, false);
    assert_eq!(surviving.len(), 1);
    assert!(suppressed.is_empty());
}

#[test]
fn defer_unused_falcon_finding_to_unused_analyzer_diagnostic() {
    let falcon = vec![finding("/proj/lib/a.dart", 10, "unused-code")];
    let analyzer = vec![diag("/proj/lib/a.dart", 10, "unused_import")];
    let (surviving, suppressed) = defer_to_analyzer(&falcon, &analyzer, false);
    assert!(surviving.is_empty());
    assert_eq!(suppressed.len(), 1);
}

#[test]
fn defer_same_file_different_line_keeps_both() {
    let falcon = vec![finding("/proj/lib/a.dart", 9, "avoid-unused-parameters")];
    let analyzer = vec![diag("/proj/lib/a.dart", 10, "unused_import")];
    let (surviving, suppressed) = defer_to_analyzer(&falcon, &analyzer, false);
    assert_eq!(surviving.len(), 1);
    assert!(suppressed.is_empty());
}

#[test]
fn defer_no_defer_flag_bypasses_suppression() {
    let falcon = vec![finding("/proj/lib/a.dart", 10, "avoid-unused-parameters")];
    let analyzer = vec![diag("/proj/lib/a.dart", 10, "unused_import")];
    let (surviving, suppressed) = defer_to_analyzer(&falcon, &analyzer, true);
    assert_eq!(surviving.len(), 1);
    assert!(suppressed.is_empty());
}

#[test]
fn rule_class_mappings_cover_core_cases() {
    assert_eq!(
        falcon_rule_class("avoid-print-in-production"),
        RuleClass::Style
    );
    assert_eq!(falcon_rule_class("unused-code"), RuleClass::Unused);
    assert_eq!(
        falcon_rule_class("set-state-after-dispose"),
        RuleClass::Behavioral
    );
    assert_eq!(
        falcon_rule_class("avoid-throw-in-catch-block"),
        RuleClass::Behavioral
    );
    assert_eq!(
        falcon_rule_class("avoid-collection-methods-with-unrelated-types"),
        RuleClass::Type
    );
    assert_eq!(
        falcon_rule_class("avoid-missing-enum-constant-in-map"),
        RuleClass::Type
    );
    assert_eq!(
        falcon_rule_class("avoid-hardcoded-credentials"),
        RuleClass::Security
    );
    assert_eq!(analyzer_rule_class("avoid_print"), RuleClass::Style);
    assert_eq!(analyzer_rule_class("unused_import"), RuleClass::Unused);
    assert_eq!(analyzer_rule_class("invalid_assignment"), RuleClass::Type);
    assert_eq!(
        analyzer_rule_class("use_build_context_synchronously"),
        RuleClass::Behavioral
    );
}

#[test]
fn normalize_relative_diagnostic_paths_against_project_root() {
    let project_root = PathBuf::from("/tmp/project");
    let mut diagnostics = vec![
        diag("lib/main.dart", 2, "unused_import"),
        diag("/outside/file.dart", 3, "invalid_assignment"),
    ];

    normalize_diagnostic_paths(&project_root, &mut diagnostics);

    assert_eq!(
        diagnostics[0].file,
        PathBuf::from("/tmp/project/lib/main.dart")
    );
    assert_eq!(diagnostics[1].file, PathBuf::from("/outside/file.dart"));
}

#[test]
fn issue_implements_finding_like_for_deferral() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("lib").join("main.dart");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "void main() {}\n").unwrap();

    let falcon = vec![crate::reporters::Issue {
        rule: "avoid-print-in-production".to_string(),
        message: "print found".to_string(),
        severity: crate::config::Severity::Warning,
        file: file.clone(),
        line: 1,
        column: 1,
    }];
    let analyzer = vec![AnalyzerDiagnostic {
        file,
        line: 1,
        column: 1,
        code: "avoid_print".to_string(),
        severity: "INFO".to_string(),
        message: "avoid print".to_string(),
    }];

    let (surviving, suppressed) = defer_to_analyzer(&falcon, &analyzer, false);

    assert!(surviving.is_empty());
    assert_eq!(suppressed.len(), 1);
    assert_eq!(suppressed[0].rule, "avoid-print-in-production");
}

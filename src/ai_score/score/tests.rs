use super::*;

#[test]
fn convention_findings_say_what_was_scored() {
    let counts = |pairs: &[(&str, usize)]| IssueCounts {
        counts: pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
    };
    let only_commas = score_convention(&counts(&[("prefer-trailing-comma", 8)]), 1);
    assert_eq!(only_commas.score, 100);
    assert!(only_commas
        .findings
        .iter()
        .any(|f| f.contains("not scored")));
    let bools = score_convention(&counts(&[("prefer-named-boolean-parameters", 2)]), 4);
    assert_eq!(bools.score, 90);
    assert!(bools
        .findings
        .iter()
        .any(|f| f.contains("positional boolean")));
    assert!(bools.findings.iter().any(|f| f.starts_with("-10:")));
}

fn counts(pairs: &[(&str, usize)]) -> IssueCounts {
    IssueCounts {
        counts: pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
    }
}

#[test]
fn throw_in_catch_findings_lower_error_handling() {
    let clean = score_error_handling(&counts(&[]));
    let dirty = score_error_handling(&counts(&[("avoid-throw-in-catch-block", 2)]));
    assert!(
        dirty.score < clean.score,
        "{} vs {}",
        dirty.score,
        clean.score
    );
}

#[test]
fn every_rule_the_score_reads_is_registered() {
    let known = crate::rules::all_rule_names();
    // Rule lookups live in both the score root and the dimension scorers.
    let source = [include_str!("../score.rs"), include_str!("dimensions.rs")].concat();
    let mut checked = 0;
    for chunk in source.split("ic.get(\"").skip(1) {
        let name = chunk.split('"').next().unwrap();
        assert!(
            known.iter().any(|k| k == name),
            "score reads unknown rule `{name}`, so it can never count findings"
        );
        checked += 1;
    }
    assert!(checked >= 10, "expected to find the score's rule lookups");
}

fn report_with(rules: &[&str]) -> crate::reporters::AnalysisReport {
    crate::reporters::AnalysisReport {
        issues: rules
            .iter()
            .map(|rule| crate::reporters::Issue {
                rule: rule.to_string(),
                message: String::new(),
                severity: crate::config::Severity::Error,
                file: std::path::PathBuf::from("lib/a.dart"),
                line: 1,
                column: 1,
            })
            .collect(),
        metrics: Vec::new(),
        file_count: 1,
        project_path: None,
    }
}

#[test]
fn hardcoded_credential_caps_readiness() {
    // The site's example: one leaked key, three undisposed controllers, an empty catch.
    let mut rules = vec!["avoid-hardcoded-credentials", "avoid-empty-catch"];
    rules.extend(["ensure-dispose-lifecycle"; 3]);
    let mut report = report_with(&rules);
    report.file_count = 5;
    let score = score_from_report(&report).unwrap();
    assert!(
        score.overall >= 85,
        "fixture should score 85+, got {}",
        score.overall
    );
    assert_eq!(score.hardcoded_credentials, 1);
    assert_eq!(score.readiness(), Readiness::NeedsImprovement);
}

#[test]
fn readiness_follows_score_without_credentials() {
    let clean = score_from_report(&report_with(&[])).unwrap();
    assert_eq!(clean.readiness(), Readiness::ProductionReady);
    let mut middling = clean.clone();
    middling.overall = 75;
    assert_eq!(middling.readiness(), Readiness::NearProductionReady);
    middling.overall = 60;
    assert_eq!(middling.readiness(), Readiness::NeedsImprovement);
}

#[test]
fn stored_scores_without_credential_count_still_load() {
    let mut json = serde_json::to_value(score_from_report(&report_with(&[])).unwrap()).unwrap();
    json.as_object_mut()
        .unwrap()
        .remove("hardcoded_credentials");
    let score: AiCodeScore = serde_json::from_value(json).unwrap();
    assert_eq!(score.hardcoded_credentials, 0);
}

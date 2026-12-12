use super::*;
use std::fs;
use tempfile::TempDir;

// ─── L10nSeverity impl methods ───────────────────────────────────────────

// ─── find_arb_files ───────────────────────────────────────────────────────

// ─── parse_arb_file ───────────────────────────────────────────────────────

// ─── extract_placeholders ─────────────────────────────────────────────────

// ─── find_dart_files ─────────────────────────────────────────────────────

// ─── find_keys_in_content / find_used_keys ───────────────────────────────

// ─── identify_template_file ───────────────────────────────────────────────

mod part2;

#[test]
fn identify_template_file_base_locale_is_accepted() -> Result<()> {
    let dir = TempDir::new()?;
    let base_path = dir.path().join("strings.arb"); // no underscore → "base"
    fs::write(&base_path, r#"{"k": "v"}"#)?;
    let arbs = vec![parse_arb_file(&base_path)?];
    let template = identify_template_file(&arbs).expect("should find template");
    assert_eq!(template.locale, "base");
    Ok(())
}

// ─── analyze_l10n_coverage ────────────────────────────────────────────────

#[test]
fn analyze_l10n_coverage_no_arb_files_returns_error() {
    let dir = TempDir::new().unwrap();
    let result = analyze_l10n_coverage(dir.path());
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("No ARB files"));
}

#[test]
fn audit_l10n_without_localization_is_nothing_to_check() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("pubspec.yaml"), "name: app\n").unwrap();
    assert!(matches!(
        audit_l10n(dir.path()).unwrap(),
        L10nAudit::NothingToCheck
    ));
}

#[test]
fn audit_l10n_arb_project_reports_arb_format() -> Result<()> {
    let dir = TempDir::new()?;
    fs::write(dir.path().join("app_en.arb"), r#"{"hello": "Hello"}"#)?;
    fs::write(dir.path().join("app_fr.arb"), r#"{"hello": "Bonjour"}"#)?;
    match audit_l10n(dir.path())? {
        L10nAudit::Report {
            report,
            format,
            notes,
        } => {
            assert_eq!(format, "ARB");
            assert!(notes.is_empty());
            assert_eq!(report.template_locale, "en");
            assert_eq!(report.locales.len(), 1);
        }
        other => panic!("expected a report, got {other:?}"),
    }
    Ok(())
}

#[test]
fn analyze_l10n_coverage_only_unparseable_arbs_returns_error() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("app_en.arb"), "not json").unwrap();
    let result = analyze_l10n_coverage(dir.path());
    assert!(result.is_err());
}

#[test]
fn analyze_l10n_coverage_single_template_no_locales() -> Result<()> {
    let dir = TempDir::new()?;
    let l10n_dir = dir.path().join("lib").join("l10n");
    fs::create_dir_all(&l10n_dir)?;
    fs::write(
        l10n_dir.join("app_en.arb"),
        r#"{"hello": "Hello", "bye": "Bye"}"#,
    )?;

    let report = analyze_l10n_coverage(dir.path())?;
    assert_eq!(report.template_locale, "en");
    assert_eq!(report.template_key_count, 2);
    assert!(report.locales.is_empty());
    Ok(())
}

#[test]
fn analyze_l10n_coverage_detects_missing_keys() -> Result<()> {
    let dir = TempDir::new()?;
    let l10n_dir = dir.path().join("lib").join("l10n");
    fs::create_dir_all(&l10n_dir)?;

    // Template with 3 keys
    fs::write(
        l10n_dir.join("app_en.arb"),
        r#"{"greeting": "Hello", "farewell": "Bye", "title": "App"}"#,
    )?;
    // French is missing "title"
    fs::write(
        l10n_dir.join("app_fr.arb"),
        r#"{"greeting": "Bonjour", "farewell": "Au revoir"}"#,
    )?;

    let report = analyze_l10n_coverage(dir.path())?;
    let fr = report.locales.iter().find(|l| l.locale == "fr").unwrap();
    assert!(fr.missing_keys.contains(&"title".to_string()));
    assert!(report
        .issues
        .iter()
        .any(|i| i.category == "Missing" && i.locale == "fr"));
    Ok(())
}

#[test]
fn analyze_l10n_coverage_detects_extra_keys() -> Result<()> {
    let dir = TempDir::new()?;
    let l10n_dir = dir.path().join("lib").join("l10n");
    fs::create_dir_all(&l10n_dir)?;

    fs::write(l10n_dir.join("app_en.arb"), r#"{"greeting": "Hello"}"#)?;
    // German has an extra key not in template
    fs::write(
        l10n_dir.join("app_de.arb"),
        r#"{"greeting": "Hallo", "extra_key": "Zusatz"}"#,
    )?;

    let report = analyze_l10n_coverage(dir.path())?;
    let de = report.locales.iter().find(|l| l.locale == "de").unwrap();
    assert!(de.extra_keys.contains(&"extra_key".to_string()));
    assert!(report
        .issues
        .iter()
        .any(|i| i.category == "Extra" && i.locale == "de"));
    Ok(())
}

#[test]
fn analyze_l10n_coverage_detects_empty_translations() -> Result<()> {
    let dir = TempDir::new()?;
    let l10n_dir = dir.path().join("lib").join("l10n");
    fs::create_dir_all(&l10n_dir)?;

    fs::write(l10n_dir.join("app_en.arb"), r#"{"greeting": "Hello"}"#)?;
    fs::write(l10n_dir.join("app_es.arb"), r#"{"greeting": ""}"#)?;

    let report = analyze_l10n_coverage(dir.path())?;
    let es = report.locales.iter().find(|l| l.locale == "es").unwrap();
    assert!(es.empty_values.contains(&"greeting".to_string()));
    assert!(report
        .issues
        .iter()
        .any(|i| i.category == "Empty" && i.locale == "es"));
    Ok(())
}

#[test]
fn analyze_l10n_coverage_detects_placeholder_mismatches() -> Result<()> {
    let dir = TempDir::new()?;
    let l10n_dir = dir.path().join("lib").join("l10n");
    fs::create_dir_all(&l10n_dir)?;

    // Template has {name} placeholder
    fs::write(
        l10n_dir.join("app_en.arb"),
        r#"{"greeting": "Hello {name}"}"#,
    )?;
    // Japanese translation lacks the placeholder
    fs::write(l10n_dir.join("app_ja.arb"), r#"{"greeting": "こんにちは"}"#)?;

    let report = analyze_l10n_coverage(dir.path())?;
    let ja = report.locales.iter().find(|l| l.locale == "ja").unwrap();
    assert!(ja.placeholder_mismatches.contains(&"greeting".to_string()));
    assert!(report
        .issues
        .iter()
        .any(|i| i.category == "Placeholder" && i.locale == "ja"));
    Ok(())
}

#[test]
fn analyze_l10n_coverage_detects_unused_keys() -> Result<()> {
    let dir = TempDir::new()?;
    let l10n_dir = dir.path().join("lib").join("l10n");
    fs::create_dir_all(&l10n_dir)?;

    fs::write(
        l10n_dir.join("app_en.arb"),
        r#"{"usedKey": "Used", "neverUsed": "Ghost"}"#,
    )?;
    fs::write(
        l10n_dir.join("app_fr.arb"),
        r#"{"usedKey": "Utilisé", "neverUsed": "Fantôme"}"#,
    )?;

    // Dart file only references usedKey
    let lib_dir = dir.path().join("lib");
    fs::write(lib_dir.join("main.dart"), "context.l10n.usedKey;")?;

    let report = analyze_l10n_coverage(dir.path())?;
    assert!(report.unused_keys.contains(&"neverUsed".to_string()));
    assert!(report
        .issues
        .iter()
        .any(|i| i.category == "Unused" && i.key == "neverUsed"));
    Ok(())
}

#[test]
fn analyze_l10n_coverage_score_decreases_with_issues() -> Result<()> {
    let dir = TempDir::new()?;
    let l10n_dir = dir.path().join("lib").join("l10n");
    fs::create_dir_all(&l10n_dir)?;

    // Template with several keys
    fs::write(
        l10n_dir.join("app_en.arb"),
        r#"{"k1":"v1","k2":"v2","k3":"v3","k4":"v4","k5":"v5"}"#,
    )?;
    // French is missing all 5 keys → 5 Errors × 10 = 50 deductions
    fs::write(l10n_dir.join("app_fr.arb"), r#"{}"#)?;

    let report = analyze_l10n_coverage(dir.path())?;
    assert!(
        report.score < 100,
        "score should drop below 100 when there are errors"
    );
    Ok(())
}

#[test]
fn analyze_l10n_coverage_overall_coverage_pct_computed() -> Result<()> {
    let dir = TempDir::new()?;
    let l10n_dir = dir.path().join("lib").join("l10n");
    fs::create_dir_all(&l10n_dir)?;

    fs::write(
        l10n_dir.join("app_en.arb"),
        r#"{"a":"1","b":"2","c":"3","d":"4"}"#,
    )?;
    // Spanish has 2 of 4 keys
    fs::write(l10n_dir.join("app_es.arb"), r#"{"a":"uno","b":"dos"}"#)?;

    let report = analyze_l10n_coverage(dir.path())?;
    assert!(report.overall_coverage_pct > 0.0);
    assert!(report.overall_coverage_pct <= 100.0);
    Ok(())
}

// ─── write_l10n_html_report ───────────────────────────────────────────────

#[test]
fn write_l10n_html_report_creates_file_with_html_content() -> Result<()> {
    let dir = TempDir::new()?;
    let out_path = dir.path().join("report.html");

    let report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 5,
        locales: vec![],
        unused_keys: vec![],
        overall_coverage_pct: 100.0,
        score: 100,
        issues: vec![],
    };

    write_l10n_html_report(&report, &out_path)?;

    assert!(out_path.exists(), "HTML file should be created");
    let content = fs::read_to_string(&out_path)?;
    assert!(content.contains("<!DOCTYPE html>"));
    assert!(content.contains("Localization Coverage Report"));
    Ok(())
}

#[test]
fn write_l10n_html_report_returns_error_for_invalid_path() {
    let report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 0,
        locales: vec![],
        unused_keys: vec![],
        overall_coverage_pct: 0.0,
        score: 100,
        issues: vec![],
    };
    let bad_path = PathBuf::from("/nonexistent_dir/sub/report.html");
    assert!(write_l10n_html_report(&report, &bad_path).is_err());
}

// ─── generate_html_report (edge cases) ───────────────────────────────────

#[test]
fn generate_html_report_excellent_coverage_class() {
    let report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 10,
        locales: vec![LocaleReport {
            locale: "de".to_string(),
            file: PathBuf::from("app_de.arb"),
            total_keys: 10,
            missing_keys: vec![],
            extra_keys: vec![],
            empty_values: vec![],
            placeholder_mismatches: vec![],
            coverage_pct: 100.0,
        }],
        unused_keys: vec![],
        overall_coverage_pct: 100.0,
        score: 100,
        issues: vec![],
    };
    let html = generate_html_report(&report);
    assert!(html.contains("progress-excellent"));
    assert!(html.contains("100.0%"));
}

#[test]
fn generate_html_report_poor_coverage_class() {
    let report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 10,
        locales: vec![LocaleReport {
            locale: "zh".to_string(),
            file: PathBuf::from("app_zh.arb"),
            total_keys: 3,
            missing_keys: vec!["a".to_string(), "b".to_string()],
            extra_keys: vec![],
            empty_values: vec![],
            placeholder_mismatches: vec![],
            coverage_pct: 30.0,
        }],
        unused_keys: vec![],
        overall_coverage_pct: 30.0,
        score: 60,
        issues: vec![],
    };
    let html = generate_html_report(&report);
    assert!(html.contains("progress-poor"));
    assert!(html.contains("30.0%"));
}

#[test]
fn generate_html_report_good_coverage_class() {
    let report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 10,
        locales: vec![LocaleReport {
            locale: "pt".to_string(),
            file: PathBuf::from("app_pt.arb"),
            total_keys: 9,
            missing_keys: vec!["one".to_string()],
            extra_keys: vec![],
            empty_values: vec![],
            placeholder_mismatches: vec![],
            coverage_pct: 90.0,
        }],
        unused_keys: vec![],
        overall_coverage_pct: 90.0,
        score: 90,
        issues: vec![],
    };
    let html = generate_html_report(&report);
    assert!(html.contains("progress-good"));
}

#[test]
fn generate_html_report_includes_issues_section() {
    let report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 2,
        locales: vec![],
        unused_keys: vec![],
        overall_coverage_pct: 0.0,
        score: 90,
        issues: vec![L10nIssue {
            severity: L10nSeverity::Error,
            category: "Missing".to_string(),
            locale: "fr".to_string(),
            key: "someKey".to_string(),
            detail: "Key is missing in fr".to_string(),
            suggestion: "Add the translation".to_string(),
        }],
    };
    let html = generate_html_report(&report);
    assert!(html.contains("Issues"));
    assert!(html.contains("someKey"));
    assert!(html.contains("Missing"));
}

#[test]
fn generate_html_report_includes_unused_keys_section() {
    let unused: Vec<String> = (0..25).map(|i| format!("unusedKey{}", i)).collect();
    let report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 30,
        locales: vec![],
        unused_keys: unused.clone(),
        overall_coverage_pct: 0.0,
        score: 50,
        issues: vec![],
    };
    let html = generate_html_report(&report);
    assert!(html.contains("Unused Keys"));
    // Shows first 20; more than 20 triggers the "... and X more" line
    assert!(html.contains("more unused keys"));
    let _ = unused; // suppress unused warning
}

#[test]
fn generate_html_report_issues_more_than_ten_shows_overflow() {
    let issues: Vec<L10nIssue> = (0..12)
        .map(|i| L10nIssue {
            severity: L10nSeverity::Warning,
            category: "Extra".to_string(),
            locale: "fr".to_string(),
            key: format!("key{}", i),
            detail: "extra key".to_string(),
            suggestion: "remove it".to_string(),
        })
        .collect();

    let report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 5,
        locales: vec![],
        unused_keys: vec![],
        overall_coverage_pct: 0.0,
        score: 40,
        issues,
    };
    let html = generate_html_report(&report);
    assert!(html.contains("more issues"));
}

#[test]
fn generate_html_report_score_quality_excellent() {
    let report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 5,
        locales: vec![LocaleReport {
            locale: "fr".to_string(),
            file: PathBuf::from("app_fr.arb"),
            total_keys: 5,
            missing_keys: vec![],
            extra_keys: vec![],
            empty_values: vec![],
            placeholder_mismatches: vec![],
            coverage_pct: 97.0,
        }],
        unused_keys: vec![],
        overall_coverage_pct: 97.0,
        score: 100,
        issues: vec![],
    };
    let html = generate_html_report(&report);
    assert!(html.contains("excellent"));
}

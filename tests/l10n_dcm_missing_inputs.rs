//! Regression tests: `x l10n-coverage` and `x migrate-from-dcm` on projects
//! that lack their expected input should say so and exit 0, while real
//! problems (missing paths, unreadable or invalid files) still fail.

use falcon::l10n_coverage::{audit_l10n, L10nAudit};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn falcon(cwd: &Path, args: &[&str]) -> (Output, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_falcon"))
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .args(args)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output, text)
}

fn plain_project() -> TempDir {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        "pubspec.yaml",
        "name: shop\ndependencies:\n  flutter:\n    sdk: flutter\n  provider: any\n",
    );
    write(dir.path(), "lib/main.dart", "void main() {}\n");
    dir
}

// ─── l10n-coverage ──────────────────────────────────────────────────────────

#[test]
fn l10n_coverage_without_localization_reports_nothing_to_check() {
    let dir = plain_project();
    let (out, text) = falcon(dir.path(), &["x", "l10n-coverage", "."]);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("No localization found"), "{text}");
    assert!(text.contains("Nothing to check"), "{text}");
    assert!(!dir.path().join("falcon-l10n-report.html").exists());
}

#[test]
fn l10n_coverage_missing_path_still_fails() {
    let dir = plain_project();
    let (out, text) = falcon(dir.path(), &["x", "l10n-coverage", "does-not-exist"]);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("path does not exist"), "{text}");
}

#[test]
fn l10n_coverage_checks_slang_json_against_base_locale() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        "pubspec.yaml",
        "name: send\ndependencies:\n  slang: 4.19.0\n  slang_flutter: 4.19.0\n",
    );
    write(
        dir.path(),
        "build.yaml",
        "targets:\n  $default:\n    builders:\n      slang_build_runner:\n        options:\n          base_locale: en\n          input_directory: assets/i18n\n          input_file_pattern: .json\n",
    );
    write(
        dir.path(),
        "assets/i18n/en.json",
        r#"{"appName": "Send", "general": {"accept": "Accept", "files": "{n} files"},
            "minutes(plural, param=m)": {"one": "1 minute", "other": "{m} minutes"}}"#,
    );
    write(
        dir.path(),
        "assets/i18n/de.json",
        r#"{"appName": "Send", "general": {"accept": "Akzeptieren", "files": "{n} Dateien"},
            "minutes(plural, param=m)": {"one": "1 Minute", "other": "{m} Minuten"}}"#,
    );
    write(
        dir.path(),
        "assets/i18n/ja.json",
        r#"{"appName": "Send", "general": {"files": "{count} ファイル"},
            "minutes(plural, param=m)": {"other": "{m} 分"}}"#,
    );
    write(
        dir.path(),
        "assets/i18n/_missing_translations_ja.json",
        "{}",
    );
    write(dir.path(), "lib/gen/strings_de.g.dart", "// generated\n");

    let L10nAudit::Report {
        report,
        format,
        notes,
    } = audit_l10n(dir.path()).unwrap()
    else {
        panic!("expected a report");
    };
    assert_eq!(format, "slang JSON");
    assert!(notes.iter().any(|n| n.contains("Unused-key detection")));
    assert_eq!(report.template_locale, "en");
    assert_eq!(report.template_key_count, 4);
    let de = report.locales.iter().find(|l| l.locale == "de").unwrap();
    assert!(de.missing_keys.is_empty() && de.placeholder_mismatches.is_empty());
    let ja = report.locales.iter().find(|l| l.locale == "ja").unwrap();
    assert_eq!(ja.missing_keys, ["general.accept"]);
    assert_eq!(ja.placeholder_mismatches, ["general.files"]);
    assert!(report.unused_keys.is_empty());

    let (out, text) = falcon(dir.path(), &["x", "l10n-coverage", ".", "--no-html"]);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("Format: slang JSON"), "{text}");
    assert!(text.contains("general.accept"), "{text}");
}

#[test]
fn l10n_coverage_checks_easy_localization_json() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        "pubspec.yaml",
        "name: notes\ndependencies:\n  easy_localization: ^3.0.2\n",
    );
    write(
        dir.path(),
        "assets/translations/en-US.json",
        r#"{"title": "Notes", "menu": {"open": "Open", "close": "Close"}}"#,
    );
    write(
        dir.path(),
        "assets/translations/fr-FR.json",
        r#"{"title": "Notes", "menu": {"open": "Ouvrir"}, "legacy": "Ancien"}"#,
    );

    let L10nAudit::Report { report, format, .. } = audit_l10n(dir.path()).unwrap() else {
        panic!("expected a report");
    };
    assert_eq!(format, "easy_localization JSON");
    assert_eq!(report.template_locale, "en-US");
    let fr = &report.locales[0];
    assert_eq!(fr.locale, "fr-FR");
    assert_eq!(fr.missing_keys, ["menu.close"]);
    assert_eq!(fr.extra_keys, ["legacy"]);

    let out_path = dir.path().join("report.html");
    let (out, text) = falcon(
        dir.path(),
        &["x", "l10n-coverage", ".", "-o", out_path.to_str().unwrap()],
    );
    assert!(out.status.success(), "{text}");
    assert!(out_path.exists());
}

#[test]
fn l10n_coverage_names_unsupported_easy_localization_setup() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        "pubspec.yaml",
        "name: notes\ndependencies:\n  easy_localization: ^3.0.2\n",
    );
    write(dir.path(), "assets/translations/langs.csv", "key,en\na,A\n");
    let (out, text) = falcon(dir.path(), &["x", "l10n-coverage", "."]);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("Detected easy_localization"), "{text}");
    assert!(text.contains("Nothing was checked"), "{text}");
    assert!(!dir.path().join("falcon-l10n-report.html").exists());
}

#[test]
fn l10n_coverage_arb_projects_are_unchanged() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "lib/l10n/app_en.arb", r#"{"hello": "Hello"}"#);
    write(dir.path(), "lib/l10n/app_fr.arb", r#"{"hello": "Bonjour"}"#);
    write(
        dir.path(),
        "lib/main.dart",
        "f(c) => AppLocalizations.of(c)?.hello;\n",
    );
    let (out, text) = falcon(dir.path(), &["x", "l10n-coverage", ".", "--no-html"]);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("Template Locale: en | Keys: 1"), "{text}");
    assert!(!text.contains("Format:"), "{text}");
}

// ─── migrate-from-dcm ───────────────────────────────────────────────────────

#[test]
fn migrate_from_dcm_without_analysis_options_has_nothing_to_migrate() {
    let dir = plain_project();
    let (out, text) = falcon(dir.path(), &["x", "migrate-from-dcm"]);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("No DCM configuration to migrate"), "{text}");
    assert!(!dir.path().join("falcon.yaml").exists());

    let (out, text) = falcon(
        dir.path(),
        &["x", "migrate-from-dcm", dir.path().to_str().unwrap()],
    );
    assert!(out.status.success(), "{text}");
    assert!(text.contains("no analysis_options.yaml"), "{text}");
}

#[test]
fn migrate_from_dcm_without_dcm_section_does_not_write_falcon_yaml() {
    let dir = plain_project();
    write(
        dir.path(),
        "analysis_options.yaml",
        "include: package:flutter_lints/flutter.yaml\nanalyzer:\n  exclude:\n    - build/**\n",
    );
    write(dir.path(), "falcon.yaml", "rules: [avoid-dynamic]\n");
    let (out, text) = falcon(dir.path(), &["x", "migrate-from-dcm"]);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains("no dart_code_metrics or dcm section"),
        "{text}"
    );
    let kept = fs::read_to_string(dir.path().join("falcon.yaml")).unwrap();
    assert_eq!(kept, "rules: [avoid-dynamic]\n");
}

#[test]
fn migrate_from_dcm_reads_dcm_key() {
    let dir = plain_project();
    write(
        dir.path(),
        "analysis_options.yaml",
        "dcm:\n  rules:\n    - avoid-dynamic\n    - some-unknown-rule\n",
    );
    let (out, text) = falcon(dir.path(), &["x", "migrate-from-dcm"]);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("1 rules mapped"), "{text}");
    let yaml = fs::read_to_string(dir.path().join("falcon.yaml")).unwrap();
    assert!(yaml.contains("avoid-dynamic"), "{yaml}");
}

#[test]
fn migrate_from_dcm_missing_path_still_fails() {
    let dir = plain_project();
    let (out, text) = falcon(dir.path(), &["x", "migrate-from-dcm", "no/such/dir"]);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("path does not exist"), "{text}");
}

#[test]
fn migrate_from_dcm_invalid_yaml_still_fails() {
    let dir = plain_project();
    write(
        dir.path(),
        "analysis_options.yaml",
        "dart_code_metrics: [unclosed\n",
    );
    let (out, text) = falcon(dir.path(), &["x", "migrate-from-dcm"]);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("Invalid YAML"), "{text}");
}

#[cfg(unix)]
#[test]
fn migrate_from_dcm_unreadable_file_still_fails() {
    use std::os::unix::fs::PermissionsExt;
    let dir = plain_project();
    let options = dir.path().join("analysis_options.yaml");
    write(dir.path(), "analysis_options.yaml", "dcm:\n  rules: []\n");
    fs::set_permissions(&options, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_to_string(&options).is_ok() {
        return; // running as root: permissions can't make the file unreadable
    }
    let (out, text) = falcon(dir.path(), &["x", "migrate-from-dcm"]);
    fs::set_permissions(&options, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("Cannot read"), "{text}");
}

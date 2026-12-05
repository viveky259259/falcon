//! CLI contract for the project and platform checks (`check-assets`,
//! `check-a11y`, `check-pods`, `check-platform-deps` and the `falcon x`
//! project checks): bad paths fail loudly, and `--format sarif` is SARIF.

use std::process::Command;
use tempfile::TempDir;

fn falcon() -> Command {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
}

const PROJECT_CHECKS: &[&[&str]] = &[
    &["check-assets"],
    &["check-a11y"],
    &["check-pods"],
    &["check-platform-deps"],
    &["x", "check-dependencies"],
    &["x", "check-promoted-deps"],
    &["x", "check-unused-l10n"],
    &["x", "check-platform"],
    &["x", "check-codegen"],
];

#[test]
fn project_checks_reject_a_missing_path() {
    let tmp = TempDir::new().unwrap();
    let missing = tmp.path().join("no-such-project");
    for args in PROJECT_CHECKS {
        let output = falcon().args(*args).arg(&missing).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{args:?} stderr: {stderr}");
        assert!(
            stderr.contains("Path does not exist"),
            "{args:?} stderr: {stderr}"
        );
    }
}

#[test]
fn project_checks_reject_a_file_path() {
    let tmp = TempDir::new().unwrap();
    let file = tmp.path().join("pubspec.yaml");
    std::fs::write(&file, "name: app\n").unwrap();
    for args in PROJECT_CHECKS {
        let output = falcon().args(*args).arg(&file).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}");
    }
}

#[test]
fn preflight_sarif_format_emits_sarif_without_fallback_warning() {
    let tmp = TempDir::new().unwrap();
    std::fs::write(
        tmp.path().join("pubspec.yaml"),
        "name: app\nflutter:\n  assets:\n    - assets/missing.png\n",
    )
    .unwrap();
    let output = falcon()
        .arg("check-assets")
        .arg(tmp.path())
        .args(["--format", "sarif"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("not yet implemented"), "stderr: {stderr}");
    let sarif: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(sarif["version"], "2.1.0");
    let result = &sarif["runs"][0]["results"][0];
    assert_eq!(result["ruleId"], "assets/missing-file");
    assert_eq!(
        result["locations"][0]["physicalLocation"]["region"]["startLine"],
        4
    );
}

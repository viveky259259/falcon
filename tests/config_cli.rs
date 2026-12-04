//! CLI regressions for the configuration commands (`falcon x validate`,
//! `init`, `baseline`, `preset`, `suppress`, `self-tune`, `update`).

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn falcon(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args(args)
        .env_remove("FALCON_STRICT_CONFIG")
        .output()
        .expect("run falcon")
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().unwrap();
    fs::write(dir.path().join("pubspec.yaml"), "name: qa_app\n").unwrap();
    fs::create_dir_all(dir.path().join("lib")).unwrap();
    fs::write(
        dir.path().join("lib/main.dart"),
        "void main() {\n  dynamic x = 5;\n  print(x);\n}\n",
    )
    .unwrap();
    dir
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn validate_rejects_a_missing_path() {
    let dir = tempfile::TempDir::new().unwrap();
    let missing = dir.path().join("nope");
    let out = falcon(&["x", "validate", s(&missing)]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(!text(&out).contains("is valid"), "{}", text(&out));
}

#[test]
fn validate_does_not_call_an_absent_config_valid() {
    let dir = project();
    let out = falcon(&["x", "validate", s(dir.path())]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("no falcon.yaml"), "{}", text(&out));
}

#[test]
fn validate_accepts_the_config_file_itself() {
    let dir = project();
    let file = dir.path().join("falcon.yaml");
    fs::write(&file, "rules:\n  - avoid-dynamics\n").unwrap();
    let out = falcon(&["x", "validate", s(&file)]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("avoid-dynamic"), "{}", text(&out));
}

#[test]
fn project_commands_name_a_missing_or_file_path_clearly() {
    let dir = project();
    let missing = dir.path().join("nope");
    let file = dir.path().join("lib/main.dart");
    let cases: Vec<Vec<&str>> = vec![
        vec!["x", "init", s(&missing)],
        vec!["x", "baseline", "create", s(&file)],
        vec!["x", "self-tune", s(&file)],
        vec!["x", "preset", "apply", "strict", s(&missing)],
        vec!["x", "suppress", "list", s(&missing)],
        vec!["x", "suppress", "stats", s(&missing)],
        vec![
            "x",
            "suppress",
            "add",
            "--rule",
            "avoid-dynamic",
            "--file",
            "lib/main.dart",
            "--reason",
            "r",
            "--path",
            s(&missing),
        ],
    ];
    for args in cases {
        let out = falcon(&args);
        let msg = text(&out);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {msg}");
        assert!(
            msg.contains("does not exist") || msg.contains("is not a directory"),
            "{args:?}: {msg}"
        );
    }
    assert!(
        !missing.exists(),
        "nothing may be created at a missing path"
    );
}

#[test]
fn suppress_add_rejects_line_zero_and_says_it_does_not_hide_findings() {
    let dir = project();
    let base = [
        "x",
        "suppress",
        "add",
        "--rule",
        "avoid-dynamic",
        "--file",
        "lib/main.dart",
        "--reason",
        "r",
        "--path",
        s(dir.path()),
    ];
    let mut zero = base.to_vec();
    zero.extend(["--line", "0"]);
    let out = falcon(&zero);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));

    let mut ok = base.to_vec();
    ok.extend(["--line", "2"]);
    let out = falcon(&ok);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("does not hide"), "{}", text(&out));
}

#[test]
fn update_list_and_version_conflict() {
    let out = falcon(&["x", "update", "--list", "--version", "0.1.0"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("cannot be used with"), "{}", text(&out));
}

/// With neither `gh` nor `curl` reachable the release list can't be
/// fetched; that must fail the command rather than exit 0.
#[cfg(unix)]
#[test]
fn update_list_fails_when_releases_cannot_be_fetched() {
    let empty = tempfile::TempDir::new().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args(["x", "update", "--list"])
        .env("PATH", empty.path())
        .output()
        .expect("run falcon");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
}

#[test]
fn hints_use_the_current_command_spelling() {
    let out = falcon(&["x", "explain", "no-such-rule"]);
    assert!(
        text(&out).contains("falcon x explain list"),
        "{}",
        text(&out)
    );
    let out = falcon(&["x", "preset", "show", "no-such-preset"]);
    assert!(
        text(&out).contains("falcon x preset list"),
        "{}",
        text(&out)
    );
}

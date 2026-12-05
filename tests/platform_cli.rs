//! CLI behaviour of the `falcon x enterprise`, `cloud` and `certify` commands.

use std::path::Path;
use std::process::{Command, Output};

fn falcon(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args(args)
        .output()
        .expect("run falcon")
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn enterprise_commands_reject_a_missing_path_without_creating_it() {
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("typo");
    for sub in ["init", "check", "compliance", "audit"] {
        let out = falcon(&["x", "enterprise", sub, s(&missing)]);
        assert_eq!(out.status.code(), Some(1), "enterprise {sub}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("does not exist"), "{sub}: {stderr}");
        assert!(!missing.exists(), "enterprise {sub} created {missing:?}");
    }
}

#[test]
fn cloud_commands_reject_a_missing_root_without_creating_it() {
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("typo");
    let project = tmp.path();
    let cases: [Vec<&str>; 3] = [
        vec!["x", "cloud", "init", "--team", "T", s(&missing)],
        vec!["x", "cloud", "dashboard", s(&missing)],
        vec![
            "x",
            "cloud",
            "add-project",
            "--name",
            "a",
            "--project-path",
            s(project),
            s(&missing),
        ],
    ];
    for args in cases {
        let out = falcon(&args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(!missing.exists(), "{args:?} created {missing:?}");
    }
}

#[test]
fn cloud_add_project_rejects_a_missing_project_path() {
    let root = tempfile::tempdir().unwrap();
    let out = falcon(&[
        "x",
        "cloud",
        "add-project",
        "--name",
        "ghost",
        "--project-path",
        s(&root.path().join("nope")),
        s(root.path()),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("does not exist"));
}

#[test]
fn cloud_dashboard_finds_a_relative_project_from_another_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("team");
    let app = tmp.path().join("app");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(app.join("lib")).unwrap();
    std::fs::write(app.join("lib/main.dart"), "void main() {}\n").unwrap();

    // Register "../app" from inside the config root...
    let out = Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args([
            "x",
            "cloud",
            "add-project",
            "--name",
            "app",
            "--project-path",
            "../app",
            ".",
        ])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");

    // ...then render the dashboard from elsewhere.
    let out = Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args(["x", "cloud", "dashboard", s(&root)])
        .current_dir(tmp.path().parent().unwrap())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.contains("unavailable"), "{stdout}");
}

#[test]
fn certify_reports_a_missing_path() {
    let tmp = tempfile::tempdir().unwrap();
    let out = falcon(&["x", "certify", s(&tmp.path().join("nope"))]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("does not exist"));
}

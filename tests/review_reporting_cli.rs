//! Regression tests for the review, comparison and reporting commands.

use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output};

fn falcon_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap_or_else(|e| panic!("failed to run git {:?}: {}", args, e));
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
}

fn temp_git_repo() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init"]);
    git(
        repo.path(),
        &["config", "user.email", "falcon@example.test"],
    );
    git(repo.path(), &["config", "user.name", "Falcon Test"]);
    repo
}

fn commit_all(root: &Path, message: &str) {
    git(root, &["add", "."]);
    git(root, &["commit", "-m", message]);
}

fn write_project(root: &Path) {
    fs::create_dir_all(root.join("lib")).unwrap();
    fs::write(root.join("pubspec.yaml"), "name: demo\n").unwrap();
    fs::write(root.join("lib/main.dart"), "void main() {}\n").unwrap();
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|e| panic!("invalid json: {e}\nstdout:\n{}", stdout(output)))
}

#[test]
fn review_finds_changes_in_a_package_inside_a_larger_repo() {
    let repo = temp_git_repo();
    let package = repo.path().join("packages/app");
    write_project(&package);
    commit_all(repo.path(), "initial");
    fs::write(
        package.join("lib/helper.dart"),
        "void helper() {\n  dynamic value = 1;\n  print(value);\n}\n",
    )
    .unwrap();
    commit_all(repo.path(), "add helper");

    let output = falcon_cmd()
        .args(["review", package.to_str().unwrap(), "--format", "json"])
        .output()
        .unwrap();

    let report = json(&output);
    assert_eq!(report["summary"]["files_analyzed"], 1, "{report}");
    assert!(
        report["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["file"] == "lib/helper.dart"),
        "{report}"
    );
}

#[test]
fn review_thorough_adds_review_observations() {
    let repo = temp_git_repo();
    write_project(repo.path());
    commit_all(repo.path(), "initial");
    fs::write(
        repo.path().join("lib/bad.dart"),
        "class bad_name {\n  void run() {}\n}\n",
    )
    .unwrap();
    commit_all(repo.path(), "add class");

    let rules = |strictness: &str| -> Vec<String> {
        let output = falcon_cmd()
            .args([
                "review",
                repo.path().to_str().unwrap(),
                "--format",
                "json",
                "--strictness",
                strictness,
            ])
            .output()
            .unwrap();
        json(&output)["issues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|issue| issue["rule"].as_str().unwrap().to_string())
            .collect()
    };

    assert!(!rules("standard").iter().any(|r| r.starts_with("review-")));
    assert!(
        rules("thorough")
            .iter()
            .any(|r| r == "review-naming-convention"),
        "{:?}",
        rules("thorough")
    );
}

#[test]
fn review_outside_a_git_repository_reports_it_plainly() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path());

    let output = falcon_cmd()
        .args(["review", dir.path().to_str().unwrap()])
        .env("GIT_CEILING_DIRECTORIES", dir.path().parent().unwrap())
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(err.contains("not inside a git repository"), "{err}");
    assert!(!err.contains("usage: git diff"), "{err}");
}

#[test]
fn pr_comment_rejects_a_partial_target() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path());
    // An empty PATH: nothing can be posted even if validation regressed.
    let empty_bin = tempfile::tempdir().unwrap();

    let output = falcon_cmd()
        .args(["pr-comment", dir.path().to_str().unwrap(), "--owner", "o"])
        .env("PATH", empty_bin.path())
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("--owner, --repo and --pr must be given together"),
        "{}",
        stderr(&output)
    );
}

/// Accept one HTTP request on a local port and return its body.
fn one_shot_listener() -> (String, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/hook", listener.local_addr().unwrap());
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = stream.read(&mut buf).unwrap();
            data.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&data).to_string();
            if let Some(head_end) = text.find("\r\n\r\n") {
                let length = text[..head_end]
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if data.len() >= head_end + 4 + length {
                    stream
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                        .unwrap();
                    return text[head_end + 4..].to_string();
                }
            }
            if n == 0 {
                return String::new();
            }
        }
    });
    (url, handle)
}

#[test]
fn export_webhook_posts_to_the_given_url_with_the_project_name() {
    let parent = tempfile::tempdir().unwrap();
    let project = parent.path().join("shop_app");
    write_project(&project);
    let (url, server) = one_shot_listener();

    let output = falcon_cmd()
        .current_dir(&project)
        .args([
            "x",
            "export",
            ".",
            "--format",
            "webhook",
            "--webhook-url",
            &url,
        ])
        .env_remove("FALCON_WEBHOOK_SECRET")
        .output()
        .unwrap();

    assert!(output.status.success(), "{}", stderr(&output));
    let body: Value = serde_json::from_str(&server.join().unwrap()).unwrap();
    assert_eq!(body["project"], "shop_app", "{body}");
}

#[test]
fn export_rejects_webhook_url_for_other_formats() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path());

    let output = falcon_cmd()
        .args([
            "x",
            "export",
            dir.path().to_str().unwrap(),
            "--webhook-url",
            "http://127.0.0.1:9/hook",
        ])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("--format webhook"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn compare_reports_refuses_run_numbers_past_the_end() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path());
    for _ in 0..2 {
        let output = falcon_cmd()
            .args(["x", "dashboard", "snapshot", dir.path().to_str().unwrap()])
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr(&output));
    }

    let output = falcon_cmd()
        .args([
            "x",
            "compare-reports",
            dir.path().to_str().unwrap(),
            "--run1",
            "1",
            "--run2",
            "9",
        ])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("--run2 9 is out of range"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn compare_branches_outside_a_git_repository_says_so() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path());

    let output = falcon_cmd()
        .args([
            "x",
            "compare-branches",
            dir.path().to_str().unwrap(),
            "--base",
            "main",
            "--branch",
            "dev",
        ])
        .env("GIT_CEILING_DIRECTORIES", dir.path().parent().unwrap())
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(err.contains("not inside a git repository"), "{err}");
    assert!(!err.contains("Unknown branch"), "{err}");
}

#[test]
fn compare_without_dart_does_not_claim_dart_found_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path());
    fs::write(
        dir.path().join("lib/main.dart"),
        "void main() {\n  dynamic x = 1;\n  print(x);\n}\n",
    )
    .unwrap();
    let empty_bin = tempfile::tempdir().unwrap();

    let output = falcon_cmd()
        .args(["x", "compare", dir.path().to_str().unwrap()])
        .env("PATH", empty_bin.path())
        .env_remove("FLUTTER_ROOT")
        .output()
        .unwrap();

    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(out.contains("dart analyze could not be run"), "{out}");
    assert!(!out.contains("more issues"), "{out}");
}

#[test]
fn showcase_markdown_tables_are_well_formed() {
    let parent = tempfile::tempdir().unwrap();
    let project = parent.path().join("demo_app");
    write_project(&project);
    fs::write(
        project.join("lib/main.dart"),
        "void main() {\n  dynamic x = 1;\n  print(x);\n}\n",
    )
    .unwrap();

    let output = falcon_cmd()
        .args([
            "x",
            "showcase",
            project.to_str().unwrap(),
            "--format",
            "markdown",
        ])
        .output()
        .unwrap();

    assert!(output.status.success(), "{}", stderr(&output));
    let md = stdout(&output);
    for line in md.lines().filter(|l| l.starts_with('|')) {
        assert!(line.ends_with('|'), "broken table row: {line:?}\n{md}");
        assert!(!line.contains("board"), "stray text in row: {line:?}");
    }
    assert!(md.contains("| Rule | Count |"), "{md}");
    assert!(md.contains("| demo_app |"), "{md}");
}

#[test]
fn showcase_fails_when_no_project_could_be_analyzed() {
    let output = falcon_cmd()
        .args(["x", "showcase", "/definitely/not/here"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn output_flag_without_markdown_format_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("docs.md");

    let output = falcon_cmd()
        .args(["x", "rule-docs", "-o", out.to_str().unwrap()])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("--format markdown"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn migrated_dcm_config_passes_validation() {
    let dir = tempfile::tempdir().unwrap();
    let dcm = dir.path().join("analysis_options.yaml");
    fs::write(
        &dcm,
        "dart_code_metrics:\n  metrics:\n    cyclomatic-complexity: 12\n  rules:\n    - avoid-unnecessary-setstate\n    - avoid-collection-methods-with-unrelated-types\n    - avoid-throw-in-catch-block\n    - always-override-equals-and-hashcode\n    - prefer-named-boolean-parameters\n    - prefer-first\n    - prefer-last\n",
    )
    .unwrap();
    let out = dir.path().join("out");
    fs::create_dir_all(&out).unwrap();

    let migrate = falcon_cmd()
        .args([
            "x",
            "migrate-from-dcm",
            dcm.to_str().unwrap(),
            "--output",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(migrate.status.success(), "{}", stderr(&migrate));

    let yaml = fs::read_to_string(out.join("falcon.yaml")).unwrap();
    assert!(yaml.contains("cyclomatic_complexity: 12"), "{yaml}");

    let validate = falcon_cmd()
        .args(["x", "validate", out.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        validate.status.success(),
        "{}{}\n{yaml}",
        stdout(&validate),
        stderr(&validate)
    );
}

#[test]
fn dashboard_history_rejects_a_missing_path() {
    let output = falcon_cmd()
        .args(["x", "dashboard", "history", "/definitely/not/here"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
}

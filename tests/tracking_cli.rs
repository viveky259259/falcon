//! CLI regression tests for the history / trend tracking commands.

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Output};

fn falcon(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args(args)
        .output()
        .expect("run falcon")
}

fn text(output: &Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn snapshot(branch: &str, rule_count: usize) -> Value {
    json!({
        "timestamp": "2026-01-01T00:00:00",
        "commit_hash": null,
        "commit_message": null,
        "branch": branch,
        "file_count": 1,
        "total_lines": 10,
        "health_score": 90.0,
        "issues": {"errors": 0, "warnings": rule_count, "info": 0, "total": rule_count},
        "metrics_summary": {
            "avg_cyclomatic": 1.0,
            "max_cyclomatic": 1,
            "avg_maintainability": 90.0,
            "avg_lines_per_file": 10.0,
            "god_file_count": 0
        },
        "rule_counts": {"avoid-print-in-production": rule_count},
        "per_package": []
    })
}

fn write_history(root: &Path, snapshots: &[Value]) {
    let data = root.join(".falcon-data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("history.json"),
        serde_json::to_string(snapshots).unwrap(),
    )
    .unwrap();
}

#[test]
fn history_does_not_panic_on_multibyte_branch_names() {
    let dir = tempfile::tempdir().unwrap();
    write_history(dir.path(), &[snapshot("feat/ab-日本語-branch", 3)]);

    let output = falcon(&["x", "history", dir.path().to_str().unwrap()]);
    assert!(output.status.success(), "{}", text(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("feat/ab-日本"), "{}", text(&output));
    assert!(
        stdout.contains("falcon x compare-reports"),
        "{}",
        text(&output)
    );
}

#[test]
fn rule_impact_reports_constant_counts_as_stable() {
    let dir = tempfile::tempdir().unwrap();
    // Three identical snapshots: the odd length used to make the newer half
    // look bigger and flag the rule as rising.
    write_history(
        dir.path(),
        &[
            snapshot("main", 15),
            snapshot("main", 15),
            snapshot("main", 15),
        ],
    );

    let output = falcon(&["x", "rule-impact", dir.path().to_str().unwrap()]);
    assert!(output.status.success(), "{}", text(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let row = stdout
        .lines()
        .find(|l| l.contains("avoid-print-in-production"))
        .unwrap_or_else(|| panic!("no rule row\n{}", text(&output)));
    assert!(row.contains('→') && !row.contains('↑'), "row: {row}");
}

#[test]
fn tracking_commands_reject_missing_paths_without_creating_them() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("typo");
    let missing_str = missing.to_str().unwrap();

    let cases: Vec<Vec<&str>> = vec![
        vec!["x", "history", missing_str],
        vec!["x", "trends", missing_str],
        vec!["x", "rule-impact", missing_str],
        vec!["x", "benchmark", missing_str],
        vec!["x", "perf-track", missing_str, "--history"],
        vec!["x", "score-track", missing_str, "--history"],
        vec!["x", "benchmark-db", missing_str, "--summary"],
        vec!["x", "fix-track", missing_str, "--report"],
        vec![
            "x",
            "fix-track",
            missing_str,
            "--rule",
            "prefer-first-last",
            "--outcome",
            "accepted",
            "--file",
            "lib/main.dart",
        ],
    ];
    for args in cases {
        let output = falcon(&args);
        assert_eq!(output.status.code(), Some(1), "{args:?}\n{}", text(&output));
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("does not exist"),
            "{args:?}\n{}",
            text(&output)
        );
    }
    assert!(
        !missing.exists(),
        "a tracking command created {missing_str}"
    );
}

#[test]
fn tracking_commands_reject_file_paths_with_a_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.dart");
    std::fs::write(&file, "void main() {}\n").unwrap();

    let output = falcon(&["x", "benchmark", file.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Expected a project directory"),
        "{}",
        text(&output)
    );
}

#[test]
fn fix_track_report_honours_rule_filter() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap();
    for rule in ["prefer-first-last", "prefer-trailing-comma"] {
        let output = falcon(&[
            "x",
            "fix-track",
            root,
            "--rule",
            rule,
            "--outcome",
            "accepted",
            "--file",
            "lib/main.dart",
        ]);
        assert!(output.status.success(), "{}", text(&output));
    }

    let output = falcon(&[
        "x",
        "fix-track",
        root,
        "--report",
        "--rule",
        "prefer-first-last",
    ]);
    assert!(output.status.success(), "{}", text(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("prefer-first-last"), "{}", text(&output));
    assert!(
        !stdout.contains("prefer-trailing-comma"),
        "{}",
        text(&output)
    );

    // A filter that matches nothing must not claim the history is empty.
    let output = falcon(&["x", "fix-track", root, "--report", "--rule", "nope"]);
    assert!(output.status.success(), "{}", text(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("for rule 'nope'"), "{}", text(&output));
    assert!(!stdout.contains("No fix history yet"), "{}", text(&output));
}

#[test]
fn benchmark_db_summary_honours_tool_filter() {
    let dir = tempfile::tempdir().unwrap();
    let entry = |tool: &str| {
        json!({
            "project_name": "app", "ai_tool": tool, "score": 80, "grade": "B",
            "error_count": 0, "warning_count": 1, "total_issues": 1,
            "file_count": 1, "timestamp": "t"
        })
    };
    let data = dir.path().join(".falcon-data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("benchmark-db.json"),
        json!({"entries": [entry("cursor"), entry("claude")]}).to_string(),
    )
    .unwrap();

    let output = falcon(&[
        "x",
        "benchmark-db",
        dir.path().to_str().unwrap(),
        "--summary",
        "--tool",
        "claude",
    ]);
    assert!(output.status.success(), "{}", text(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("claude"), "{}", text(&output));
    assert!(!stdout.contains("cursor"), "{}", text(&output));

    // A filter that matches nothing must not claim the database is empty.
    let output = falcon(&[
        "x",
        "benchmark-db",
        dir.path().to_str().unwrap(),
        "--summary",
        "--tool",
        "gemini",
    ]);
    assert!(output.status.success(), "{}", text(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("for tool 'gemini'"), "{}", text(&output));
    assert!(
        !stdout.contains("No benchmarks recorded yet"),
        "{}",
        text(&output)
    );
}

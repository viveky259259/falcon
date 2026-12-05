//! CLI regressions for the analysis commands: check, smells, score,
//! cognitive-complexity, codebase-intel, dep-graph and arch-map.

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

fn falcon(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args(args)
        .output()
        .expect("run falcon")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// A small app: `api.dart` holds a hardcoded credential (a security smell),
/// `orphan.dart` is imported by nobody, and `main.dart` imports `api.dart`.
fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "pubspec.yaml",
        "name: qa_app\nenvironment:\n  sdk: '>=3.0.0 <4.0.0'\n",
    );
    write(
        root,
        "lib/main.dart",
        "import 'core/api.dart';\n\nvoid main() {\n  Api().fetch();\n}\n",
    );
    write(
        root,
        "lib/core/api.dart",
        "class Api {\n  final String apiKey = \"sk_live_1234567890abcdef\";\n  \
         String fetch() {\n    return apiKey;\n  }\n}\n",
    );
    write(root, "lib/orphan.dart", "void neverUsed() {}\n");
    dir
}

fn arg(dir: &TempDir) -> &str {
    dir.path().to_str().unwrap()
}

#[test]
fn smells_json_goes_to_stdout_and_lists_each_finding_once() {
    let dir = project();
    let out = Command::new(env!("CARGO_BIN_EXE_falcon"))
        .current_dir(dir.path())
        .args(["x", "smells", ".", "--format", "json"])
        .output()
        .unwrap();
    let json: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("smells json on stdout: {e}\n{}", stdout(&out)));
    assert!(json["security_smells"].as_array().unwrap().len() == 1);

    let unused_files: Vec<_> = json["dead_code"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["rule"] == "unused-file")
        .collect();
    assert_eq!(unused_files.len(), 1, "duplicated unused-file: {json}");
    assert!(
        !dir.path().join("falcon-report.html").exists(),
        "json must not be written to the default html path"
    );
}

#[test]
fn smells_file_formats_write_the_requested_format() {
    let dir = project();
    let report = dir.path().join("smells.sarif");
    let out = falcon(&[
        "x",
        "smells",
        arg(&dir),
        "--format",
        "sarif",
        "-o",
        report.to_str().unwrap(),
    ]);
    // A security smell keeps the documented non-zero exit.
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    let sarif: Value = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    assert!(!sarif["runs"][0]["results"].as_array().unwrap().is_empty());
    assert!(
        !stdout(&out).contains("falcon Smells"),
        "console output leaked"
    );
}

#[test]
fn score_json_with_badge_stays_one_json_document() {
    let dir = project();
    let out = falcon(&["score", arg(&dir), "--json", "--badge"]);
    assert!(out.status.success());
    let json: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("score json: {e}\n{}", stdout(&out)));
    assert!(json["badge"].as_str().unwrap().contains("img.shields.io"));
    assert_eq!(json["kind"], "score");
}

#[test]
fn single_dart_files_are_analyzed_not_parsed_as_config() {
    let dir = project();
    let file = dir.path().join("lib/main.dart");
    let file = file.to_str().unwrap();
    for args in [
        vec!["score", file],
        vec!["x", "codebase-intel", file],
        vec!["x", "cognitive-complexity", file],
        vec!["x", "arch-map", file, "--no-html"],
        vec!["x", "dep-graph", file],
    ] {
        let out = falcon(&args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?} failed: {stderr}");
        assert!(!stderr.contains("FalconConfig"), "{args:?}: {stderr}");
    }
}

#[test]
fn missing_paths_fail_instead_of_reporting_an_empty_project() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nope");
    let missing = missing.to_str().unwrap();
    for args in [
        vec!["x", "codebase-intel", missing],
        vec!["x", "cognitive-complexity", missing],
        vec!["x", "dep-graph", missing],
        vec!["x", "arch-map", missing, "--no-html"],
    ] {
        let out = falcon(&args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stdout(&out));
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("Path does not exist"),
            "{args:?}"
        );
    }
}

#[test]
fn dep_graph_file_lookup_works_with_a_relative_project_path() {
    let dir = project();
    let out = Command::new(env!("CARGO_BIN_EXE_falcon"))
        .current_dir(dir.path().parent().unwrap())
        .args([
            "x",
            "dep-graph",
            dir.path().file_name().unwrap().to_str().unwrap(),
            "--file",
            "lib/core/api.dart",
        ])
        .output()
        .unwrap();
    let text = stdout(&out);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("Depended on by (1)"), "{text}");
    // Dependents are printed with the platform's separator (lib\main.dart on Windows).
    let dependent = std::path::Path::new("lib").join("main.dart");
    assert!(text.contains(&*dependent.to_string_lossy()), "{text}");

    let out = falcon(&["x", "dep-graph", arg(&dir), "--file", "lib/missing.dart"]);
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn cognitive_complexity_names_methods_and_scores_each_function() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "lib/a.dart",
        "void first() {}\n\nvoid second(bool a, bool b) {\n  if (a) {\n    if (b) {}\n  }\n}\n\n\
         class C {\n  void m(bool a) {\n    if (a) {}\n  }\n}\n",
    );
    let out = falcon(&["x", "cognitive-complexity", arg(&dir), "--threshold", "0"]);
    let text = stdout(&out);
    assert!(text.contains("second — cognitive complexity 3"), "{text}");
    assert!(text.contains("m — cognitive complexity 1"), "{text}");
    assert!(!text.contains("anonymous"), "{text}");
}

#[test]
fn check_exclude_public_api_drops_unused_public_declarations() {
    let dir = project();
    let run = |extra: &[&str]| {
        let mut args = vec!["check", arg(&dir), "--no-graph", "--format", "json"];
        args.extend_from_slice(extra);
        let out = falcon(&args);
        let json: Value = serde_json::from_slice(&out.stdout).unwrap();
        json["issues"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["rule"] == "unused-code")
            .count()
    };
    assert!(run(&[]) > 0, "fixture should have unused public code");
    assert_eq!(run(&["--exclude-public-api"]), 0);
}

//! Regression tests for the intelligence command group (`falcon x vuln-scan`,
//! `upgrade-check`, `test-gen`, `ai-report`, `community`, `ai triage`...).

use std::path::Path;
use std::process::{Command, Output};

fn falcon_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
}

fn run(args: &[&str]) -> Output {
    falcon_cmd().args(args).output().expect("run falcon")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A small Flutter project with a deprecated widget, an insecure URL and a
/// setState screen, placed at `root`.
fn write_app(root: &Path) {
    std::fs::create_dir_all(root.join("lib")).unwrap();
    std::fs::write(root.join("pubspec.yaml"), "name: app\n").unwrap();
    std::fs::write(
        root.join("lib/home.dart"),
        r#"import 'package:flutter/material.dart';

class HomeScreen extends StatefulWidget {
  @override
  _HomeScreenState createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> {
  final url = 'http://api.example.com';
  int count = 0;

  void increment() {
    setState(() { count++; });
  }

  @override
  Widget build(BuildContext context) {
    return FlatButton(onPressed: () { setState(() { count++; }); }, child: Text('$count'));
  }
}
"#,
    )
    .unwrap();
}

#[test]
fn path_commands_fail_on_a_missing_path() {
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("does-not-exist");
    let missing = missing.to_str().unwrap();

    let cases: Vec<Vec<&str>> = vec![
        vec!["x", "vuln-scan", missing],
        vec!["x", "upgrade-check", missing],
        vec!["x", "ai-profile", missing],
        vec!["x", "discover-rules", missing],
        vec!["x", "provenance", missing],
        vec!["x", "test-gen", missing],
        vec!["x", "refactor-sim", missing, "--scenario", "feature-first"],
        vec!["x", "ai", "status", missing],
    ];
    for args in cases {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(1), "{args:?} should fail");
        assert!(
            stderr(&output).contains("Path does not exist"),
            "{args:?} stderr:\n{}",
            stderr(&output)
        );
    }
}

#[test]
fn scanners_still_scan_a_project_that_lives_in_a_test_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("test").join("app");
    write_app(&root);

    let vulns = falcon::analysis::vuln_radar::scan_vulnerabilities(&root);
    assert!(
        vulns.iter().any(|v| v.issue.rule == "vuln-insecure-http"),
        "{vulns:?}"
    );

    let compat = falcon::analysis::upgrade_check::check_upgrade_compatibility(&root);
    assert!(!compat.is_empty());

    let stubs = falcon::analysis::test_gen::generate_test_stubs(&root);
    assert_eq!(stubs.len(), 1);
    assert_eq!(stubs[0].test_file, "test/home_test.dart");
}

/// AppFlowy keeps device tests and their helpers in `integration_test/`;
/// `test_driver/` is the older flutter_driver harness. Both are test code: an
/// http URL there is not an app vulnerability, and their helpers must not get
/// unit-test stubs.
#[test]
fn integration_test_and_test_driver_are_not_app_code() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write_app(root);
    let helper = "import 'package:flutter/material.dart';\n\nclass TestHarness {\n  final url = 'http://localhost:8000';\n  Future<void> pumpApp() async {}\n  Future<void> tapButton() async {}\n}\n\nWidget wrap() => WillPopScope(onWillPop: () async => true, child: FlatButton());\n";
    for dir in ["integration_test/shared", "test_driver"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
        std::fs::write(root.join(dir).join("base.dart"), helper).unwrap();
    }

    let in_tests = |file: &Path| {
        let rel = file.strip_prefix(root).unwrap();
        rel.starts_with("integration_test") || rel.starts_with("test_driver")
    };

    let vulns = falcon::analysis::vuln_radar::scan_vulnerabilities(root);
    assert!(!vulns.is_empty(), "lib/home.dart still has an http URL");
    assert!(!vulns.iter().any(|v| in_tests(&v.issue.file)), "{vulns:?}");

    let compat = falcon::analysis::upgrade_check::check_upgrade_compatibility(root);
    assert!(!compat.is_empty(), "lib/home.dart still uses FlatButton");
    assert!(
        !compat.iter().any(|f| in_tests(&f.issue.file)),
        "{compat:?}"
    );

    let stubs = falcon::analysis::test_gen::generate_test_stubs(root);
    let targets: Vec<&str> = stubs.iter().map(|s| s.target_file.as_str()).collect();
    assert_eq!(targets, vec!["lib/home.dart"]);

    let output = run(&["x", "test-gen", root.to_str().unwrap(), "--write"]);
    assert!(output.status.success(), "stderr:\n{}", stderr(&output));
    assert!(!root.join("test/integration_test").exists());
    assert!(!root.join("test/test_driver").exists());
}

#[test]
fn test_gen_write_renders_the_widget_not_its_state_class() {
    let tmp = tempfile::tempdir().unwrap();
    write_app(tmp.path());

    let output = run(&["x", "test-gen", tmp.path().to_str().unwrap(), "--write"]);
    assert!(output.status.success(), "stderr:\n{}", stderr(&output));

    let test = std::fs::read_to_string(tmp.path().join("test/home_test.dart")).unwrap();
    assert!(test.contains("MaterialApp(home: HomeScreen())"), "{test}");
    assert!(!test.contains("_HomeScreenState"), "{test}");
}

#[test]
fn refactor_sim_console_shows_fractional_effort() {
    let tmp = tempfile::tempdir().unwrap();
    write_app(tmp.path());

    let output = run(&[
        "x",
        "refactor-sim",
        tmp.path().to_str().unwrap(),
        "--scenario",
        "set-state-to-riverpod",
    ]);
    assert!(output.status.success(), "stderr:\n{}", stderr(&output));
    assert!(
        stdout(&output).contains("Estimated effort:    0.5 hours"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn ai_report_markdown_is_identical_across_runs() {
    let tmp = tempfile::tempdir().unwrap();
    write_app(tmp.path());
    let path = tmp.path().to_str().unwrap();

    let first = stdout(&run(&["x", "ai-report", path, "--format", "markdown"]));
    for _ in 0..3 {
        let again = stdout(&run(&["x", "ai-report", path, "--format", "markdown"]));
        assert_eq!(again, first);
    }
}

#[test]
fn ai_report_rejects_output_without_markdown() {
    let tmp = tempfile::tempdir().unwrap();
    write_app(tmp.path());
    let out = tmp.path().join("report.md");

    let output = run(&[
        "x",
        "ai-report",
        tmp.path().to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("--format markdown"),
        "{}",
        stderr(&output)
    );
    assert!(!out.exists());
}

#[test]
fn ai_triage_rejects_unknown_format() {
    let output = run(&["x", "ai", "triage", ".", "--format", "xml"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("possible values"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn community_request_rejects_a_blank_name() {
    let tmp = tempfile::tempdir().unwrap();
    let output = run(&[
        "x",
        "community",
        "request",
        "--name",
        " ",
        "--desc",
        "something",
        "--path",
        tmp.path().to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!tmp.path().join(".falcon-data/community.json").exists());
}

#[test]
fn learn_insights_hint_uses_real_arguments() {
    let tmp = tempfile::tempdir().unwrap();
    let output = run(&[
        "x",
        "learn",
        "--db",
        tmp.path().to_str().unwrap(),
        "--insights",
    ]);
    assert!(output.status.success());
    let out = stdout(&output);
    assert!(out.contains("falcon x learn <project>"), "{out}");
    assert!(!out.contains("--project"), "{out}");
}

#[test]
fn plugin_scaffold_rules_and_tests_name_the_same_rule() {
    let tmp = tempfile::tempdir().unwrap();
    falcon::plugins::scaffold::create_plugin(
        "acme",
        tmp.path(),
        falcon::plugins::manifest::PluginType::Wasm,
    )
    .unwrap();
    let dir = tmp.path().join("acme");

    let rules = std::fs::read_to_string(dir.join("rules/rules.yaml")).unwrap();
    let tests = std::fs::read_to_string(dir.join("test/test_cases.yaml")).unwrap();
    let readme = std::fs::read_to_string(dir.join("README.md")).unwrap();
    assert!(rules.contains("name: acme-example-rule"), "{rules}");
    assert!(tests.contains("rule: \"acme-example-rule\""), "{tests}");
    assert!(!readme.contains("plugin publish"), "{readme}");
}

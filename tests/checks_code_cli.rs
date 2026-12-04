//! CLI regressions for the `falcon x check-*` code checks.

use std::path::Path;
use std::process::{Command, Output};

const CHECKS: &[&str] = &[
    "check-async",
    "check-cycles",
    "check-dead-code",
    "check-imports",
    "check-layers",
    "check-unused-code",
    "check-unused-confidence",
    "check-unused-files",
    "check-unused-params",
    "check-widgets",
    "check-perf",
];

fn falcon(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args(args)
        .env("NO_COLOR", "1")
        .output()
        .expect("run falcon")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn write(root: &Path, rel: &str, contents: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

#[test]
fn every_check_rejects_a_missing_path() {
    // Regression: most checks walked the missing directory, found nothing
    // and reported a clean result with exit 0.
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("does-not-exist");
    let missing = missing.to_str().unwrap();

    for check in CHECKS {
        let out = falcon(&["x", check, missing]);
        assert_eq!(
            out.status.code(),
            Some(1),
            "{check} should fail on a missing path\nstdout:\n{}",
            stdout(&out)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("Path does not exist"),
            "{check} stderr: {stderr}"
        );
    }
}

#[test]
fn unused_confidence_rejects_threshold_above_100() {
    let dir = tempfile::tempdir().unwrap();
    let out = falcon(&[
        "x",
        "check-unused-confidence",
        dir.path().to_str().unwrap(),
        "--min-confidence",
        "150",
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--min-confidence"));
}

#[test]
fn check_cycles_counts_each_file_once() {
    // a <-> b and b <-> c: two cycles sharing b, three files in total. The
    // old count summed per-cycle entries (with the closing repeat): 6.
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "lib/a.dart", "import 'b.dart';\n");
    write(
        dir.path(),
        "lib/b.dart",
        "import 'a.dart';\nimport 'c.dart';\n",
    );
    write(dir.path(), "lib/c.dart", "import 'b.dart';\n");

    let out = falcon(&["x", "check-cycles", dir.path().to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stdout(&out).contains("3 files involved in cycles"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn clean_project_says_no_issues_found() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "lib/main.dart",
        "Future<void> main() async {\n  await Future.value(1);\n}\n",
    );

    let out = falcon(&["x", "check-async", dir.path().to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert!(
        stdout(&out).contains("No issues found."),
        "{}",
        stdout(&out)
    );
}

#[test]
fn check_perf_accepts_a_single_file() {
    // Loading config from the path parsed the .dart file itself as YAML.
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "lib/a.dart",
        "Opacity(opacity: 0, child: X())\n",
    );
    let file = dir.path().join("lib/a.dart");

    let out = falcon(&["x", "check-perf", file.to_str().unwrap()]);
    let text = stdout(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("Files analyzed:    1"), "{text}");
    assert!(text.contains("a.dart:1"), "{text}");
}

#[test]
fn check_perf_skips_build_and_dart_tool() {
    let dir = tempfile::tempdir().unwrap();
    let widget = "Opacity(opacity: 0, child: X())\n";
    write(dir.path(), "lib/a.dart", "class A {}\n");
    write(dir.path(), "build/gen.dart", widget);
    write(dir.path(), ".dart_tool/flutter_build/reg.dart", widget);

    let out = falcon(&["x", "check-perf", dir.path().to_str().unwrap()]);
    let text = stdout(&out);
    assert!(text.contains("Files analyzed:    1"), "{text}");
    assert!(
        !text.contains("gen.dart") && !text.contains("reg.dart"),
        "{text}"
    );
}

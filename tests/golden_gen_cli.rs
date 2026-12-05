//! `falcon x golden-gen <path>` must write tests under the project, not the cwd.
use std::{fs, path::Path, process::Command};

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("pubspec.yaml"), "name: my_app\n").unwrap();
    fs::create_dir_all(dir.path().join("lib")).unwrap();
    fs::write(
        dir.path().join("lib/my_badge.dart"),
        "import 'package:flutter/material.dart';\n\
         class MyBadge extends StatelessWidget {\n\
           const MyBadge({super.key});\n\
           @override Widget build(BuildContext context) => const Text('x');\n\
         }\n",
    )
    .unwrap();
    dir
}

fn run(cwd: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_falcon"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "falcon {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn dart_files(dir: &Path) -> usize {
    fs::read_dir(dir).map_or(0, |rd| {
        rd.filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "dart"))
            .count()
    })
}

#[test]
fn relative_output_dir_resolves_against_project() {
    for cmd in [&["x", "golden-gen"][..], &["golden-gen"][..]] {
        let proj = project();
        let cwd = tempfile::tempdir().unwrap();
        let mut args = cmd.to_vec();
        args.extend([proj.path().to_str().unwrap(), "--no-html"]);
        run(cwd.path(), &args);
        assert!(
            dart_files(&proj.path().join("test/golden_generated")) > 0,
            "{cmd:?}: no tests under the project"
        );
        assert!(
            !cwd.path().join("test").exists(),
            "{cmd:?}: tests leaked into the cwd"
        );
    }
}

#[test]
fn absolute_output_dir_is_kept() {
    let proj = project();
    let cwd = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let out_dir = out.path().join("goldens");
    run(
        cwd.path(),
        &[
            "x",
            "golden-gen",
            proj.path().to_str().unwrap(),
            "--output-dir",
            out_dir.to_str().unwrap(),
            "--no-html",
        ],
    );
    assert!(dart_files(&out_dir) > 0);
    assert!(!proj.path().join("test/golden_generated").exists());
}

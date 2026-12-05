//! A single `.dart` path uses the nearest `falcon.yaml` above it, also when
//! the path is relative to a subdirectory of the project.
//!
//! The config holds an unknown key and `FALCON_STRICT_CONFIG` is set, so the
//! command fails only when that config was actually found and read.

use std::fs;
use std::process::{Command, Output};

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("falcon.yaml"), "not_a_falcon_key: 1\n").unwrap();
    fs::create_dir_all(dir.path().join("lib")).unwrap();
    fs::write(dir.path().join("lib/main.dart"), "void main() {}\n").unwrap();
    dir
}

fn score(cwd: &std::path::Path, file: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
        .current_dir(cwd)
        .env("FALCON_STRICT_CONFIG", "1")
        .args(["score", file])
        .output()
        .expect("run falcon score")
}

fn assert_config_was_read(output: &Output) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "config was not read: {stderr}");
    assert!(stderr.contains("not_a_falcon_key"), "{stderr}");
}

#[test]
fn relative_dart_path_inside_lib_finds_project_config() {
    let dir = project();
    assert_config_was_read(&score(&dir.path().join("lib"), "main.dart"));
}

#[test]
fn absolute_dart_path_finds_project_config() {
    let dir = project();
    let file = dir.path().join("lib/main.dart");
    assert_config_was_read(&score(dir.path(), file.to_str().unwrap()));
}

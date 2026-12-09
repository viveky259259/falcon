//! `falcon flow run` exit codes when the flow can't run: 2 for a bad flow
//! file, an undefined variable, a missing `--attach` or an unreachable app.
//! (Exit 0 and 1 need a running app; the runner's pass/fail sequencing is
//! covered by the unit tests in `src/runtime/flow/tests.rs`.)

use std::fs;
use std::process::{Command, Output};

fn falcon_flow(dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
        .current_dir(dir)
        .arg("flow")
        .arg("run")
        .args(args)
        .output()
        .unwrap()
}

fn write(dir: &std::path::Path, name: &str, text: &str) {
    fs::write(dir.join(name), text).unwrap();
}

#[test]
fn a_bad_flow_file_exits_2_with_the_step_number() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "bad.yaml",
        "name: bad\nsteps:\n  - back\n  - fly: {}\n",
    );
    let out = falcon_flow(
        dir.path(),
        &["bad.yaml", "--attach", "http://127.0.0.1:1/x=/"],
    );
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("step 2") && err.contains("fly"), "{err}");
}

#[test]
fn an_undefined_variable_exits_2_before_attaching() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "f.json",
        r#"{"name": "f", "steps": [{"type": {"find": {"key": "a"}, "text": "${WHO}"}}]}"#,
    );
    let out = falcon_flow(dir.path(), &["f.json"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("WHO"), "{err}");
}

#[test]
fn no_attach_and_unreachable_app_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "ok.yaml", "name: ok\nsteps:\n  - back\n");
    let out = falcon_flow(dir.path(), &["ok.yaml"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--attach"));

    let junit = dir.path().join("out.xml");
    let out = falcon_flow(
        dir.path(),
        &[
            "ok.yaml",
            "--uri",
            "http://127.0.0.1:1/x=/",
            "--junit",
            junit.to_str().unwrap(),
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("Cannot attach"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!junit.exists(), "nothing ran, so no JUnit report");
}

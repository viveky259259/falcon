//! CLI regressions for the runtime/project tools: `x`, `workspace`, `watch`,
//! `manage`, `agents`, `fvm`.

use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn falcon_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
}

fn run(args: &[&str]) -> Output {
    falcon_cmd().args(args).output().expect("run falcon")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn bare_x_lists_every_x_command_and_exits_2() {
    let output = run(&["x"]);
    assert_eq!(output.status.code(), Some(2));
    let help = stderr(&output);
    for command in [
        "mcp",
        "api",
        "watch",
        "workspace",
        "manage",
        "agents",
        "fvm",
    ] {
        assert!(
            help.lines().any(|l| l.trim() == command),
            "missing {command}:\n{help}"
        );
    }
}

#[test]
fn x_help_matches_x_dash_dash_help() {
    let help = run(&["x", "help"]);
    let dash = run(&["x", "--help"]);
    assert!(help.status.success());
    assert_eq!(stdout(&help), stdout(&dash));
    assert!(stdout(&help).contains("  workspace\n"));
}

#[test]
fn x_workspace_dispatches_like_the_legacy_command() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("pubspec.yaml"), "name: solo_pkg\n").unwrap();
    std::fs::write(dir.path().join("a.dart"), "int f() => 1;\n").unwrap();
    let path = dir.path().to_str().unwrap();

    let x = run(&["x", "workspace", path]);
    let legacy = run(&["workspace", path]);
    assert!(x.status.success(), "{}", stderr(&x));
    assert_eq!(x.status.code(), legacy.status.code());
    assert_eq!(stdout(&x), stdout(&legacy));
    assert!(stderr(&legacy).contains("deprecated"));
    assert!(!stderr(&x).contains("deprecated"));
}

#[test]
fn workspace_on_missing_path_fails() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let output = run(&["x", "workspace", missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert!(stderr(&output).contains("not a directory"));
}

#[test]
fn watch_on_missing_path_fails_instead_of_polling_forever() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let mut child = falcon_cmd()
        .args(["x", "watch", missing.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("falcon x watch kept running on a missing path");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(status.code(), Some(1));
    let output = child.wait_with_output().unwrap();
    assert!(
        stderr(&output).contains("cannot watch"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn manage_commands_reject_a_missing_project() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    for sub in ["health", "deps", "arch", "maint", "build", "all"] {
        let output = run(&["x", "manage", sub, missing.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1), "manage {sub}");
        assert!(
            stderr(&output).contains("not an existing project directory"),
            "manage {sub}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn manage_health_hint_uses_the_x_namespace() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("pubspec.yaml"), "name: hint_app\n").unwrap();
    std::fs::create_dir(dir.path().join("lib")).unwrap();
    std::fs::write(dir.path().join("lib/a.dart"), "int f() => 1;\n").unwrap();
    let output = run(&["x", "manage", "health", dir.path().to_str().unwrap()]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("falcon x test-gen --write"));
}

#[test]
fn agents_init_refuses_a_non_flutter_repo() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("README.md"), "hi").unwrap();
    let output = run(&["x", "agents", "init", dir.path().to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("no pubspec.yaml"));
    assert!(!dir.path().join("AGENTS.md").exists());
}

#[test]
fn agents_init_does_not_create_a_missing_directory() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("new-dir");
    let output = run(&["x", "agents", "init", missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!Path::new(&missing).exists());
}

#[cfg(unix)]
#[test]
fn fvm_forwards_arguments_and_exit_code() {
    use std::os::unix::fs::PermissionsExt;

    let bin = tempfile::tempdir().unwrap();
    let fvm = bin.path().join("fvm");
    std::fs::write(&fvm, "#!/bin/sh\necho \"ARGS:$*\"\nexit 3\n").unwrap();
    std::fs::set_permissions(&fvm, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );

    let output = falcon_cmd()
        .args(["x", "fvm", "use", "3.24.0", "--force", "-h"])
        .env("PATH", path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(stdout(&output).trim(), "ARGS:use 3.24.0 --force -h");
}

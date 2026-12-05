//! Falcon must not walk into version-control folders. Git rewrites `.git` in
//! the background (`git gc --auto` after a commit), and a file vanishing there
//! mid-walk used to abort `falcon check` and `falcon review`.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn falcon(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args(args)
        .output()
        .expect("run falcon")
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(root)
        .status()
        .expect("run git");
    assert!(status.success(), "git {args:?} failed");
}

fn assert_ran(output: &Output) {
    assert!(
        output.status.success() || output.status.code() == Some(1),
        "unexpected status {:?}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn files_analyzed(output: &Output) -> u64 {
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "invalid json: {e}\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    json["summary"]["files_analyzed"].as_u64().unwrap()
}

/// A git repo with one Dart file committed, then changed and committed again.
fn project() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    git(path, &["init", "-q"]);
    git(path, &["config", "user.email", "falcon@example.test"]);
    git(path, &["config", "user.name", "Falcon Test"]);
    fs::create_dir_all(path.join("lib")).unwrap();
    fs::write(path.join("lib/main.dart"), "void main() {}\n").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "-q", "-m", "initial"]);
    fs::write(
        path.join("lib/main.dart"),
        "void main() {\n  print('hi');\n}\n",
    )
    .unwrap();
    git(path, &["commit", "-q", "-am", "change"]);
    root
}

#[test]
fn check_ignores_dart_files_inside_dot_git() {
    let root = project();
    let stray = root.path().join(".git/stray");
    fs::create_dir_all(&stray).unwrap();
    fs::write(stray.join("leftover.dart"), "void x() {}\n").unwrap();

    let out = falcon(&[
        "check",
        root.path().to_str().unwrap(),
        "--format",
        "json",
        "--no-graph",
    ]);
    assert_ran(&out);
    assert_eq!(files_analyzed(&out), 1);
}

/// An unreadable folder stands in for one git deletes mid-walk; both give the
/// walk an I/O error. Unix only: there `chmod 000` makes a folder unreadable.
#[cfg(unix)]
mod unreadable_dot_git_entry {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    struct Unreadable(std::path::PathBuf);

    impl Unreadable {
        fn new(path: std::path::PathBuf) -> Self {
            fs::create_dir_all(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
            Unreadable(path)
        }
    }

    // Restore access so the temp dir can be deleted.
    impl Drop for Unreadable {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
        }
    }

    #[test]
    fn does_not_stop_check() {
        let root = project();
        let _blocked = Unreadable::new(root.path().join(".git/objects/zz"));
        let out = falcon(&[
            "check",
            root.path().to_str().unwrap(),
            "--format",
            "json",
            "--no-graph",
        ]);
        assert_ran(&out);
        assert_eq!(files_analyzed(&out), 1);
    }

    #[test]
    fn does_not_stop_review() {
        let root = project();
        let _blocked = Unreadable::new(root.path().join(".git/objects/zz"));
        let out = falcon(&[
            "review",
            root.path().to_str().unwrap(),
            "--diff",
            "HEAD~1",
            "--format",
            "json",
        ]);
        assert_ran(&out);
        assert_eq!(files_analyzed(&out), 1);
    }

    #[test]
    fn an_unreadable_source_folder_still_stops_check() {
        let root = project();
        let _blocked = Unreadable::new(root.path().join("lib/private"));
        let out = falcon(&[
            "check",
            root.path().to_str().unwrap(),
            "--format",
            "json",
            "--no-graph",
        ]);
        // Exit code 1 also means "findings", so check for the error itself.
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && out.stdout.is_empty() && stderr.contains("lib/private"),
            "check should fail on an unreadable source folder\nstatus: {:?}\nstderr:\n{stderr}",
            out.status.code()
        );
    }
}

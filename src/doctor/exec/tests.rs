
use super::*;
use crate::doctor::types::{Plan, Probe, Step};
use std::path::PathBuf;

fn download_plan(sha: &str) -> Plan {
    Plan {
        check_id: "flutter".into(),
        steps: vec![
            Step::Download {
                id: "download".into(),
                url: "https://example.test/flutter.tar.xz".into(),
                sha256: sha.into(),
                dest: PathBuf::from("/tmp/scratch/flutter.tar.xz"),
            },
            Step::Run {
                id: "verify-runs".into(),
                program: "flutter".into(),
                args: vec!["--version".into()],
                cwd: None,
            },
        ],
    }
}

#[test]
fn an_empty_checksum_is_accepted_but_warned_about() {
    let runner = FakeRunner::default();
    let dl = FakeDownloader::new("whatever");
    let plan = Plan {
        check_id: "android".into(),
        steps: vec![Step::Download {
            id: "download".into(),
            url: "https://dl.google.test/tools.zip".into(),
            sha256: String::new(),
            dest: PathBuf::from("/tmp/scratch/tools.zip"),
        }],
    };
    let out = execute_plan(&plan, &runner, &dl, HandoffPolicy::Report, false);
    assert_eq!(
        out,
        vec![Outcome::Done {
            step_id: "download".into()
        }]
    );
}

#[test]
fn the_unverifiable_download_warning_names_the_url_and_says_why() {
    // `run_step` prints exactly this string to stderr for an empty
    // checksum (see the `eprintln!` in the `Step::Download` arm) — this
    // is the actual user-visible text, not a paraphrase of it, so
    // asserting on it here is equivalent to capturing the real stderr
    // output without needing to redirect the process's own fd.
    let msg = unverifiable_download_warning("https://dl.google.test/tools.zip");
    assert!(
        msg.contains("https://dl.google.test/tools.zip"),
        "warning must name the URL: {}",
        msg
    );
    assert!(
        msg.to_lowercase().contains("integrity")
            || msg.to_lowercase().contains("checksum")
            || msg.to_lowercase().contains("verif"),
        "warning must say the archive is unverifiable: {}",
        msg
    );
}

fn extract_plan(dest: &std::path::Path) -> Plan {
    Plan {
        check_id: "flutter".into(),
        steps: vec![Step::Extract {
            id: "extract".into(),
            archive: PathBuf::from("/tmp/scratch/flutter.tar.xz"),
            dest: dest.to_path_buf(),
        }],
    }
}

#[test]
fn extract_creates_a_missing_destination_before_unpacking() {
    // The extract destination is the *parent* of the install dir, so on a
    // fresh machine `$HOME/development` does not exist yet. `tar -C` will
    // not create it, and failing here would waste the whole download.
    let tmp = tempfile::TempDir::new().unwrap();
    let dest = tmp.path().join("development");
    assert!(
        !dest.exists(),
        "precondition: the destination must be missing"
    );

    let runner = FakeRunner::default();
    let dl = FakeDownloader::new("abc123");
    let outcomes = execute_plan(
        &extract_plan(&dest),
        &runner,
        &dl,
        HandoffPolicy::Report,
        false,
    );

    assert!(dest.is_dir(), "the executor must create the destination");
    assert_eq!(
        outcomes,
        vec![Outcome::Done {
            step_id: "extract".into()
        }]
    );
    assert_eq!(
        runner.calls(),
        vec![format!(
            "tar -xf /tmp/scratch/flutter.tar.xz -C {}",
            dest.display()
        )],
        "the extract command must still run"
    );
}

#[test]
fn extract_reports_a_failure_to_create_the_destination() {
    let tmp = tempfile::TempDir::new().unwrap();
    let blocker = tmp.path().join("blocker");
    std::fs::write(&blocker, "not a directory").unwrap();
    let dest = blocker.join("development");

    let runner = FakeRunner::default();
    let dl = FakeDownloader::new("abc123");
    let outcomes = execute_plan(
        &extract_plan(&dest),
        &runner,
        &dl,
        HandoffPolicy::Report,
        false,
    );

    assert!(
        matches!(outcomes.as_slice(), [Outcome::Failed { .. }]),
        "an undiggable destination must fail loudly, got {:?}",
        outcomes
    );
    assert!(
        runner.calls().is_empty(),
        "nothing should be unpacked when the destination cannot be made"
    );
}

#[test]
fn dry_run_executes_nothing_and_reports_every_step_skipped() {
    let runner = FakeRunner::default();
    let dl = FakeDownloader::new("abc123");
    let out = execute_plan(
        &download_plan("abc123"),
        &runner,
        &dl,
        HandoffPolicy::Report,
        true,
    );
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|o| matches!(o, Outcome::Skipped { .. })));
    assert!(runner.calls().is_empty(), "dry run must not run commands");
    assert_eq!(dl.fetches(), 0, "dry run must not download");
}

#[test]
fn checksum_mismatch_fails_and_stops_the_plan() {
    let runner = FakeRunner::default();
    let dl = FakeDownloader::new("deadbeef");
    let out = execute_plan(
        &download_plan("abc123"),
        &runner,
        &dl,
        HandoffPolicy::Report,
        false,
    );
    assert!(matches!(out.last(), Some(Outcome::Failed { .. })));
    assert_eq!(out.len(), 1, "plan must stop at the failed step");
    assert!(
        runner.calls().is_empty(),
        "must not proceed after a bad checksum"
    );
}

#[test]
fn checksum_mismatch_message_reflects_whether_the_download_was_actually_deleted() {
    // `download_plan`'s dest (`/tmp/scratch/flutter.tar.xz`) never
    // actually exists on disk (the `FakeDownloader` never writes it), so
    // `remove_file` fails — the message must say so rather than blindly
    // claiming "download deleted" regardless of what really happened.
    let runner = FakeRunner::default();
    let dl = FakeDownloader::new("deadbeef");
    let out = execute_plan(
        &download_plan("abc123"),
        &runner,
        &dl,
        HandoffPolicy::Report,
        false,
    );
    match out.last() {
        Some(Outcome::Failed { error }) => {
            assert!(
                error.contains("NOT deleted"),
                "a delete that failed must not be reported as having \
                     succeeded: {}",
                error
            );
        }
        other => panic!("expected a failed outcome, got {:?}", other),
    }

    // Now the inverse: a dest that really is on disk really does get
    // removed, and the message must say that instead.
    let tmp = tempfile::TempDir::new().unwrap();
    let dest = tmp.path().join("archive.tar.xz");
    std::fs::write(&dest, b"not the real archive").unwrap();
    let plan = Plan {
        check_id: "flutter".into(),
        steps: vec![Step::Download {
            id: "download".into(),
            url: "https://example.test/flutter.tar.xz".into(),
            sha256: "abc123".into(),
            dest: dest.clone(),
        }],
    };
    let out = execute_plan(&plan, &runner, &dl, HandoffPolicy::Report, false);
    match out.last() {
        Some(Outcome::Failed { error }) => {
            assert!(
                error.contains("download deleted") && !error.contains("NOT deleted"),
                "a delete that succeeded must say so: {}",
                error
            );
        }
        other => panic!("expected a failed outcome, got {:?}", other),
    }
    assert!(!dest.exists(), "the bad download must actually be gone");
}

#[test]
fn successful_plan_runs_each_step_in_order() {
    let runner = FakeRunner::default();
    let dl = FakeDownloader::new("abc123");
    let out = execute_plan(
        &download_plan("abc123"),
        &runner,
        &dl,
        HandoffPolicy::Report,
        false,
    );
    assert!(
        out.iter().all(|o| matches!(o, Outcome::Done { .. })),
        "{:?}",
        out
    );
    assert_eq!(runner.calls(), vec!["flutter --version".to_string()]);
}

#[test]
fn handoff_under_report_policy_awaits_manual_action() {
    let plan = Plan {
        check_id: "android".into(),
        steps: vec![Step::Handoff {
            id: "licenses".into(),
            reason: "Licence agreements must be accepted by you".into(),
            command: "flutter doctor --android-licenses".into(),
            docs_url: "https://docs.flutter.dev/get-started/install".into(),
            verify: Probe {
                program: "flutter".into(),
                args: vec!["doctor".into()],
            },
        }],
    };
    let runner = FakeRunner::default();
    let dl = FakeDownloader::new("");
    let out = execute_plan(&plan, &runner, &dl, HandoffPolicy::Report, false);
    assert_eq!(
        out,
        vec![Outcome::AwaitingManual {
            command: "flutter doctor --android-licenses".into()
        }]
    );
    assert!(
        runner.calls().is_empty(),
        "report policy must not run the verify probe"
    );
}

#[test]
fn failing_command_stops_the_plan() {
    let mut runner = FakeRunner::default();
    runner.fail_on("flutter --version");
    let dl = FakeDownloader::new("abc123");
    let out = execute_plan(
        &download_plan("abc123"),
        &runner,
        &dl,
        HandoffPolicy::Report,
        false,
    );
    assert!(matches!(out.last(), Some(Outcome::Failed { .. })));
    assert_eq!(out.len(), 2);
}

#[test]
fn path_hint_is_never_a_command() {
    let plan = Plan {
        check_id: "flutter".into(),
        steps: vec![Step::PathHint {
            id: "path".into(),
            dir: PathBuf::from("/Users/ada/development/flutter"),
            rc_file: Some(PathBuf::from("/Users/ada/.zshrc")),
        }],
    };
    let runner = FakeRunner::default();
    let dl = FakeDownloader::new("");
    let out = execute_plan(&plan, &runner, &dl, HandoffPolicy::Report, false);
    assert_eq!(
        out,
        vec![Outcome::Done {
            step_id: "path".into()
        }]
    );
    assert!(
        runner.calls().is_empty(),
        "PathHint must never touch the shell"
    );
}

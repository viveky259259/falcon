
use super::*;

fn opts() -> DoctorOptions {
    DoctorOptions {
        root: PathBuf::from("."),
        ..Default::default()
    }
}

use crate::doctor::checks::flutter::FlutterCheck;
use crate::doctor::exec::FakeRunner;
use crate::doctor::host::HostInfo;

fn missing_flutter() -> CheckResult {
    CheckResult {
        id: "flutter".into(),
        status: Status::Missing,
        required_by: vec![],
        fix: None,
    }
}

fn done(step: &str) -> Outcome {
    Outcome::Done {
        step_id: step.into(),
    }
}

/// A probe context backed by a fake runner: no network, no filesystem
/// writes, and `flutter --version` answers with whatever we say it does.
fn fake_ctx(root: &std::path::Path, version_output: &str) -> CheckContext {
    CheckContext {
        root: root.to_path_buf(),
        host: HostInfo {
            os: "macos".into(),
            arch: "arm64".into(),
            home: None,
            shell_rc: None,
            package_managers: vec![],
        },
        arch: host::Arch::Arm64,
        manifest: None,
        runner: Box::new(FakeRunner::with_stdout("flutter --version", version_output)),
    }
}

#[test]
fn a_fix_that_completed_is_re_probed_so_a_repaired_machine_exits_zero() {
    let tmp = tempfile::TempDir::new().unwrap();
    let ctx = fake_ctx(
        tmp.path(),
        "Flutter 3.24.5 • channel stable • https://github.com",
    );
    let applied = HashMap::from([(
        "flutter".to_string(),
        vec![
            done("download"),
            done("extract"),
            done("prime"),
            done("verify"),
        ],
    )]);

    let settled = settle(vec![missing_flutter()], &applied, |_| {
        Some(FlutterCheck.probe(&ctx))
    });

    assert!(
        matches!(settled[0].status, Status::Ok { .. }),
        "the re-probe should see the SDK we just installed, got {:?}",
        settled[0].status
    );
    let outcomes: Vec<Outcome> = applied.into_values().flatten().collect();
    assert_eq!(
        exit_code(&settled, &outcomes),
        0,
        "a machine we just repaired is healthy"
    );
}

#[test]
fn a_fix_that_failed_is_not_re_probed_and_still_exits_two() {
    let applied = HashMap::from([(
        "flutter".to_string(),
        vec![
            done("download"),
            Outcome::Failed {
                error: "checksum mismatch".into(),
            },
        ],
    )]);

    let settled = settle(
        vec![missing_flutter()],
        &applied,
        |_| -> Option<CheckResult> { panic!("a failed fix must not be re-probed") },
    );

    assert!(matches!(settled[0].status, Status::Missing));
    let outcomes: Vec<Outcome> = applied.into_values().flatten().collect();
    assert_eq!(exit_code(&settled, &outcomes), 2);
}

#[test]
fn a_dry_run_changed_nothing_so_nothing_is_re_probed() {
    let applied = HashMap::from([(
        "flutter".to_string(),
        vec![
            Outcome::Skipped {
                step_id: "download".into(),
            },
            Outcome::Skipped {
                step_id: "extract".into(),
            },
        ],
    )]);

    let settled = settle(
        vec![missing_flutter()],
        &applied,
        |_| -> Option<CheckResult> {
            panic!("a dry run installed nothing, so there is nothing to re-probe")
        },
    );

    assert!(matches!(settled[0].status, Status::Missing));
    assert_eq!(exit_code(&settled, &[]), 2);
}

#[test]
fn a_handoff_is_not_a_completed_plan() {
    assert!(!plan_completed(&[
        done("download"),
        Outcome::AwaitingManual {
            command: "sudo xcodebuild -license".into()
        },
    ]));
}

#[test]
fn json_mode_is_never_interactive_so_it_cannot_prompt() {
    let o = DoctorOptions {
        json: true,
        ..opts()
    };
    assert!(!o.interactive());
}

#[test]
fn yes_mode_is_never_interactive() {
    let o = DoctorOptions {
        yes: true,
        ..opts()
    };
    assert!(!o.interactive());
}

#[test]
fn only_restricts_the_registry_to_the_named_checks() {
    let o = DoctorOptions {
        only: vec!["flutter".into()],
        ..opts()
    };
    assert!(o.wants("flutter"));
    assert!(!o.wants("android"));
}

#[test]
fn skip_drops_the_named_checks_and_keeps_the_rest() {
    let o = DoctorOptions {
        skip: vec!["android".into()],
        ..opts()
    };
    assert!(o.wants("flutter"));
    assert!(!o.wants("android"));
}

#[test]
fn only_wins_over_skip() {
    let o = DoctorOptions {
        only: vec!["flutter".into()],
        skip: vec!["flutter".into()],
        ..opts()
    };
    assert!(o.wants("flutter"));
}

// ─── FINDING 1: --only/--skip must name real checks ────────────────────

#[test]
fn an_unknown_only_name_is_a_loud_error_not_an_empty_healthy_report() {
    let o = DoctorOptions {
        only: vec!["bogus".into()],
        ..opts()
    };
    let err = validate_check_names(&o).unwrap_err().to_string();
    assert!(err.contains("bogus"), "error must name the offender: {err}");
    assert!(
        err.contains("flutter") && err.contains("dart") && err.contains("xcode"),
        "error must list the valid ids: {err}"
    );
    assert!(err.contains("--only"), "error must name the flag: {err}");
}

#[test]
fn an_unknown_skip_name_is_also_a_loud_error() {
    let o = DoctorOptions {
        skip: vec!["typo-check".into()],
        ..opts()
    };
    let err = validate_check_names(&o).unwrap_err().to_string();
    assert!(err.contains("typo-check"));
    assert!(err.contains("--skip"));
}

#[test]
fn every_real_check_id_is_accepted_by_only_and_skip() {
    let ids: Vec<String> = registry().iter().map(|c| c.id().to_string()).collect();
    let o = DoctorOptions {
        only: ids.clone(),
        ..opts()
    };
    assert!(validate_check_names(&o).is_ok());
    let o = DoctorOptions {
        skip: ids,
        ..opts()
    };
    assert!(validate_check_names(&o).is_ok());
}

// ─── FINDING 2: a nonexistent path must never produce a report ─────────

#[test]
fn a_nonexistent_root_is_rejected_before_anything_is_probed() {
    let err = validate_root(std::path::Path::new("/no/such/path/falcon-doctor-test"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("does not exist"), "unclear error: {err}");
}

#[test]
fn a_root_that_is_a_file_not_a_directory_is_rejected() {
    let tmp = tempfile::TempDir::new().unwrap();
    let file = tmp.path().join("not-a-dir");
    std::fs::write(&file, "x").unwrap();
    let err = validate_root(&file).unwrap_err().to_string();
    assert!(err.contains("not a directory"), "unclear error: {err}");
}

#[test]
fn an_existing_directory_passes_validation() {
    let tmp = tempfile::TempDir::new().unwrap();
    assert!(validate_root(tmp.path()).is_ok());
}

#[test]
fn a_project_without_pubspec_yaml_gets_a_prominent_warning() {
    let tmp = tempfile::TempDir::new().unwrap();
    let warning = project_warning(tmp.path()).expect("no pubspec.yaml must warn");
    assert!(warning.contains("pubspec.yaml"));
    assert!(warning.contains(&tmp.path().display().to_string()));
}

#[test]
fn a_real_dart_project_gets_no_warning() {
    let tmp = tempfile::TempDir::new().unwrap();
    std::fs::write(tmp.path().join("pubspec.yaml"), "name: app\n").unwrap();
    assert!(project_warning(tmp.path()).is_none());
}

// ─── FINDING 5: --offline must skip the manifest fetch entirely ────────

#[test]
fn offline_never_fetches_a_manifest() {
    let o = DoctorOptions {
        offline: true,
        ..opts()
    };
    assert!(maybe_fetch_manifest(&o, host::Os::MacOs).is_none());
}

// ─── run() must exit 2 (not 1) on a usage error ─────────────────────
//
// exit 1 is documented as "warnings" — a CI gate written as
// `falcon doctor "$p"; [ $? -le 1 ] && proceed` treats exit 1 as safe
// to continue. A typo'd --only used to be a `validate_check_names`
// `Err` that propagated all the way to main.rs's catch-all handler,
// which prints "error: ..." and exits 1 — reporting a usage mistake as
// a mere warning. clap's own usage errors (e.g. an unknown --channel)
// already exit 2, so `run()`'s own validation must match that, not 1.

#[test]
fn an_unknown_only_name_makes_run_exit_two_not_one() {
    let tmp = tempfile::TempDir::new().unwrap();
    let o = DoctorOptions {
        root: tmp.path().to_path_buf(),
        only: vec!["bogus".into()],
        ..opts()
    };
    assert_eq!(
        run(&o).unwrap(),
        2,
        "a typo'd --only is a usage error, not a warning"
    );
}

#[test]
fn an_unknown_skip_name_makes_run_exit_two_not_one() {
    let tmp = tempfile::TempDir::new().unwrap();
    let o = DoctorOptions {
        root: tmp.path().to_path_buf(),
        skip: vec!["bogus".into()],
        ..opts()
    };
    assert_eq!(run(&o).unwrap(), 2);
}

#[test]
fn a_nonexistent_path_makes_run_exit_two_not_one() {
    let o = DoctorOptions {
        root: PathBuf::from("/no/such/path/falcon-doctor-exit-code-test"),
        ..opts()
    };
    assert_eq!(
        run(&o).unwrap(),
        2,
        "a nonexistent path is a usage error, not a warning"
    );
}

// ─── DoctorOptions::silent: apply() must not write to stdout ──────────
//
// MCP stdio speaks JSON-RPC over stdout, so a stray `println!` reached
// while executing a fix would corrupt that stream. These tests prove
// the suppression is real — not just that `apply()`'s return value is
// unaffected — by actually capturing stdout.
//
// `apply()` is private, so this can only be driven from inside the
// crate, in the shared `--lib` test binary that hundreds of unrelated
// tests run in concurrently across threads. Redirecting real stdout
// in-process here would race with all of them. So each test below
// re-execs this exact test binary, filtered to just itself, and reads
// back that lone child process's own stdout pipe — which nothing else
// can write to, by construction of `std::process::Command`.

/// A `Check` stub whose `.plan()` returns a fixed plan regardless of
/// decisions, so these tests exercise `apply()` itself, not any real
/// check's probing logic.
struct FixedPlanCheck(Plan);

impl Check for FixedPlanCheck {
    fn id(&self) -> &'static str {
        "fixture"
    }
    fn probe(&self, _ctx: &CheckContext) -> CheckResult {
        unreachable!("apply() never calls probe()")
    }
    fn plan(
        &self,
        _ctx: &CheckContext,
        _decisions: &HashMap<String, String>,
    ) -> std::result::Result<Plan, String> {
        Ok(self.0.clone())
    }
}

fn silent_test_opts(silent: bool) -> DoctorOptions {
    DoctorOptions {
        yes: true,
        silent,
        ..opts()
    }
}

fn handoff_plan(command: &str) -> Plan {
    Plan {
        check_id: "fixture".into(),
        steps: vec![Step::Handoff {
            id: "licenses".into(),
            reason: "test fixture".into(),
            command: command.into(),
            docs_url: "https://example.test".into(),
            verify: Probe {
                program: "true".into(),
                args: vec![],
            },
        }],
    }
}

fn path_hint_plan(dir: &str) -> Plan {
    Plan {
        check_id: "fixture".into(),
        steps: vec![Step::PathHint {
            id: "path".into(),
            dir: PathBuf::from(dir),
            rc_file: None,
        }],
    }
}

/// Re-exec this exact test binary, filtered to run only
/// `qualified_test_name` (a `mod::path::fn_name` as `cargo test --lib
/// -- --list` prints it), single-threaded. The returned `Output`'s
/// `stdout` is that lone child's real, unshared stdout stream.
fn run_as_solitary_child(qualified_test_name: &str) -> std::process::Output {
    let exe = std::env::current_exe().expect("test binary path");
    std::process::Command::new(&exe)
        .args([
            "--exact",
            qualified_test_name,
            "--nocapture",
            "--test-threads=1",
        ])
        .env("FALCON_DOCTOR_STDOUT_CHILD", "1")
        .output()
        .expect("failed to re-exec test binary for stdout capture")
}

#[test]
fn silent_suppresses_the_awaiting_manual_print_but_not_the_outcome() {
    if std::env::var_os("FALCON_DOCTOR_STDOUT_CHILD").is_none() {
        let out = run_as_solitary_child(
            "doctor::tests::silent_suppresses_the_awaiting_manual_print_but_not_the_outcome",
        );
        assert!(
            out.status.success(),
            "child test failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("run-this-when-not-silent"),
            "control case: a non-silent apply() must still print the \
                 AwaitingManual command, or this test can't tell suppression \
                 from a broken capture:\n{stdout}"
        );
        assert!(
            !stdout.contains("run-this-when-silent"),
            "silent execution must not print the AwaitingManual message \
                 to stdout — over MCP stdio that would corrupt the JSON-RPC \
                 stream:\n{stdout}"
        );
        return;
    }

    let ctx = fake_ctx(std::path::Path::new("."), "");
    let decisions = HashMap::new();

    let silent_check = FixedPlanCheck(handoff_plan("run-this-when-silent"));
    let (silent_outcomes, silent_hints) =
        apply(&silent_check, &ctx, &decisions, &silent_test_opts(true)).unwrap();
    assert_eq!(
        silent_outcomes,
        vec![Outcome::AwaitingManual {
            command: "run-this-when-silent".into()
        }],
        "silent must not change what apply() returns"
    );
    assert!(silent_hints.is_empty());

    let verbose_check = FixedPlanCheck(handoff_plan("run-this-when-not-silent"));
    let (verbose_outcomes, _) =
        apply(&verbose_check, &ctx, &decisions, &silent_test_opts(false)).unwrap();
    assert_eq!(
        verbose_outcomes,
        vec![Outcome::AwaitingManual {
            command: "run-this-when-not-silent".into()
        }]
    );
}

#[test]
fn dry_run_never_returns_a_path_hint_for_an_sdk_it_did_not_install() {
    // `apply()`'s hint gate used to fire on any non-`Failed` outcome, and
    // a dry run's outcomes are all `Skipped` (never `Failed`) — so the
    // old gate told the user to add a PATH entry for a directory that
    // was never written, because nothing was ever installed.
    let ctx = fake_ctx(std::path::Path::new("."), "");
    let decisions = HashMap::new();
    let check = FixedPlanCheck(path_hint_plan("/tmp/falcon-test-dry-run-marker-dir"));
    let opts = DoctorOptions {
        dry_run: true,
        ..opts()
    };
    let (outcomes, hints) = apply(&check, &ctx, &decisions, &opts).unwrap();
    assert!(
        outcomes
            .iter()
            .all(|o| matches!(o, Outcome::Skipped { .. })),
        "a dry run must execute nothing: {:?}",
        outcomes
    );
    assert!(
        hints.is_empty(),
        "a dry run must not report a PATH hint for an SDK it never installed: {:?}",
        hints
    );
}

#[test]
fn silent_suppresses_the_path_hint_print_but_returns_it_as_data() {
    if std::env::var_os("FALCON_DOCTOR_STDOUT_CHILD").is_none() {
        let out = run_as_solitary_child(
            "doctor::tests::silent_suppresses_the_path_hint_print_but_returns_it_as_data",
        );
        assert!(
            out.status.success(),
            "child test failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("falcon-test-verbose-marker-dir"),
            "control case: a non-silent apply() must still print the \
                 PATH hint, or this test can't tell suppression from a \
                 broken capture:\n{stdout}"
        );
        assert!(
            !stdout.contains("falcon-test-silent-marker-dir"),
            "silent execution must not print the PATH hint to stdout — \
                 over MCP stdio that would corrupt the JSON-RPC stream:\n{stdout}"
        );
        return;
    }

    let ctx = fake_ctx(std::path::Path::new("."), "");
    let decisions = HashMap::new();

    let silent_check = FixedPlanCheck(path_hint_plan("/tmp/falcon-test-silent-marker-dir"));
    let (silent_outcomes, silent_hints) =
        apply(&silent_check, &ctx, &decisions, &silent_test_opts(true)).unwrap();
    assert_eq!(
        silent_outcomes,
        vec![Outcome::Done {
            step_id: "path".into()
        }]
    );
    assert_eq!(
        silent_hints.len(),
        1,
        "the hint must still reach the caller as data when silent"
    );
    assert!(
        silent_hints[0].contains("falcon-test-silent-marker-dir"),
        "the returned hint must describe the actual install dir: {}",
        silent_hints[0]
    );

    let verbose_check = FixedPlanCheck(path_hint_plan("/tmp/falcon-test-verbose-marker-dir"));
    let (_, verbose_hints) =
        apply(&verbose_check, &ctx, &decisions, &silent_test_opts(false)).unwrap();
    assert_eq!(verbose_hints.len(), 1);
    assert!(verbose_hints[0].contains("falcon-test-verbose-marker-dir"));
}

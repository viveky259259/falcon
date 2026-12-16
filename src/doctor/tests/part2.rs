use super::*;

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

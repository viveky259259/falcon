
#[test]
fn reload_summary_fills_empty_restart_message_and_flags_zero_libraries() {
    let (m, h) = reload_summary(true, true, Some(""));
    assert_eq!(m.as_deref(), Some("Hot restart done; app state was reset"));
    assert!(h.is_none());
    let (m, h) = reload_summary(false, true, Some("Reloaded 0 of 754 libraries in 54ms."));
    assert_eq!(m.as_deref(), Some("Reloaded 0 of 754 libraries in 54ms."));
    assert!(h.unwrap().contains("No Dart library changed"));
    let (_, h) = reload_summary(false, true, Some("Reloaded 1 of 754 libraries in 80ms."));
    assert!(h.is_none());
    assert_eq!(reload_summary(false, false, None), (None, None));
}

use super::*;

#[test]
fn sessions_are_chosen_by_project_and_ambiguity_is_refused() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let both = [a.path(), b.path()];
    assert_eq!(select_index(&both, Some(b.path())), Ok(Some(1)));
    assert_eq!(select_index(&both, Some(Path::new("/elsewhere"))), Ok(None));
    let err = select_index(&both, None).unwrap_err();
    assert!(err.contains("pass `path`"), "{err}");
    assert_eq!(select_index(&both[..1], None), Ok(Some(0)));
    assert_eq!(select_index(&[], None), Ok(None));
}

#[test]
fn run_app_rejects_a_directory_without_pubspec() {
    let dir = tempfile::tempdir().unwrap();
    let args = RunAppArgs {
        path: dir.path().display().to_string(),
        device: None,
        target: None,
        flavor: None,
        extra_args: vec![],
        timeout_secs: 10,
        permissions: vec![],
    };
    assert!(run_app(args).unwrap_err().contains("pubspec.yaml"));
}

#[test]
fn run_app_rejects_unknown_permissions_before_starting() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("pubspec.yaml"), "name: app\n").unwrap();
    let args: RunAppArgs = serde_json::from_value(json!({
        "path": dir.path().display().to_string(),
        "permissions": ["camera", "bluetooth"],
    }))
    .unwrap();
    let err = run_app(args).unwrap_err();
    assert!(err.contains("Unknown permission `bluetooth`"), "{err}");
}

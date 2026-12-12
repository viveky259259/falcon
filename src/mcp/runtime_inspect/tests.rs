
use super::*;

#[test]
fn every_tool_is_refused_remotely() {
    for def in definitions() {
        let err = dispatch(&def.name, &json!({}), Trust::Remote)
            .expect("owned tool")
            .unwrap_err();
        assert!(err.contains("not permitted"), "{}: {}", def.name, err);
    }
}

#[test]
fn schemas_are_strict_objects() {
    for def in definitions() {
        assert_eq!(def.input_schema["type"], "object", "{}", def.name);
        assert_eq!(
            def.input_schema["additionalProperties"],
            json!(false),
            "{}",
            def.name
        );
    }
}

#[test]
fn unknown_args_are_rejected() {
    for name in [
        "reload",
        "widget_tree",
        "logs",
        "tree_diff",
        "app_metrics",
        "journey",
        "run_app",
        "stop_app",
    ] {
        let err = dispatch(name, &json!({"bogus": 1}), Trust::Local)
            .unwrap()
            .unwrap_err();
        assert!(
            err.contains("bogus") || err.contains("unknown field") || err.contains("takes none"),
            "{name}: {err}"
        );
    }
}

#[test]
fn app_metrics_validates_kind() {
    let err = execute_app_metrics(&json!({})).unwrap_err();
    assert!(err.contains("required"), "{}", err);
    let err = execute_app_metrics(&json!({"kind": "gpu"})).unwrap_err();
    assert!(err.contains("Unknown kind"), "{}", err);
}

#[test]
fn verify_requires_target_and_device() {
    let err = execute_verify(&json!({"path": "."})).unwrap_err();
    assert!(err.contains("missing field"), "{}", err);
}

#[test]
fn widget_tree_rejects_unknown_mode() {
    let err = execute_widget_tree(&json!({"attach": "http://127.0.0.1:1/x=/", "mode": "xml"}))
        .unwrap_err();
    assert!(err.contains("Unknown mode"), "{}", err);
}

#[test]
fn not_ours_returns_none() {
    assert!(dispatch("lint_file", &json!({}), Trust::Local).is_none());
}

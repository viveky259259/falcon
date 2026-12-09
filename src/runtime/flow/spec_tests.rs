//! Tests for the flow format.

use super::*;
use serde_json::json;

const LOGIN: &str = r#"
name: login
vars:
  EMAIL: demo@example.com
  PIN: 1234
  PASSWORD: { env: DEMO_PASSWORD, secret: true }
steps:
  - tap: { find: { text: Sign in } }
  - name: enter email
    type: { find: { key: email }, text: "${EMAIL}" }
  - type: { find: { key: password }, text: "${PASSWORD}", submit: true }
  - wait_for: { find: { text: Welcome }, timeout_ms: 8000 }
  - assert_visible: { find: { type: AppBar } }
  - assert_not_visible: { find: { text: Error } }
  - assert_text: { find: { key: greeting }, contains: "${EMAIL}" }
  - scroll: { find: { text: Item 40 } }
  - scroll: { dy: 300 }
  - long_press: { find: { text: Item 40 }, index: 0 }
  - screenshot: home
  - screenshot
  - reload
  - reload: { full_restart: true }
  - back
  - deeplink: { uri: "falconprobe://app/details", cold: true, expect_route: /details }
"#;

#[test]
fn parses_every_step_kind_from_yaml() {
    let flow = parse(LOGIN, Format::Yaml).unwrap();
    assert_eq!(flow.name, "login");
    let kinds: Vec<&str> = flow.steps.iter().map(|s| s.step.kind()).collect();
    for kind in STEP_KINDS {
        assert!(kinds.contains(kind), "missing {kind}");
    }
    assert_eq!(flow.steps[1].name.as_deref(), Some("enter email"));
    assert_eq!(
        flow.steps[10].step,
        Step::Screenshot(ScreenshotStep {
            name: Some("home".into())
        })
    );
    assert_eq!(
        flow.steps[11].step,
        Step::Screenshot(ScreenshotStep::default())
    );
    assert_eq!(
        flow.steps[13].step,
        Step::Reload(ReloadStep { full_restart: true })
    );
    assert_eq!(flow.vars["PIN"], VarSpec::Value("1234".into()));
    assert!(flow.vars["PASSWORD"].is_secret());
    match &flow.steps[3].step {
        Step::WaitFor(w) => assert_eq!(w.timeout_ms, 8000),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn json_and_yaml_read_the_same_flow() {
    let json_text = r#"{"name": "x", "steps": [{"tap": {"find": {"key": "go"}}}, "back"]}"#;
    let yaml_text = "name: x\nsteps:\n  - tap: { find: { key: go } }\n  - back\n";
    assert_eq!(
        parse(json_text, Format::Json).unwrap(),
        parse(yaml_text, Format::Yaml).unwrap()
    );
}

#[test]
fn rejects_bad_steps_with_the_step_number() {
    let err = |v: Value| format!("{:#}", from_value(v).unwrap_err());
    let e = err(json!({"steps": [{"back": {}}, {"fly": {}}]}));
    assert!(
        e.contains("step 2") && e.contains("Unknown step `fly`"),
        "{e}"
    );
    let e = err(json!({"steps": [{"tap": {"find": {}}}]}));
    assert!(e.contains("at least one field"), "{e}");
    let e = err(json!({"steps": [{"tap": {"find": {"txt": "a"}}}]}));
    assert!(e.contains("unknown field"), "{e}");
    let e = err(json!({"steps": [{"tap": {"find": {"text": "a"}}, "back": {}}]}));
    assert!(e.contains("exactly one action"), "{e}");
    let e = err(json!({"steps": [{"assert_text": {"find": {"key": "a"}}}]}));
    assert!(e.contains("equals"), "{e}");
    let e = err(json!({"steps": [{"scroll": {}}]}));
    assert!(e.contains("dx"), "{e}");
    let e = err(json!({"steps": []}));
    assert!(e.contains("at least one step"), "{e}");
    let e = err(json!({"steps": ["back"], "retries": 3}));
    assert!(e.contains("Unknown flow field `retries`"), "{e}");
    let e = err(json!({"steps": [{"wait_for": {"find": {"key": "a"}, "timeout_ms": 999999}}]}));
    assert!(e.contains("at most"), "{e}");
}

#[test]
fn rejects_bad_variables() {
    let e = from_value(json!({"vars": {"a-b": "x"}, "steps": ["back"]})).unwrap_err();
    assert!(e.to_string().contains("Invalid variable name"), "{e}");
    let e = from_value(json!({"vars": {"A": {"value": "x", "hidden": true}}, "steps": ["back"]}))
        .unwrap_err();
    assert!(e.to_string().contains("no other fields"), "{e}");
}

#[test]
fn name_defaults_and_args_json_is_compact() {
    let flow = from_value(json!({"steps": [{"tap": {"find": {"text": "OK"}}}]})).unwrap();
    assert_eq!(flow.name, "flow");
    assert_eq!(flow.steps[0].step.args_json(), r#"{"find":{"text":"OK"}}"#);
    assert_eq!(flow.steps[0].step.kind(), "tap");
}

#[test]
fn undefined_vars_are_listed_once() {
    let flow = from_value(json!({"steps": [
        {"type": {"find": {"key": "a"}, "text": "${A}${B}"}},
        {"assert_text": {"find": {"text": "${B}"}, "equals": "${C}"}}
    ]}))
    .unwrap();
    assert_eq!(flow.undefined_vars(&|n| n == "A"), vec!["B", "C"]);
}

#[test]
fn deeplink_steps_parse_with_defaults_and_are_validated() {
    let flow = from_value(json!({"steps": [
        {"deeplink": {"uri": "app://x/details?id=${ID}"}},
        {"deeplink": {"uri": "app://x/", "cold": true, "expect_route": "/", "timeout_ms": 20000}}
    ]}))
    .unwrap();
    match &flow.steps[0].step {
        Step::Deeplink(d) => {
            assert!(!d.cold);
            assert_eq!(d.timeout_ms, 10_000);
            assert_eq!(d.expect_route, None);
        }
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(flow.steps[1].step.kind(), "deeplink");
    assert_eq!(flow.undefined_vars(&|_| false), vec!["ID"]);
    let e = format!(
        "{:#}",
        from_value(json!({"steps": [{"deeplink": {"uri": "details"}}]})).unwrap_err()
    );
    assert!(e.contains("must be a link"), "{e}");
    let e = format!(
        "{:#}",
        from_value(json!({"steps": [{"deeplink": {"uri": "a://b", "timeout_ms": 999999}}]}))
            .unwrap_err()
    );
    assert!(e.contains("at most"), "{e}");
    let e = format!(
        "{:#}",
        from_value(json!({"steps": [{"deeplink": {"uri": "a://b", "warm": true}}]})).unwrap_err()
    );
    assert!(e.contains("warm"), "{e}");
}

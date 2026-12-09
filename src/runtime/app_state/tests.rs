use super::diff::route_restored;
use super::snapshot::{compact_element, parse_route_records, route_settled, FieldValue};
use super::*;
use serde_json::json;

fn snap(route: Option<&str>, screen: &[&str], fields: &[(Option<&str>, &str)]) -> Snapshot {
    Snapshot {
        route: route.map(str::to_string),
        routes: route.map(|r| vec![r.to_string()]).unwrap_or_default(),
        screen: screen.iter().map(|s| s.to_string()).collect(),
        fields: fields
            .iter()
            .map(|(k, v)| FieldValue {
                key: k.map(str::to_string),
                value: v.to_string(),
            })
            .collect(),
    }
}

#[test]
fn routes_match_ignoring_trailing_slash_and_unasked_query() {
    assert!(route_matches("/details", "/details"));
    assert!(route_matches("/details/", "/details"));
    assert!(route_matches("/", "/"));
    assert!(route_matches("/item/7", "/item/7?ref=mail"));
    assert!(route_matches("/item/7", "/item/7#top"));
    assert!(!route_matches("/item/7?ref=a", "/item/7?ref=b"));
    assert!(!route_matches("/details", "/"));
    assert!(!route_matches("/details", "/details/edit"));
    assert!(!route_matches("", "/"));
}

#[test]
fn polling_stops_on_a_change_or_the_expected_route() {
    assert!(route_settled(Some("/"), Some("/details"), None));
    assert!(!route_settled(Some("/"), Some("/"), None));
    assert!(!route_settled(Some("/"), None, None));
    assert!(route_settled(None, Some("/"), None));
    // An expectation waits for that route, even when the route already
    // changed to something else.
    assert!(!route_settled(Some("/"), Some("/login"), Some("/details")));
    assert!(route_settled(
        Some("/details"),
        Some("/details"),
        Some("/details")
    ));
}

#[test]
fn helper_route_records_give_routes_and_fields() {
    let raw = "ROUTE\u{1f}/\u{1f}/details\u{1e}FIELD\u{1f}details_name\u{1f}hello falcon\u{1e}FIELD\u{1f}\u{1f}";
    let (routes, fields) = parse_route_records(raw);
    assert_eq!(routes, vec!["/", "/details"]);
    assert_eq!(
        fields,
        vec![
            FieldValue {
                key: Some("details_name".into()),
                value: "hello falcon".into()
            },
            FieldValue {
                key: None,
                value: String::new()
            },
        ]
    );
    let (routes, fields) = parse_route_records("ROUTE");
    assert!(routes.is_empty() && fields.is_empty());
    assert_eq!(parse_route_records("ERR\u{1f}no root").0.len(), 0);
}

#[test]
fn elements_are_compacted() {
    assert_eq!(
        compact_element(&json!({"type": "Text", "label": "Details", "rect": [0, 0, 1, 1]})),
        "Text \"Details\""
    );
    assert_eq!(
        compact_element(&json!({"type": "TextField", "label": "Name", "key": "details_name"})),
        "TextField \"Name\" key=details_name"
    );
    assert_eq!(
        compact_element(&json!({"type": "Icon", "label": ""})),
        "Icon"
    );
}

#[test]
fn lost_state_lists_route_fields_and_screen_elements() {
    let before = snap(
        Some("/plain"),
        &[
            "Text \"Plain form\"",
            "TextField \"hello\" key=plain_note",
            "Text \"hello\"",
        ],
        &[(Some("plain_note"), "hello")],
    );
    let after = snap(
        Some("/"),
        &["Text \"Home\"", "ElevatedButton \"Open details\""],
        &[],
    );
    let lost = lost_state(&before, &after);
    assert_eq!(
        lost,
        vec![
            Lost::Route {
                before: "/plain".into(),
                after: Some("/".into())
            },
            Lost::Field {
                key: Some("plain_note".into()),
                before: "hello".into(),
                after: None
            },
            Lost::Screen {
                element: "Text \"Plain form\"".into()
            },
        ]
    );
    assert_eq!(route_restored(&before, &after), Some(false));
    let v = serde_json::to_value(&lost[1]).unwrap();
    assert_eq!(v["what"], "field");
    assert_eq!(v["key"], "plain_note");
}

#[test]
fn restored_state_loses_nothing() {
    let before = snap(
        Some("/details"),
        &[
            "Text \"Details\"",
            "TextField \"hello falcon\" key=details_name",
        ],
        &[(Some("details_name"), "hello falcon")],
    );
    assert!(lost_state(&before, &before.clone()).is_empty());
    assert_eq!(route_restored(&before, &before), Some(true));
    // A field that came back empty is lost; an empty one loses nothing.
    let after = snap(
        Some("/details"),
        &["Text \"Details\"", "TextField \"Name\" key=details_name"],
        &[(Some("details_name"), "")],
    );
    let lost = lost_state(&before, &after);
    assert_eq!(
        lost,
        vec![Lost::Field {
            key: Some("details_name".into()),
            before: "hello falcon".into(),
            after: Some(String::new())
        }]
    );
    let empty = snap(Some("/details"), &[], &[(None, "")]);
    assert!(lost_state(&empty, &snap(Some("/details"), &[], &[])).is_empty());
}

#[test]
fn unkeyed_fields_match_by_position_and_unknown_routes_are_not_judged() {
    let before = snap(None, &[], &[(None, "a"), (None, "b")]);
    let after = snap(None, &[], &[(None, "a"), (None, "")]);
    let lost = lost_state(&before, &after);
    assert_eq!(lost.len(), 1);
    assert!(matches!(&lost[0], Lost::Field { before, .. } if before == "b"));
    assert_eq!(route_restored(&before, &after), None);
}

#[test]
fn unsupported_targets_say_why() {
    let mac = unsupported("deep_link", &NativeTarget::MacOs);
    assert!(
        mac.starts_with("deep_link is not supported for macos"),
        "{mac}"
    );
    let phone = crate::runtime::native::classify("00008030-001A2B3C4D5E6F70", None, None);
    let err = unsupported("deep_link", &phone);
    assert!(
        err.contains("ios-device") && err.contains("simulator"),
        "{err}"
    );
    let web = crate::runtime::native::classify("chrome", None, None);
    assert!(unsupported("deep_link", &web).contains("not supported for web"));
    let dir = tempfile::tempdir().unwrap();
    let err = AppTarget::resolve(&web, dir.path(), "deep_link").unwrap_err();
    assert!(err.contains("not supported for web"), "{err}");
    let shut = NativeTarget::IosSimulator {
        udid: "U".into(),
        name: "iPhone".into(),
        booted: false,
    };
    assert!(AppTarget::resolve(&shut, dir.path(), "deep_link")
        .unwrap_err()
        .contains("not booted"));
}

#[test]
fn targets_read_the_app_id_from_the_project() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("android/app")).unwrap();
    std::fs::write(
        dir.path().join("android/app/build.gradle.kts"),
        "android { defaultConfig {\n applicationId = \"dev.falcon.p\"\n } }",
    )
    .unwrap();
    let t = AppTarget::resolve(
        &NativeTarget::AndroidEmulator {
            serial: "emulator-5554".into(),
        },
        dir.path(),
        "deep_link",
    )
    .unwrap();
    assert_eq!(t.app_id(), "dev.falcon.p");
    assert_eq!(t.device(), "emulator-5554");
    assert_eq!(t.kind(), "android");
    let sim = NativeTarget::IosSimulator {
        udid: "U".into(),
        name: "iPhone".into(),
        booted: true,
    };
    // No ios/ directory: the bundle id can't be read.
    assert!(AppTarget::resolve(&sim, dir.path(), "deep_link").is_err());
}

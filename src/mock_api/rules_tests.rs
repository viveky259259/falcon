use super::*;
use serde_json::json;

fn rule(v: serde_json::Value) -> MockRule {
    serde_json::from_value(v).unwrap()
}

fn req(method: &str, host: Option<&str>, path: &str, query: Option<&str>) -> RequestInfo {
    RequestInfo {
        method: method.into(),
        host: host.map(str::to_string),
        port: Some(443),
        path: path.into(),
        query: query.map(str::to_string),
    }
}

#[test]
fn defaults_are_any_method_and_200() {
    let r = rule(json!({"path": "/orders"}));
    assert_eq!(r.method, "*");
    assert_eq!(r.status, 200);
    assert!(r.matches(&req("DELETE", None, "/orders", None)));
}

#[test]
fn method_is_case_insensitive() {
    let r = rule(json!({"method": "get", "path": "/orders"}));
    assert!(r.matches(&req("GET", None, "/orders", None)));
    assert!(!r.matches(&req("POST", None, "/orders", None)));
}

#[test]
fn path_patterns() {
    let cases = [
        ("/orders", "/orders", true),
        ("/orders", "/orders/", true),
        ("/orders", "/orders/1", false),
        ("/orders/*", "/orders/42", true),
        ("/orders/:id", "/orders/42", true),
        ("/orders/{id}/items", "/orders/42/items", true),
        ("/orders/*", "/orders", false),
        ("/orders/*", "/orders/42/items", false),
        ("/api/**", "/api", true),
        ("/api/**", "/api/v1/users/3", true),
        ("/api/**", "/apix", false),
        ("/", "/", true),
        ("/**", "/anything/at/all", true),
    ];
    for (pattern, path, want) in cases {
        let r = rule(json!({"path": pattern}));
        assert_eq!(
            r.matches(&req("GET", None, path, None)),
            want,
            "{pattern} vs {path}"
        );
    }
}

#[test]
fn host_patterns() {
    let exact = rule(json!({"path": "/x", "host": "API.example.com"}));
    assert!(exact.matches(&req("GET", Some("api.example.com"), "/x", None)));
    assert!(!exact.matches(&req("GET", Some("cdn.example.com"), "/x", None)));
    assert!(!exact.matches(&req("GET", None, "/x", None)));
    let wild = rule(json!({"path": "/x", "host": "*.example.com"}));
    assert!(wild.matches(&req("GET", Some("cdn.example.com"), "/x", None)));
    assert!(!wild.matches(&req("GET", Some("example.com"), "/x", None)));
    assert!(!wild.matches(&req("GET", Some("badexample.com"), "/x", None)));
    let port = rule(json!({"path": "/x", "host": "api.example.com:8443"}));
    assert!(!port.matches(&req("GET", Some("api.example.com"), "/x", None)));
}

#[test]
fn query_must_contain_required_params() {
    let r = rule(json!({"path": "/s", "query": {"page": "2", "q": "*"}}));
    assert!(r.matches(&req("GET", None, "/s", Some("q=shoes&page=2"))));
    assert!(r.matches(&req("GET", None, "/s", Some("page=2&q=a%20b&x=1"))));
    assert!(!r.matches(&req("GET", None, "/s", Some("page=3&q=a"))));
    assert!(!r.matches(&req("GET", None, "/s", Some("page=2"))));
    assert!(!r.matches(&req("GET", None, "/s", None)));
}

#[test]
fn last_added_rule_wins_and_same_id_replaces() {
    let mut set = RuleSet::default();
    let base = Path::new(".");
    set.add(rule(json!({"path": "/orders", "body": []})), base)
        .unwrap();
    let id = set
        .add(
            rule(json!({"method": "GET", "path": "/orders", "status": 500})),
            base,
        )
        .unwrap();
    assert_eq!(id, "rule-2");
    let hit = set.find(&req("GET", None, "/orders", None)).unwrap();
    assert_eq!(hit.status, 500);
    // POST only matches the first rule.
    let hit = set.find(&req("POST", None, "/orders", None)).unwrap();
    assert_eq!(hit.status, 200);
    // Same id replaces in place of adding.
    set.add(
        rule(json!({"id": "rule-2", "path": "/orders", "status": 503})),
        base,
    )
    .unwrap();
    assert_eq!(set.rules().len(), 2);
    assert_eq!(
        set.find(&req("GET", None, "/orders", None)).unwrap().status,
        503
    );
    assert!(set.find(&req("GET", None, "/users", None)).is_none());
}

#[test]
fn explicit_ids_do_not_collide_with_generated_ones() {
    let mut set = RuleSet::default();
    let base = Path::new(".");
    set.add(rule(json!({"id": "rule-1", "path": "/a"})), base)
        .unwrap();
    let id = set.add(rule(json!({"path": "/b"})), base).unwrap();
    assert_eq!(id, "rule-2");
    assert_eq!(set.rules().len(), 2);
}

#[test]
fn invalid_rules_are_rejected() {
    let base = Path::new(".");
    let bad = [
        json!({"path": "orders"}),
        json!({"path": "/a/**/b"}),
        json!({"path": "/a", "method": "G T"}),
        json!({"path": "/a", "status": 42}),
        json!({"path": "/a", "body": {}, "body_text": "x"}),
        json!({"path": "/a", "delay_ms": 600000}),
        json!({"path": "/a", "headers": {"X-A": "1\r\nX-B: 2"}}),
        json!({"path": "/a", "headers": {"Content-Length": "5"}}),
        json!({"path": "/a", "body_file": "definitely-missing-file.json"}),
        json!({"path": "/a", "id": " "}),
    ];
    for v in bad {
        let r = rule(v.clone());
        assert!(r.validate(base).is_err(), "accepted {v}");
    }
}

#[test]
fn unknown_fields_are_rejected() {
    assert!(serde_json::from_value::<MockRule>(json!({"path": "/a", "staus": 500})).is_err());
}

#[test]
fn replace_all_is_atomic() {
    let mut set = RuleSet::default();
    let base = Path::new(".");
    set.add(rule(json!({"path": "/keep"})), base).unwrap();
    let err = set
        .replace_all(
            vec![rule(json!({"path": "/ok"})), rule(json!({"path": "bad"}))],
            base,
        )
        .unwrap_err();
    assert!(format!("{err:#}").contains("rule 2"), "{err:#}");
    assert_eq!(set.rules()[0].path, "/keep");
}

#[test]
fn rules_files_load_as_list_or_wrapped() {
    let dir = tempfile::tempdir().unwrap();
    let list = dir.path().join("list.yaml");
    std::fs::write(
        &list,
        "- method: GET\n  path: /orders\n  body: []\n- path: /fail\n  status: 500\n  delay_ms: 200\n",
    )
    .unwrap();
    let rules = load_rules_file(&list).unwrap();
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].body, Some(json!([])));
    assert_eq!(rules[1].delay_ms, 200);
    let wrapped = dir.path().join("w.json");
    std::fs::write(
        &wrapped,
        r#"{"rules": [{"path": "/a", "body": {"items": [1]}}]}"#,
    )
    .unwrap();
    assert_eq!(load_rules_file(&wrapped).unwrap().len(), 1);
    let bad = dir.path().join("bad.yaml");
    std::fs::write(&bad, "rules: 3\n").unwrap();
    assert!(load_rules_file(&bad).is_err());
}

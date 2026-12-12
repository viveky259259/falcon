use super::*;

#[test]
fn label_high() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 95,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_label(), "high");
}

#[test]
fn label_high_boundary() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 90,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_label(), "high");
}

#[test]
fn label_medium() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 80,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_label(), "medium");
}

#[test]
fn label_medium_boundary() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 70,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_label(), "medium");
}

#[test]
fn label_low() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 60,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_label(), "low");
}

#[test]
fn label_uncertain() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 30,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_label(), "uncertain");
}

#[test]
fn label_uncertain_zero() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 0,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_label(), "uncertain");
}

#[test]
fn color_high() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 100,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_color(), colored::Color::Green);
}

#[test]
fn color_medium() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 75,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_color(), colored::Color::Yellow);
}

#[test]
fn color_low() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 55,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_color(), colored::Color::Red);
}

#[test]
fn color_uncertain() {
    let r = ConfidenceResult {
        issue: make_issue("unused-code", "x", "a.dart"),
        confidence: 20,
        reason: String::new(),
        reducers: vec![],
    };
    assert_eq!(r.confidence_color(), colored::Color::BrightBlack);
}

#[test]
fn extract_name_basic() {
    assert_eq!(
        extract_name_from_message("'MyClass' appears to be unused"),
        "MyClass"
    );
}

#[test]
fn extract_name_no_quotes() {
    assert_eq!(extract_name_from_message("no quotes here"), "");
}

#[test]
fn extract_name_unclosed_quote() {
    // only one quote — no closing found
    assert_eq!(extract_name_from_message("'unclosed"), "");
}

#[test]
fn extract_name_empty_quotes() {
    assert_eq!(extract_name_from_message("'' appears unused"), "");
}

#[test]
fn extract_name_with_underscore_prefix() {
    assert_eq!(
        extract_name_from_message("'_privateHelper' appears to be unused"),
        "_privateHelper"
    );
}

#[test]
fn interface_name_base() {
    assert!(is_common_interface_name("AnimalBase"));
}

#[test]
fn interface_name_mixin() {
    assert!(is_common_interface_name("LoggableMixin"));
}

#[test]
fn interface_name_interface() {
    assert!(is_common_interface_name("PaymentInterface"));
}

#[test]
fn interface_name_protocol() {
    assert!(is_common_interface_name("SerializationProtocol"));
}

#[test]
fn interface_name_delegate() {
    assert!(is_common_interface_name("NavigationDelegate"));
}

#[test]
fn interface_name_factory() {
    assert!(is_common_interface_name("WidgetFactory"));
}

#[test]
fn interface_name_strategy() {
    assert!(is_common_interface_name("SortStrategy"));
}

#[test]
fn interface_name_observer() {
    assert!(is_common_interface_name("EventObserver"));
}

#[test]
fn interface_name_listener() {
    assert!(is_common_interface_name("ClickListener"));
}

#[test]
fn interface_name_plain_does_not_match() {
    assert!(!is_common_interface_name("MyHelper"));
}

#[test]
fn interface_name_empty() {
    assert!(!is_common_interface_name(""));
}

#[test]
fn plain_unused_code_scores_95() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("widget.dart");
    std::fs::write(&file, "void foo() {}").unwrap();
    let issues = vec![make_issue(
        "unused-code",
        "widget appears unused",
        file.to_str().unwrap(),
    )];
    let results = score_unused_issues(&issues, dir.path());
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].confidence, 95);
    assert!(results[0].reducers.is_empty());
    assert!(results[0].reason.contains("No dynamic patterns"));
}

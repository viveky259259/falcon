use super::*;

#[test]
fn semantics_label_rule_metadata() {
    let rule = EnsureSemanticsLabel;
    assert_eq!(rule.name(), "ensure-semantics-label");
    assert!(!rule.description().is_empty());
    assert_eq!(rule.default_severity(), crate::config::Severity::Warning);
}

#[test]
fn image_semantics_rule_metadata() {
    let rule = EnsureImageSemantics;
    assert_eq!(rule.name(), "ensure-image-semantics");
    assert!(!rule.description().is_empty());
    assert_eq!(rule.default_severity(), crate::config::Severity::Warning);
}

#[test]
fn touch_target_rule_metadata() {
    let rule = EnsureTouchTargetSize;
    assert_eq!(rule.name(), "ensure-touch-target-size");
    assert!(!rule.description().is_empty());
    assert_eq!(rule.default_severity(), crate::config::Severity::Info);
}

#[test]
fn gesture_detector_without_semantics_flags_issue() {
    let source = r#"
Widget build(BuildContext context) {
  return GestureDetector(
    onTap: () {},
    child: Text('tap me'),
  );
}
"#;
    let issues = parse_and_check_semantics(source);
    assert!(
        !issues.is_empty(),
        "GestureDetector without semantics should be flagged"
    );
    assert!(issues[0].rule == "ensure-semantics-label");
    assert!(issues[0].message.contains("GestureDetector"));
}

#[test]
fn inkwell_without_semantics_flags_issue() {
    let source = r#"
Widget build(BuildContext context) {
  return InkWell(
    onTap: () {},
    child: Text('tap'),
  );
}
"#;
    let issues = parse_and_check_semantics(source);
    assert!(
        !issues.is_empty(),
        "InkWell without semantics should be flagged"
    );
    assert!(issues[0].message.contains("InkWell"));
}

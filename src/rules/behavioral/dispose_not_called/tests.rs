
use super::*;
use crate::parser::DartParser;
use crate::resolver::{ResolvedClass, ResolverIndex};
use std::path::PathBuf;

#[test]
fn rule_metadata_is_present() {
    let rule = DisposeNotCalled;
    assert_eq!(rule.name(), "dispose-not-called");
    assert!(!rule.description().is_empty());
    assert!(matches!(rule.default_severity(), Severity::Error));
}

#[test]
fn plain_check_returns_empty_without_resolver_context() {
    let rule = DisposeNotCalled;
    let source = r#"
class _MyWidgetState extends State<MyWidget> {
  final c = TextEditingController();
}
"#;
    let mut parser = DartParser::new().unwrap();
    let tree = parser.parse(source).unwrap();
    let issues = rule.check(tree.root_node(), source, &PathBuf::from("lib/foo.dart"));
    assert!(
        issues.is_empty(),
        "plain per-file hook must wait for resolver context"
    );
}

fn check_with_index(source: &str, file: PathBuf, index: &ResolverIndex) -> Vec<Issue> {
    let rule = DisposeNotCalled;
    let mut parser = DartParser::new().unwrap();
    let tree = parser.parse(source).unwrap();
    let resolver = index.resolver_for_file(&file, source);
    let context = RuleContext {
        resolver_index: Some(index),
        resolver: Some(&resolver),
    };
    rule.check_with_context(tree.root_node(), source, &file, &context)
}

fn class(name: &str, file: &str, superclass: Option<&str>, methods: &[&str]) -> ResolvedClass {
    ResolvedClass {
        name: name.to_string(),
        file: PathBuf::from(file),
        line: 1,
        superclass: superclass.map(ToString::to_string),
        mixins: Vec::new(),
        interfaces: Vec::new(),
        methods: methods.iter().map(|method| method.to_string()).collect(),
    }
}

#[test]
fn context_flags_state_subclass_missing_dispose() {
    let file = PathBuf::from("lib/screen.dart");
    let index = ResolverIndex::new(vec![class(
        "_ScreenState",
        "lib/screen.dart",
        Some("State"),
        &[],
    )]);
    let issues = check_with_index(
        r#"
class _ScreenState extends State<W> {
  final TextEditingController controller = TextEditingController();
}
"#,
        file,
        &index,
    );

    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "dispose-not-called");
    assert!(issues[0].message.contains("requires a dispose() override"));
}

#[test]
fn context_flags_transitive_state_subclass_missing_dispose() {
    let file = PathBuf::from("lib/screen.dart");
    let index = ResolverIndex::new(vec![
        class("BaseState", "lib/base.dart", Some("State"), &[]),
        class("_ScreenState", "lib/screen.dart", Some("BaseState"), &[]),
    ]);
    let issues = check_with_index(
        r#"
class _ScreenState extends BaseState {
  final TextEditingController controller = TextEditingController();
}
"#,
        file,
        &index,
    );

    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "dispose-not-called");
    assert!(issues[0].message.contains("requires a dispose() override"));
}

#[test]
fn context_flags_dispose_without_super_dispose() {
    let file = PathBuf::from("lib/screen.dart");
    let index = ResolverIndex::new(vec![class(
        "_ScreenState",
        "lib/screen.dart",
        Some("State"),
        &["dispose"],
    )]);
    let issues = check_with_index(
        r#"
class _ScreenState extends State<W> {
  late FocusNode focusNode;

  @override
  void dispose() {
    focusNode.dispose();
  }
}
"#,
        file,
        &index,
    );

    assert_eq!(issues.len(), 1);
    assert!(issues[0].message.contains("does not call super.dispose()"));
}

#[test]
fn context_allows_proper_dispose() {
    let file = PathBuf::from("lib/screen.dart");
    let index = ResolverIndex::new(vec![class(
        "_ScreenState",
        "lib/screen.dart",
        Some("State"),
        &["dispose"],
    )]);
    let issues = check_with_index(
        r#"
class _ScreenState extends State<W> {
  late FocusNode focusNode;

  @override
  void dispose() {
    focusNode.dispose();
    super.dispose();
  }
}
"#,
        file,
        &index,
    );

    assert!(issues.is_empty());
}

#[test]
fn context_flags_a_field_left_out_of_dispose() {
    let file = PathBuf::from("lib/calc.dart");
    let index = ResolverIndex::new(vec![class(
        "_CalcState",
        "lib/calc.dart",
        Some("State"),
        &["dispose"],
    )]);
    let issues = check_with_index(
        r#"
class _CalcState extends State<Calc> {
  final ValueNotifier<String> _display = ValueNotifier('0');
  final TextEditingController _memo = TextEditingController();
  final ScrollController _scroll = ScrollController();
  late final AnimationController _anim;
  StreamSubscription<int>? _sub;
  final TextEditingController external;

  @override
  void initState() {
    super.initState();
    _anim = AnimationController(vsync: this);
    _sub = stream.listen((_) {});
  }

  @override
  void dispose() {
    _display.dispose();
    _scroll.dispose();
    super.dispose();
  }
}
"#,
        file,
        &index,
    );
    let names: Vec<_> = issues.iter().map(|i| i.message.clone()).collect();
    assert_eq!(issues.len(), 3, "{names:?}");
    assert!(names.iter().any(|m| m.contains("'_memo'")));
    assert!(names.iter().any(|m| m.contains("'_anim'")));
    assert!(names.iter().any(|m| m.contains("'_sub'")));
    assert!(!names
        .iter()
        .any(|m| m.contains("'_scroll'") || m.contains("external")));
}

#[test]
fn field_names_are_read_from_declarations() {
    assert_eq!(
        field_name("final TextEditingController _memo = TextEditingController();").as_deref(),
        Some("_memo")
    );
    assert_eq!(
        field_name("StreamSubscription<int>? _sub;").as_deref(),
        Some("_sub")
    );
    assert_eq!(
        field_name("late final AnimationController _anim;").as_deref(),
        Some("_anim")
    );
    assert_eq!(
        field_name("final c = TextEditingController();").as_deref(),
        Some("c")
    );
}

fn check(source: &str) -> Vec<Issue> {
    let rule = DisposeNotCalled;
    let mut parser = DartParser::new().unwrap();
    let tree = parser.parse(source).unwrap();
    rule.check(tree.root_node(), source, &PathBuf::from("lib/foo.dart"))
}

#[test]
fn properly_disposed_state_is_not_flagged() {
    // Plain per-file hooks do not have resolver context; the project-aware
    // path below verifies this stays unflagged once context is available.
    let issues = check(
        r#"
class _S extends State<W> {
  final c = TextEditingController();
  @override
  void dispose() {
    c.dispose();
    super.dispose();
  }
}
"#,
    );
    assert!(
        issues.is_empty(),
        "properly disposed State must not be flagged"
    );
}

#[test]
fn state_with_no_disposable_fields_is_not_flagged() {
    // No fields that own resources → no dispose contract to violate.
    let issues = check(
        r#"
class _S extends State<W> {
  int counter = 0;
  String label = 'hi';
}
"#,
    );
    assert!(
        issues.is_empty(),
        "State with no disposable fields must not be flagged"
    );
}

#[test]
fn non_state_class_with_controller_is_not_flagged() {
    // Plain class (not a Flutter State) — out of scope for this rule.
    let issues = check(
        r#"
class MyService {
  final c = TextEditingController();
}
"#,
    );
    assert!(
        issues.is_empty(),
        "non-State class is out of scope for dispose-not-called"
    );
}

#[test]
fn context_ignores_non_state_service_with_disposable_field() {
    let file = PathBuf::from("lib/service.dart");
    let index = ResolverIndex::new(vec![class("MyService", "lib/service.dart", None, &[])]);
    let issues = check_with_index(
        r#"
class MyService {
  final TextEditingController controller = TextEditingController();
}
"#,
        file,
        &index,
    );

    assert!(issues.is_empty());
}

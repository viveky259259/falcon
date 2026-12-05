//! Regressions from the falcon-mcp dogfood run on a Flutter calculator
//! (`tests/fixtures/calc`). Each test pins a false positive or tool bug
//! that run exposed.

use falcon::config::FalconConfig;
use falcon::parser::DartParser;
use falcon::reporters::Issue;
use falcon::rules::RuleRegistry;
use std::path::{Path, PathBuf};

fn check(source: &str, file: &str) -> Vec<Issue> {
    let mut parser = DartParser::new().unwrap();
    let tree = parser.parse(source).unwrap();
    let mut registry = RuleRegistry::new();
    registry.register_defaults(&FalconConfig::default());
    registry.check(tree.root_node(), source, &PathBuf::from(file))
}

fn rule_issues<'a>(issues: &'a [Issue], rule: &str) -> Vec<&'a Issue> {
    issues.iter().filter(|i| i.rule == rule).collect()
}

fn fixture(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/calc")
        .join(rel);
    std::fs::read_to_string(path).unwrap()
}

// ── 1. no-magic-numbers ────────────────────────────────────────────────────

#[test]
fn magic_numbers_skip_named_const_and_final_declarations() {
    let src = r#"
const kTop = 16.0;
final kNeg = -3;
const kPad = EdgeInsets.all(12);
class S {
  static const double _maxExactInt = 1e15;
  static const double _buttonFontSize = 26;
  static final int _limit = 99;
  final int width = 37;
  void f() {
    const local = 42;
    final other = 43;
  }
}
"#;
    let issues = check(src, "lib/s.dart");
    let magic = rule_issues(&issues, "no-magic-numbers");
    assert!(magic.is_empty(), "named constants flagged: {magic:?}");
}

#[test]
fn magic_numbers_still_flag_inline_literals() {
    let src = r#"
void a() {
  var z = 44;
}
void b() {
  final padding = EdgeInsets.all(17);
}
void c(int retries) {
  if (retries > 3) {}
}
"#;
    let issues = check(src, "lib/s.dart");
    let magic: Vec<_> = rule_issues(&issues, "no-magic-numbers")
        .iter()
        .map(|i| i.message.clone())
        .collect();
    for n in ["'44'", "'17'", "'3'"] {
        assert!(
            magic.iter().any(|m| m.contains(n)),
            "{n} not flagged: {magic:?}"
        );
    }
}

#[test]
fn calc_main_has_no_magic_number_findings() {
    let issues = check(&fixture("lib/main.dart"), "lib/main.dart");
    assert!(rule_issues(&issues, "no-magic-numbers").is_empty());
}

// ── 2. declaration names come from the identifier, not the return type ────

#[test]
fn top_level_test_function_names_skip_return_type() {
    let issues = check(
        &fixture("integration_test/calc_flows_test.dart"),
        "integration_test/calc_flows_test.dart",
    );
    let msgs: Vec<_> = rule_issues(&issues, "avoid-top-level-members-in-tests")
        .iter()
        .map(|i| i.message.clone())
        .collect();
    assert!(msgs.iter().any(|m| m.contains("'_press'")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("'_display'")), "{msgs:?}");
    assert!(
        !msgs
            .iter()
            .any(|m| m.contains("'Future'") || m.contains("'String'")),
        "{msgs:?}"
    );
}

#[test]
fn declaration_name_of_generic_return_signature() {
    let src = "Future<void> press(int a) async {}\nString display() => '';\n";
    let mut parser = DartParser::new().unwrap();
    let tree = parser.parse(src).unwrap();
    let root = tree.root_node();
    let names: Vec<_> = falcon::parser::find_children_by_kind(root, "function_signature")
        .into_iter()
        .filter_map(|n| falcon::parser::dart_ast::get_declaration_name(n, src))
        .collect();
    assert_eq!(names, vec!["press", "display"]);
}

#[test]
fn unused_code_reports_function_name_not_return_type() {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(
        lib.join("helpers.dart"),
        "Future<void> loadThings() async {}\n",
    )
    .unwrap();
    let resolver =
        falcon::resolver::ProjectResolver::new(dir.path(), &FalconConfig::default()).unwrap();
    let issues = resolver.find_unused_code().unwrap();
    let msgs: Vec<_> = issues.iter().map(|i| i.message.clone()).collect();
    assert!(!msgs.iter().any(|m| m.contains("'Future'")), "{msgs:?}");

    let src = "Future<void> loadThings() async {}\n";
    let mut parser = DartParser::new().unwrap();
    let tree = parser.parse(src).unwrap();
    let decls = falcon::resolver::references::collect_declarations(tree.root_node(), src);
    assert_eq!(decls, vec![("loadThings".to_string(), 1)]);
}

// ── 3. prefer-const-constructors ───────────────────────────────────────────

#[test]
fn const_constructors_ignore_runtime_values_types_and_const_contexts() {
    let src = r#"
class W {
  Widget button(String label, {Color? color}) {
    final t = tester.widget<Text>(find.byKey(const Key('display')));
    return Foo(
      a: Text(label),
      b: Text('$label!'),
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.all(Radius.circular(16)),
      ),
      c: BorderRadius.circular(8),
    );
  }
}
const kGap = SizedBox(height: 8);
"#;
    let issues = check(src, "lib/w.dart");
    let found = rule_issues(&issues, "prefer-const-constructors");
    assert!(found.is_empty(), "false positives: {found:?}");
}

#[test]
fn const_constructors_flag_literal_only_calls_once() {
    let src = r#"
Widget f() {
  return Column(children: [
    Text('Hello'),
    SizedBox(height: 8),
    Foo(radius: BorderRadius.all(Radius.circular(16))),
    Icon(Icons.add),
  ]);
}
"#;
    let issues = check(src, "lib/f.dart");
    let msgs: Vec<_> = rule_issues(&issues, "prefer-const-constructors")
        .iter()
        .map(|i| i.message.clone())
        .collect();
    for w in ["Text", "SizedBox", "BorderRadius", "Icon"] {
        assert!(
            msgs.iter().any(|m| m.contains(&format!("const {w}("))),
            "{w} not flagged: {msgs:?}"
        );
    }
    assert!(
        !msgs.iter().any(|m| m.contains("const Radius(")),
        "nested call reported twice: {msgs:?}"
    );
}

#[test]
fn calc_fixture_has_no_const_constructor_findings() {
    for rel in [
        "lib/main.dart",
        "test/widget_test.dart",
        "integration_test/calc_flows_test.dart",
    ] {
        let issues = check(&fixture(rel), rel);
        let found = rule_issues(&issues, "prefer-const-constructors");
        assert!(found.is_empty(), "{rel}: {found:?}");
    }
}

// ── 4. prefer-trailing-comma ───────────────────────────────────────────────

#[test]
fn trailing_comma_skips_hugged_closures_and_collections() {
    let src = r#"
void f() {
  setState(() {
    x = 1;
  });
  testWidgets('x', (t) async {
    await t.pump();
  });
  press(tester, [
    'a',
    'b',
  ]);
}
"#;
    let issues = check(src, "test/a_test.dart");
    let found = rule_issues(&issues, "prefer-trailing-comma");
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn trailing_comma_flags_split_arguments_and_names_the_list() {
    let src = "void f() {\n  foo(\n    a,\n    b\n  );\n}\nvoid g(\n  int a,\n  int b\n) {}\n";
    let issues = check(src, "lib/a.dart");
    let msgs: Vec<_> = rule_issues(&issues, "prefer-trailing-comma")
        .iter()
        .map(|i| i.message.clone())
        .collect();
    assert!(
        msgs.iter()
            .any(|m| m.starts_with("Multi-line argument list")),
        "{msgs:?}"
    );
    assert!(
        msgs.iter()
            .any(|m| m.starts_with("Multi-line parameter list")),
        "{msgs:?}"
    );
}

#[test]
fn trailing_comma_fix_does_not_touch_hugged_closure() {
    let src = "void f() {\n  setState(() {\n    x = 1;\n  });\n}\n";
    // The arguments list starts at line 2, column 11.
    let fixes = falcon::ai::syntax_fixes::fixes_for_issue(src, "prefer-trailing-comma", 2, 11);
    assert!(fixes.is_empty(), "{fixes:?}");
}

#[test]
fn calc_fixture_has_no_trailing_comma_findings() {
    for rel in [
        "lib/main.dart",
        "test/widget_test.dart",
        "integration_test/calc_flows_test.dart",
    ] {
        let issues = check(&fixture(rel), rel);
        let found = rule_issues(&issues, "prefer-trailing-comma");
        assert!(found.is_empty(), "{rel}: {found:?}");
    }
}

// ── Severity of rules listed by name alone ─────────────────────────────────

/// The default config lists most rules by name alone. That used to mean
/// Warning for every rule, so style rules whose own default is Info
/// (identifier length, magic numbers, newline before return) were reported
/// as warnings: a clean calculator got five warnings for `d`, `r` and `n`.
#[test]
fn rules_listed_by_name_keep_their_own_info_default() {
    let src = r#"
class Calc {
  void onDigit(String d) {}
  int add(int n, int m) {
    final r = n + m;
    return r;
  }
}
"#;
    let issues = check(src, "lib/calc.dart");
    let short = rule_issues(&issues, "prefer-correct-identifier-length");
    assert!(!short.is_empty(), "short names should still be reported");
    for issue in short {
        assert_eq!(issue.severity, falcon::config::Severity::Info, "{issue:?}");
    }
}

/// Conventional short names are not reported at all.
#[test]
fn conventional_short_names_are_allowed() {
    let src = "void apply(String op, double dx, double dy) {}\n";
    let issues = check(src, "lib/calc.dart");
    assert!(rule_issues(&issues, "prefer-correct-identifier-length").is_empty());
}

/// Rules whose own default is Error still run at Warning unless the config
/// asks for Error, and an explicit severity always wins.
#[test]
fn error_rules_are_capped_at_warning_unless_configured() {
    use falcon::config::{RuleConfig, Severity};
    let by_name = RuleConfig::Simple("silent-catch".into());
    assert_eq!(
        by_name.effective_severity(Severity::Error),
        Severity::Warning
    );
    assert_eq!(by_name.effective_severity(Severity::Info), Severity::Info);
    let explicit: RuleConfig = serde_yaml::from_str("silent-catch:\n  severity: error\n").unwrap();
    assert_eq!(explicit.effective_severity(Severity::Info), Severity::Error);
}

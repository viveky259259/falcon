//! Regression tests for rules that used to miss real cases or report false
//! positives because they matched node kinds the Dart grammar never produces.

use falcon::config::FalconConfig;
use falcon::parser::DartParser;
use falcon::reporters::Issue;
use falcon::rules::RuleRegistry;
use std::path::PathBuf;

fn issues_for(source: &str, rule: &str) -> Vec<Issue> {
    let mut parser = DartParser::new().unwrap();
    let tree = parser.parse(source).unwrap();
    let config = FalconConfig::default();
    let mut registry = RuleRegistry::new();
    registry.register_defaults(&config);
    registry
        .check(tree.root_node(), source, &PathBuf::from("lib/sample.dart"))
        .into_iter()
        .filter(|i| i.rule == rule)
        .collect()
}

fn count(source: &str, rule: &str) -> usize {
    issues_for(source, rule).len()
}

// ── avoid-unnecessary-setstate ──────────────────────────────────────────

const SETSTATE: &str = "avoid-unnecessary-setstate";

#[test]
fn setstate_in_init_state_is_reported() {
    let src = r#"
class _S extends State<W> {
  @override
  void initState() {
    super.initState();
    setState(() {});
  }
}
"#;
    let issues = issues_for(src, SETSTATE);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].message.contains("initState"));
}

#[test]
fn setstate_in_dispose_is_reported() {
    let src = r#"
class _S extends State<W> {
  @override
  void dispose() {
    setState(() => x = 0);
    super.dispose();
  }
}
"#;
    assert_eq!(count(src, SETSTATE), 1);
}

#[test]
fn setstate_in_method_after_lifecycle_method_is_not_reported() {
    let src = r#"
class _S extends State<W> {
  @override
  void dispose() {
    super.dispose();
  }

  void onTap() {
    setState(() {});
  }
}
"#;
    assert_eq!(count(src, SETSTATE), 0);
}

#[test]
fn setstate_in_callback_registered_in_init_state_is_not_reported() {
    let src = r#"
class _S extends State<W> {
  @override
  void initState() {
    super.initState();
    controller.addListener(() {
      setState(() {});
    });
  }
}
"#;
    assert_eq!(count(src, SETSTATE), 0);
}

// ── avoid-unnecessary-type-assertions / -casts ─────────────────────────

const ASSERTIONS: &str = "avoid-unnecessary-type-assertions";
const CASTS: &str = "avoid-unnecessary-type-casts";

#[test]
fn is_object_and_is_dynamic_are_reported() {
    let src = r#"
void f(Object? x) {
  print(x is Object);
  print(x is Object?);
  print(x is dynamic);
}
"#;
    assert_eq!(count(src, ASSERTIONS), 3);
}

#[test]
fn as_dynamic_is_reported_by_type_assertions() {
    let src = "void f(Object x) { final y = x as dynamic; }";
    assert_eq!(count(src, ASSERTIONS), 1);
}

#[test]
fn specific_type_tests_are_not_reported() {
    let src = r#"
void f(Object x) {
  print(x is String);
  print(x is MyObject);
  final y = x as int;
}
"#;
    assert_eq!(count(src, ASSERTIONS), 0);
    assert_eq!(count(src, CASTS), 0);
}

#[test]
fn as_object_is_reported_by_type_casts() {
    let src = r#"
void f(String x) {
  final a = x as Object;
  final b = x as Object?;
}
"#;
    assert_eq!(count(src, CASTS), 2);
}

// ── avoid-unused-parameters ─────────────────────────────────────────────

const UNUSED: &str = "avoid-unused-parameters";

#[test]
fn unused_parameter_in_class_method_is_reported() {
    let src = r#"
class Repo {
  int load(int id, String name) {
    return id;
  }
}
"#;
    let issues = issues_for(src, UNUSED);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].message.contains("'name'"));
}

#[test]
fn unused_parameter_in_override_is_not_reported() {
    let src = r#"
class Page extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    return const Text('hi');
  }
}
"#;
    assert_eq!(count(src, UNUSED), 0);
}

// ── avoid-watch-outside-build ───────────────────────────────────────────

const WATCH: &str = "avoid-watch-outside-build";

#[test]
fn ref_watch_in_class_method_is_reported() {
    let src = r#"
class _S extends ConsumerState<W> {
  void onTap() {
    final user = ref.watch(userProvider);
    print(user);
  }

  @override
  Widget build(BuildContext context) {
    final user = ref.watch(userProvider);
    return Text(user);
  }
}
"#;
    let issues = issues_for(src, WATCH);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].line, 4);
}

// ── prefer-specific-catch-type ──────────────────────────────────────────

const CATCH: &str = "prefer-specific-catch-type";

#[test]
fn on_type_catch_is_not_reported() {
    let src = r#"
void f() {
  try {
    a();
  } on FormatException catch (e) {
    print(e);
  }
}
"#;
    assert_eq!(count(src, CATCH), 0);
}

#[test]
fn generic_catch_after_on_clause_is_reported_once() {
    let src = r#"
void f() {
  try {
    a();
  } on FormatException catch (e) {
    print(e);
  } catch (e) {
    print(e);
  }
}
"#;
    let issues = issues_for(src, CATCH);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].line, 7);
}

// ── prefer-multi-bloc-provider ──────────────────────────────────────────

const MULTI: &str = "prefer-multi-bloc-provider";

#[test]
fn providers_inside_multi_bloc_provider_are_not_reported() {
    let src = r#"
Widget app() => MultiBlocProvider(
  providers: [
    BlocProvider(create: (_) => AuthBloc()),
    BlocProvider<CartBloc>(create: (_) => CartBloc()),
  ],
  child: const HomePage(),
);
"#;
    assert_eq!(count(src, MULTI), 0);
}

#[test]
fn nested_bloc_provider_is_reported_once() {
    let src = r#"
Widget app() => BlocProvider(
  create: (_) => AuthBloc(),
  child: BlocProvider<CartBloc>(
    create: (_) => CartBloc(),
    child: const HomePage(),
  ),
);
"#;
    assert_eq!(count(src, MULTI), 1);
}

// ── prefer-ref-read-for-methods ─────────────────────────────────────────

const REF_READ: &str = "prefer-ref-read-for-methods";

#[test]
fn ref_watch_method_call_as_statement_is_reported() {
    let src = r#"
void onTap(WidgetRef ref) {
  ref.watch(counterProvider.notifier).increment();
}
"#;
    let issues = issues_for(src, REF_READ);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].message.contains("increment"));
}

#[test]
fn ref_watch_property_and_when_are_not_reported() {
    let src = r#"
Widget build(BuildContext context, WidgetRef ref) {
  final name = ref.watch(userProvider).name;
  return ref.watch(dataProvider).when(data: (d) => Text(d), loading: () => X(), error: (e, s) => X());
}
"#;
    assert_eq!(count(src, REF_READ), 0);
}

// ── avoid-expanded-as-spacer ────────────────────────────────────────────

const SPACER: &str = "avoid-expanded-as-spacer";

#[test]
fn expanded_with_empty_child_is_reported() {
    let src = r#"
Widget row() => Row(children: [
  Text('a'),
  Expanded(child: SizedBox()),
  Expanded(child: const Container()),
  Expanded(flex: 2, child: SizedBox.shrink()),
  Text('b'),
]);
"#;
    assert_eq!(count(src, SPACER), 3);
}

#[test]
fn expanded_with_real_child_is_not_reported() {
    let src = r#"
Widget row() => Row(children: [
  Expanded(child: Text('a')),
  Expanded(child: SizedBox(height: 4)),
  Expanded(child: Container(color: Colors.red)),
]);
"#;
    assert_eq!(count(src, SPACER), 0);
}

// ── avoid-missing-enum-constant-in-map ──────────────────────────────────

const ENUM_MAP: &str = "avoid-missing-enum-constant-in-map";

#[test]
fn map_missing_enum_constant_is_reported() {
    let src = r#"
enum Status { ok, failed, pending }
const labels = {Status.ok: 'OK', Status.failed: 'Failed'};
"#;
    let issues = issues_for(src, ENUM_MAP);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].message.contains("pending"));
}

#[test]
fn complete_enum_map_is_not_reported() {
    let src = r#"
enum Status { ok, failed }
const labels = {Status.ok: 'OK', Status.failed: 'Failed'};
"#;
    assert_eq!(count(src, ENUM_MAP), 0);
}

#[test]
fn switch_missing_enum_constant_is_reported() {
    let src = r#"
enum Status { ok, failed, pending }
void show(Status s) {
  switch (s) {
    case Status.ok:
      break;
    case Status.failed:
      break;
  }
}
"#;
    let issues = issues_for(src, ENUM_MAP);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].message.contains("pending"));
}

#[test]
fn non_enum_and_exhaustive_switches_are_not_reported() {
    let src = r#"
enum Status { ok, failed }
void show(Status s, int n) {
  switch (s) {
    case Status.ok:
      break;
    case Status.failed:
      break;
  }
  switch (n) {
    case 1:
      break;
  }
  switch (other) {
    case Unknown.a:
      break;
  }
}
"#;
    assert_eq!(count(src, ENUM_MAP), 0);
}

// ── avoid-collection-methods-with-unrelated-types ───────────────────────

const UNRELATED: &str = "avoid-collection-methods-with-unrelated-types";

#[test]
fn literal_of_unrelated_type_is_reported() {
    let src = r#"
class A {
  final Set<String> tags = {};
  void f(List<int> ids, Map<String, int> m) {
    final names = <String>['ana', 'bo'];
    names.contains(1);
    ids.contains('a');
    tags.remove(true);
    m.remove(1);
  }
}
"#;
    assert_eq!(count(src, UNRELATED), 4);
}

#[test]
fn literal_of_matching_type_is_not_reported() {
    let src = r#"
void f(List<String> names, List<num> nums, List<Object> any, unknown) {
  names.contains('point');
  names.contains('int');
  nums.contains(1.5);
  any.contains(1);
  unknown.contains('x');
}
"#;
    assert_eq!(count(src, UNRELATED), 0);
}

// ── avoid-ref-read-inside-build ─────────────────────────────────────────

const READ_IN_BUILD: &str = "avoid-ref-read-inside-build";

#[test]
fn ref_read_in_build_method_is_reported_but_not_in_callbacks() {
    let src = r#"
class Page extends ConsumerWidget {
  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final count = ref.read(counterProvider);
    return TextButton(
      onPressed: () => ref.read(counterProvider.notifier).increment(),
      child: Text('$count'),
    );
  }
}
"#;
    let issues = issues_for(src, READ_IN_BUILD);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].line, 5);
}

#[test]
fn as_dynamic_for_a_dynamic_call_is_not_reported() {
    let src = "String f(Object w) { return (w as dynamic).label; }";
    assert_eq!(count(src, ASSERTIONS), 0);
}

//! Generate meaningful test stubs from code analysis.

use colored::Colorize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// A generated test case stub.
#[derive(Debug, Clone)]
pub struct TestStub {
    pub target_file: String,
    pub test_file: String,
    pub class_name: String,
    pub test_cases: Vec<TestCase>,
}

#[derive(Debug, Clone)]
pub struct TestCase {
    pub name: String,
    pub body: String,
    pub category: TestCategory,
}

#[derive(Debug, Clone)]
pub enum TestCategory {
    Unit,
    Widget,
    Integration,
}

impl std::fmt::Display for TestCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TestCategory::Unit => write!(f, "unit"),
            TestCategory::Widget => write!(f, "widget"),
            TestCategory::Integration => write!(f, "integration"),
        }
    }
}

/// The directory generated test paths are relative to.
///
/// For a project directory that is the directory itself. For a single Dart
/// file it is the nearest ancestor holding a `pubspec.yaml` (or the file's
/// folder), so `lib/a.dart` still maps to `test/a_test.dart` instead of an
/// empty path.
pub fn output_root(root: &Path) -> PathBuf {
    if !root.is_file() {
        return root.to_path_buf();
    }
    let parent = root.parent().unwrap_or(Path::new("."));
    parent
        .ancestors()
        .find(|dir| dir.join("pubspec.yaml").is_file())
        .unwrap_or(parent)
        .to_path_buf()
}

/// Generate test stubs for Dart files in a project.
pub fn generate_test_stubs(root: &Path) -> Vec<TestStub> {
    let mut stubs = Vec::new();
    let base = output_root(root);

    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "dart"))
        .filter(|e| {
            let p = crate::paths::slash(e.path());
            !crate::paths::in_test_dir(root, e.path())
                && !p.contains(".g.dart")
                && !p.contains(".freezed.dart")
        })
    {
        let source = match std::fs::read_to_string(entry.path()) {
            Ok(s) => s,
            Err(_) => continue,
        };

        let rel = crate::paths::slash(entry.path().strip_prefix(&base).unwrap_or(entry.path()));

        if let Some(stub) = generate_stub_for_file(&rel, &source) {
            if !stub.test_cases.is_empty() {
                stubs.push(stub);
            }
        }
    }

    stubs
}

/// What a `class` line declares, as far as test generation cares.
#[derive(PartialEq)]
enum ClassKind {
    /// A widget that can be pumped and found by type.
    Widget,
    /// The `State<T>` half of a stateful widget: private, not a widget. Holds
    /// the widget it belongs to.
    State(String),
    /// Anything else: a service, model, notifier...
    Plain,
}

const WIDGET_BASES: &[&str] = &[
    "StatelessWidget",
    "StatefulWidget",
    "ConsumerWidget",
    "ConsumerStatefulWidget",
    "HookWidget",
    "HookConsumerWidget",
];

fn parse_class_decl(trimmed: &str) -> Option<(String, ClassKind)> {
    if !trimmed.starts_with("class ") {
        return None;
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    let name = parts.get(1)?.trim_end_matches('{').split('<').next()?;
    let base = parts
        .iter()
        .position(|p| *p == "extends")
        .and_then(|i| parts.get(i + 1))
        .map_or("", |b| b.trim_end_matches('{'));
    let state_of = base
        .strip_prefix("State<")
        .or_else(|| base.strip_prefix("ConsumerState<"))
        .and_then(|rest| rest.strip_suffix('>'));
    let kind = if WIDGET_BASES.contains(&base) {
        ClassKind::Widget
    } else if let Some(widget) = state_of {
        ClassKind::State(widget.to_string())
    } else {
        ClassKind::Plain
    };
    Some((name.to_string(), kind))
}

/// True when this line of a widget class shows its constructor needs
/// arguments, so `Widget()` in a render test would not compile.
fn constructor_needs_args(trimmed: &str, class_name: &str) -> bool {
    if trimmed.contains("required this.") || trimmed.contains("required super.") {
        return true;
    }
    trimmed
        .trim_start_matches("const ")
        .strip_prefix(class_name)
        .and_then(|rest| rest.strip_prefix('('))
        .is_some_and(|args| args.split('{').next().unwrap_or("").contains("this."))
}

fn render_test(name: &str) -> TestCase {
    TestCase {
        name: format!("renders {} correctly", name),
        body: format!(
            "    await tester.pumpWidget(MaterialApp(home: {}()));\n    expect(find.byType({}), findsOneWidget);",
            name, name
        ),
        category: TestCategory::Widget,
    }
}

/// `lib/a/b.dart` → `test/a/b_test.dart`; only the `lib` directory itself is
/// swapped, never a `lib/` that happens to end another folder name.
fn test_file_for(file_path: &str) -> String {
    let mapped = if let Some(rest) = file_path.strip_prefix("lib/") {
        format!("test/{}", rest)
    } else if let Some((pkg, rest)) = file_path.split_once("/lib/") {
        format!("{}/test/{}", pkg, rest)
    } else {
        format!("test/{}", file_path)
    };
    let stem = mapped.strip_suffix(".dart").unwrap_or(&mapped);
    format!("{}_test.dart", stem)
}

fn generate_stub_for_file(file_path: &str, source: &str) -> Option<TestStub> {
    let mut test_cases = Vec::new();
    let mut class_name = String::new();
    let mut group_name = String::new();
    let mut class_kind = ClassKind::Plain;
    // Widgets whose constructor needs arguments, and widgets already given a
    // render test.
    let mut needs_args: HashSet<String> = HashSet::new();
    let mut rendered: HashSet<String> = HashSet::new();

    for line in source.lines() {
        let trimmed = line.trim();

        if let Some((name, kind)) = parse_class_decl(trimmed) {
            class_name = name;
            class_kind = kind;
            continue;
        }
        if class_name.is_empty() {
            continue;
        }
        if class_kind == ClassKind::Widget && constructor_needs_args(trimmed, &class_name) {
            needs_args.insert(class_name.clone());
        }

        let Some(case) = method_test_case(trimmed, &class_name) else {
            continue;
        };
        // A public, callable method on a widget (or its State) earns the
        // widget one render test. Pump the widget itself: the State class is
        // private and is not a widget.
        let widget = match &class_kind {
            ClassKind::Plain => {
                test_cases.push(case);
                if group_name.is_empty() {
                    group_name = class_name.clone();
                }
                continue;
            }
            ClassKind::Widget => class_name.clone(),
            ClassKind::State(widget) => widget.clone(),
        };
        if widget.starts_with('_')
            || needs_args.contains(&widget)
            || !rendered.insert(widget.clone())
        {
            continue;
        }
        if group_name.is_empty() {
            group_name = widget.clone();
        }
        test_cases.push(render_test(&widget));
    }
    if group_name.is_empty() {
        group_name = class_name;
    }

    Some(TestStub {
        target_file: file_path.to_string(),
        test_file: test_file_for(file_path),
        class_name: group_name,
        test_cases,
    })
}

/// A unit test for one line of a plain class, when the line declares a public
/// method whose arguments can be filled with sample values.
fn method_test_case(trimmed: &str, class_name: &str) -> Option<TestCase> {
    let declares_method = (trimmed.starts_with("Future<")
        || trimmed.starts_with("void ")
        || trimmed.starts_with("String ")
        || trimmed.starts_with("int ")
        || trimmed.starts_with("bool "))
        && trimmed.contains('(');
    if !declares_method {
        return None;
    }
    let name = extract_method_name(trimmed)?;
    if name.starts_with('_') || name == "build" || name == "initState" || name == "dispose" {
        return None;
    }
    let args = sample_call_arguments(trimmed)?;

    let (test_name, body) = if trimmed.contains("Future<") {
        let body = if trimmed.starts_with("Future<void>") {
            format!(
                "    final sut = {}();\n    await sut.{}({});\n    expect(true, isTrue);",
                class_name, name, args
            )
        } else {
            format!(
                "    final sut = {}();\n    final result = await sut.{}({});\n    expect(result, isNotNull);",
                class_name, name, args
            )
        };
        (format!("{} completes successfully", name), body)
    } else if trimmed.starts_with("void ") {
        (
            format!("{} runs without throwing", name),
            format!(
                "    final sut = {}();\n    sut.{}({});\n    expect(true, isTrue);",
                class_name, name, args
            ),
        )
    } else {
        (
            format!("{} returns expected result", name),
            format!(
                "    final sut = {}();\n    final result = sut.{}({});\n    expect(result, isNotNull);",
                class_name, name, args
            ),
        )
    };
    Some(TestCase {
        name: test_name,
        body,
        category: TestCategory::Unit,
    })
}

fn extract_method_name(line: &str) -> Option<String> {
    let parts: Vec<&str> = line.split('(').collect();
    let before_paren = parts.first()?;
    let tokens: Vec<&str> = before_paren.split_whitespace().collect();
    let name = tokens.last()?;
    Some(name.to_string())
}

fn sample_call_arguments(line: &str) -> Option<String> {
    let params = line.split_once('(')?.1.split_once(')')?.0.trim();
    if params.is_empty() {
        return Some(String::new());
    }
    if params.contains('{') || params.contains('[') {
        return None;
    }

    let mut args = Vec::new();
    for param in params.split(',') {
        let param = param.trim().trim_start_matches("required ").trim();
        if param.is_empty() {
            continue;
        }
        args.push(sample_value_for_param(param)?);
    }

    Some(args.join(", "))
}

fn sample_value_for_param(param: &str) -> Option<String> {
    let tokens: Vec<&str> = param.split_whitespace().collect();
    let type_name = tokens.first()?.trim_end_matches('?');
    let name = tokens.last().copied().unwrap_or_default();

    match type_name {
        "String" => {
            if name.eq_ignore_ascii_case("id") || name.ends_with("Id") {
                Some("'test-id'".to_string())
            } else {
                Some("'test'".to_string())
            }
        }
        "int" => Some("1".to_string()),
        "double" => Some("1.0".to_string()),
        "num" => Some("1".to_string()),
        "bool" => Some("true".to_string()),
        _ => None,
    }
}

/// Generate test file content from a stub.
pub fn render_test_file(stub: &TestStub) -> String {
    let mut out = String::new();
    out.push_str("import 'package:flutter_test/flutter_test.dart';\n");

    let has_widget = stub
        .test_cases
        .iter()
        .any(|t| matches!(t.category, TestCategory::Widget));
    if has_widget {
        out.push_str("import 'package:flutter/material.dart';\n");
    }

    out.push_str(&format!(
        "import '{}';\n\n",
        relative_import_path(&stub.test_file, &stub.target_file)
    ));

    out.push_str("void main() {\n");
    out.push_str(&format!("  group('{}', () {{\n", stub.class_name));

    for tc in &stub.test_cases {
        let test_fn = if matches!(tc.category, TestCategory::Widget) {
            "testWidgets"
        } else {
            "test"
        };
        if matches!(tc.category, TestCategory::Widget) {
            out.push_str(&format!(
                "    {}('{}', (tester) async {{\n",
                test_fn, tc.name
            ));
        } else {
            out.push_str(&format!("    {}('{}', () async {{\n", test_fn, tc.name));
        }
        out.push_str(&format!("{}\n", tc.body));
        out.push_str("    });\n\n");
    }

    out.push_str("  });\n");
    out.push_str("}\n");
    out
}

fn relative_import_path(test_file: &str, target_file: &str) -> String {
    let depth = Path::new(test_file)
        .parent()
        .map(|parent| parent.components().count())
        .unwrap_or_default();
    let mut import = "../".repeat(depth);
    import.push_str(&target_file.replace('\\', "/"));
    import
}

/// Print test generation summary.
pub fn print_test_gen_summary(stubs: &[TestStub]) {
    println!();
    println!("  {} Test Generation", "falcon".bright_cyan().bold());
    println!();

    let total_tests: usize = stubs.iter().map(|s| s.test_cases.len()).sum();
    let unit: usize = stubs
        .iter()
        .flat_map(|s| &s.test_cases)
        .filter(|t| matches!(t.category, TestCategory::Unit))
        .count();
    let widget: usize = stubs
        .iter()
        .flat_map(|s| &s.test_cases)
        .filter(|t| matches!(t.category, TestCategory::Widget))
        .count();

    println!(
        "  Test stubs generated: {}",
        total_tests.to_string().bright_white()
    );
    println!("    Unit tests:    {}", unit);
    println!("    Widget tests:  {}", widget);
    println!("    Files:         {}", stubs.len());

    if !stubs.is_empty() {
        println!();
        for stub in stubs.iter().take(10) {
            println!(
                "    {} → {} ({} tests)",
                stub.target_file,
                stub.test_file.bright_white(),
                stub.test_cases.len()
            );
        }
        if stubs.len() > 10 {
            println!("    ... and {} more files", stubs.len() - 10);
        }
    }
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME_SCREEN: &str = r#"
class HomeScreen extends StatefulWidget {
  @override
  _HomeScreenState createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> {
  Future<void> load() async {}
}
"#;

    #[test]
    fn stateful_widget_test_targets_the_widget_not_its_state() {
        let stub = generate_stub_for_file("lib/home.dart", HOME_SCREEN).unwrap();
        let names: Vec<_> = stub.test_cases.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["renders HomeScreen correctly"]);
        assert!(!stub.test_cases[0].body.contains("_HomeScreenState"));
        assert_eq!(stub.class_name, "HomeScreen");
    }

    #[test]
    fn non_widget_class_in_a_widget_file_gets_unit_tests() {
        let source = r#"
class Counter extends ChangeNotifier {
  void inc() {}
}

class MyApp extends StatelessWidget {
  const MyApp({super.key});
  void refresh() {}
}
"#;
        let stub = generate_stub_for_file("lib/main.dart", source).unwrap();
        let names: Vec<_> = stub.test_cases.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            ["inc runs without throwing", "renders MyApp correctly"]
        );
        assert!(matches!(stub.test_cases[0].category, TestCategory::Unit));
        assert!(!stub.test_cases[1].body.contains("Counter()"));
    }

    #[test]
    fn widget_without_public_methods_is_left_to_golden_tests() {
        let source = "class Logo extends StatelessWidget {\n  const Logo({super.key});\n}\n";
        let stub = generate_stub_for_file("lib/logo.dart", source).unwrap();
        assert!(stub.test_cases.is_empty(), "{:?}", stub.test_cases);
    }

    #[test]
    fn widget_with_required_arguments_gets_no_render_test() {
        let source = r#"
class Greeting extends StatelessWidget {
  const Greeting({
    super.key,
    required this.name,
  });
  final String name;
  void wave() {}
}
"#;
        let stub = generate_stub_for_file("lib/greeting.dart", source).unwrap();
        assert!(stub.test_cases.is_empty(), "{:?}", stub.test_cases);
    }

    #[test]
    fn test_path_only_swaps_the_lib_directory() {
        assert_eq!(
            test_file_for("lib/calib/glib/x.dart"),
            "test/calib/glib/x_test.dart"
        );
        assert_eq!(
            test_file_for("packages/core/lib/a.dart"),
            "packages/core/test/a_test.dart"
        );
    }

    #[test]
    fn single_file_maps_relative_to_its_project() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join("lib").join("services");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::write(tmp.path().join("pubspec.yaml"), "name: app\n").unwrap();
        let file = lib.join("api.dart");
        std::fs::write(&file, "class Api {\n  Future<void> load() async {}\n}\n").unwrap();

        let stubs = generate_test_stubs(&file);
        assert_eq!(stubs.len(), 1);
        assert_eq!(stubs[0].target_file, "lib/services/api.dart");
        assert_eq!(stubs[0].test_file, "test/services/api_test.dart");
        assert_eq!(output_root(&file), tmp.path());
    }
}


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


use super::*;
use std::fs;
use tempfile::TempDir;

#[test]
fn test_detect_widget_type_stateless() {
    let line = "class MyWidget extends StatelessWidget {";
    assert_eq!(detect_widget_type(line), Some(WidgetType::Stateless));
}

#[test]
fn test_detect_widget_type_stateful() {
    let line = "class MyWidget extends StatefulWidget {";
    assert_eq!(detect_widget_type(line), Some(WidgetType::Stateful));
}

#[test]
fn test_detect_widget_type_consumer() {
    let line = "class MyWidget extends ConsumerWidget {";
    assert_eq!(detect_widget_type(line), Some(WidgetType::Consumer));
}

#[test]
fn test_detect_widget_type_none() {
    let line = "class MyClass {";
    assert_eq!(detect_widget_type(line), None);
}

#[test]
fn test_extract_class_name() {
    let line = "class MyTestWidget extends StatelessWidget {";
    assert_eq!(extract_class_name(line), Some("MyTestWidget".to_string()));
}

#[test]
fn test_infer_default_value_string() {
    assert_eq!(infer_default_value("String"), "'Test String'");
}

#[test]
fn test_infer_default_value_int() {
    assert_eq!(infer_default_value("int"), "0");
}

#[test]
fn test_infer_default_value_bool() {
    assert_eq!(infer_default_value("bool"), "false");
}

#[test]
fn test_infer_default_value_widget() {
    assert_eq!(infer_default_value("Widget"), "const SizedBox()");
}

#[test]
fn test_infer_default_value_list() {
    assert_eq!(infer_default_value("List<String>"), "const []");
}

#[test]
fn test_parse_single_param_simple() {
    let param = "String name";
    let result = parse_single_param(param);
    assert!(result.is_some());
    let p = result.unwrap();
    assert_eq!(p.name, "name");
    assert_eq!(p.type_name, "String");
    assert!(!p.is_required);
}

#[test]
fn test_parse_single_param_required() {
    let param = "required String name";
    let result = parse_single_param(param);
    assert!(result.is_some());
    let p = result.unwrap();
    assert_eq!(p.name, "name");
    assert_eq!(p.type_name, "String");
    assert!(p.is_required);
}

#[test]
fn test_parse_params_multiple() {
    let params = "String name, int age, bool active";
    let result = parse_params(params);
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].name, "name");
    assert_eq!(result[1].name, "age");
    assert_eq!(result[2].name, "active");
}

#[test]
fn positional_params_are_required_and_passed_by_position() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("pubspec.yaml"), "name: pkg\n").unwrap();
    fs::create_dir_all(dir.path().join("lib")).unwrap();
    fs::write(
            dir.path().join("lib/counter.dart"),
            "class Counter extends StatefulWidget {\n  const Counter(this.start, {super.key, this.step = 1});\n  final int start;\n  final int step;\n}\n",
        )
        .unwrap();
    let report = generate_golden_tests(dir.path(), &dir.path().join("out"), true).unwrap();
    let content = &report.generated[0].test_content;
    assert!(
        content.contains("Counter(\n          0,\n        )"),
        "{content}"
    );
    assert!(!content.contains("step"), "{content}");
}

#[test]
fn widgets_mapping_to_one_test_file_are_reported_as_a_clash() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("lib")).unwrap();
    fs::write(
            dir.path().join("lib/a.dart"),
            "class HomeWidget extends StatelessWidget {\n  const HomeWidget({super.key});\n}\nclass Home extends StatelessWidget {\n  const Home({super.key});\n}\n",
        )
        .unwrap();
    let report = generate_golden_tests(dir.path(), &dir.path().join("out"), true).unwrap();
    assert_eq!(report.files_generated, 1);
    assert_eq!(report.widgets_already_tested, 0);
    assert!(report.skipped.iter().any(|s| s.contains("clashes")));
}

#[test]
fn skipped_widget_does_not_block_its_test_file() {
    // HomeWidget is skipped (no sample value), so Home still gets home_test.dart.
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("lib")).unwrap();
    fs::write(
            dir.path().join("lib/a.dart"),
            "class HomeWidget extends StatelessWidget {\n  const HomeWidget({super.key, required this.onPick});\n  final void Function(int, String) onPick;\n}\nclass Home extends StatelessWidget {\n  const Home({super.key});\n}\n",
        )
        .unwrap();
    let report = generate_golden_tests(dir.path(), &dir.path().join("out"), true).unwrap();
    assert_eq!(report.files_generated, 1, "{:?}", report.skipped);
    assert_eq!(report.generated[0].widget_name, "Home");
    assert!(report.skipped.iter().all(|s| !s.contains("clashes")));
}

#[test]
fn exclusions_match_whole_directory_names() {
    assert!(!is_excluded_source(Path::new("lib/latest/news.dart")));
    assert!(!is_excluded_source(Path::new("lib/contest/entry.dart")));
    assert!(is_excluded_source(Path::new("test/widget_test.dart")));
    assert!(is_excluded_source(Path::new("lib/models/user.g.dart")));
    assert!(is_excluded_source(Path::new("integration_test/app.dart")));
}

#[test]
fn generate_rejects_missing_project() {
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("missing");
    let err = generate_golden_tests(&missing, &missing.join("out"), true).unwrap_err();
    assert!(err.to_string().contains("does not exist"));
}

#[test]
fn test_parse_params_named_group() {
    let result = parse_params("{super.key, required this.label, int count = 0}");
    let names: Vec<_> = result.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["label", "count"]);
    assert!(result[0].is_required);
    assert!(
        result[0].type_name.is_empty(),
        "filled from the field later"
    );
}

#[test]
fn test_golden_gen_report_creation() {
    let report = GoldenGenReport {
        widgets_found: 5,
        widgets_already_tested: 1,
        files_generated: 4,
        generated: vec![],
        skipped: vec!["TestWidget".to_string()],
    };

    assert_eq!(report.widgets_found, 5);
    assert_eq!(report.widgets_already_tested, 1);
    assert_eq!(report.files_generated, 4);
    assert_eq!(report.skipped.len(), 1);
}

#[test]
fn test_write_golden_html_report() {
    let temp_dir = TempDir::new().unwrap();
    let report_path = temp_dir.path().join("report.html");

    let report = GoldenGenReport {
        widgets_found: 3,
        widgets_already_tested: 0,
        files_generated: 3,
        generated: vec![GeneratedTest {
            widget_name: "TestWidget".to_string(),
            source_file: PathBuf::from("lib/widgets/test_widget.dart"),
            test_file: PathBuf::from("test/widgets/test_widget_test.dart"),
            test_content: "// test".to_string(),
            constructor_params: vec![],
        }],
        skipped: vec![],
    };

    let result = write_golden_html_report(&report, &report_path);
    assert!(result.is_ok());
    assert!(report_path.exists());

    let content = fs::read_to_string(&report_path).unwrap();
    assert!(content.contains("Golden Test Generation Report"));
    assert!(content.contains("TestWidget"));
}

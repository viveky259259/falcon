use super::*;

#[test]
fn test_drift_category_display_naming() {
    assert_eq!(DriftCategory::Naming.to_string(), "naming");
}

#[test]
fn test_drift_category_display_architecture() {
    assert_eq!(DriftCategory::Architecture.to_string(), "architecture");
}

#[test]
fn test_drift_category_display_error_handling() {
    assert_eq!(DriftCategory::ErrorHandling.to_string(), "error-handling");
}

#[test]
fn test_drift_category_display_state_management() {
    assert_eq!(
        DriftCategory::StateManagement.to_string(),
        "state-management"
    );
}

#[test]
fn test_drift_category_display_pattern() {
    assert_eq!(DriftCategory::Pattern.to_string(), "pattern");
}

#[test]
fn test_collect_dart_files_only_dart() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(root, "lib/main.dart", "void main() {}");
    write_file(root, "lib/home.dart", "class HomePage {}");
    write_file(root, "lib/styles.css", ".btn {}");
    write_file(root, "pubspec.yaml", "name: app");
    write_file(root, "README.md", "# App");

    let files = collect_dart_files(root);
    assert_eq!(files.len(), 2, "should only collect .dart files");
    for f in &files {
        assert_eq!(f.extension().and_then(|e| e.to_str()), Some("dart"));
    }
}

#[test]
fn test_collect_dart_files_nested_directories() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(root, "lib/a.dart", "");
    write_file(root, "lib/sub/b.dart", "");
    write_file(root, "test/a_test.dart", "");
    write_file(root, "lib/config.json", "{}");

    let files = collect_dart_files(root);
    assert_eq!(files.len(), 3);
}

#[test]
fn test_collect_dart_files_empty_dir() {
    let tmp = TempDir::new().unwrap();
    let files = collect_dart_files(tmp.path());
    assert!(files.is_empty());
}

#[test]
fn test_detect_drift_no_files_returns_100_score() {
    let tmp = TempDir::new().unwrap();
    let report = detect_drift(tmp.path(), None).unwrap();
    assert_eq!(report.drift_score, 100.0);
    assert_eq!(report.files_analyzed, 0);
    assert!(report.findings.is_empty());
}

#[test]
fn test_detect_drift_clean_project_no_findings() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // snake_case files, PascalCase classes, clean architecture dirs
    write_file(root, "lib/domain/user.dart", "class UserEntity {}");
    write_file(root, "lib/data/repository.dart", "class UserRepository {}");

    let report = detect_drift(root, None).unwrap();
    assert!(report.drift_score > 0.0);
    // All files under domain/data — no architecture drift
    let arch_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::Architecture)
        .collect();
    assert!(arch_findings.is_empty());
}

#[test]
fn test_naming_drift_minority_file_name_flagged() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(root, "lib/home_page.dart", "class HomePage {}");
    write_file(root, "lib/user_model.dart", "class UserModel {}");
    write_file(root, "lib/MyWidget.dart", "class MyWidget {}");

    let report = detect_drift(root, None).unwrap();
    assert_eq!(report.conventions.naming.file_naming, "snake_case");
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.expected == "snake_case" && f.file.ends_with("MyWidget.dart")),
        "findings: {:?}",
        report.findings
    );
}

#[test]
fn test_naming_drift_private_state_class_is_pascal_case() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(
            root,
            "lib/home_screen.dart",
            "class HomeScreen extends StatefulWidget {}\nclass _HomeScreenState extends State<HomeScreen> {}\n",
        );
    write_file(root, "lib/bad.dart", "class my_widget_thing {}\n");

    let report = detect_drift(root, None).unwrap();
    assert_eq!(report.conventions.naming.class_naming, "PascalCase");
    let class_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.expected == "PascalCase")
        .map(|f| f.actual.as_str())
        .collect();
    assert_eq!(class_findings, vec!["my_widget_thing"]);
}

#[test]
fn test_drift_skips_dart_tool_and_build_output() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(root, "lib/main.dart", "void main() {}");
    write_file(
        root,
        ".dart_tool/flutter_build/dart_plugin_registrant.dart",
        "class _PluginRegistrant {}",
    );
    write_file(root, "build/Generated.dart", "class x {}");

    let report = detect_drift(root, None).unwrap();
    assert_eq!(report.files_analyzed, 1, "findings: {:?}", report.findings);
}

#[test]
fn test_since_works_for_a_package_inside_a_larger_repo() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path();
    let pkg = repo.join("packages/app");
    write_file(&pkg, "lib/main.dart", "void main() {}\n");
    git(repo, &["init", "-q"]);
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "init"]);

    write_file(&pkg, "lib/main.dart", "void main() {}\n// edited\n");
    write_file(&pkg, "lib/new_screen.dart", "class NewScreen {}\n");

    let report = detect_drift(&pkg, Some("HEAD")).unwrap();
    assert_eq!(
        report.files_analyzed, 2,
        "edited and untracked files should both count"
    );
}

#[test]
fn test_since_outside_git_repo_has_a_clear_error() {
    let tmp = TempDir::new().unwrap();
    write_file(tmp.path(), "lib/main.dart", "void main() {}");
    let in_repo = std::process::Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(tmp.path())
        .output()
        .is_ok_and(|o| o.status.success());
    if in_repo {
        return; // the temp directory sits inside a repository on this machine
    }
    let err = detect_drift(tmp.path(), Some("HEAD"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("not inside one"), "{err}");
}

#[test]
fn test_naming_drift_mixed_convention_no_file_findings() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // One snake_case and one mixed-case file → convention = "mixed"
    // The check is guarded by file_naming == "snake_case", so no file-naming
    // drift findings should appear.
    write_file(root, "lib/home_page.dart", "class HomePage {}");
    write_file(root, "lib/MyWidget.dart", "class MyWidget {}");

    let report = detect_drift(root, None).unwrap();
    // With mixed convention the file-naming guard is inactive; no file-naming
    // findings for the mixed-case file.
    let file_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::Naming && f.expected == "snake_case")
        .collect();
    assert!(
        file_findings.is_empty(),
        "mixed convention should not produce file-naming findings"
    );
}

#[test]
fn test_naming_drift_snake_case_file_clean() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(root, "lib/home_page.dart", "class HomePage {}");
    write_file(root, "lib/user_model.dart", "class UserModel {}");

    let report = detect_drift(root, None).unwrap();
    let naming: Vec<_> = report
        .findings
        .iter()
        .filter(|f| {
            f.category == DriftCategory::Naming
                && (f.file.contains("home_page") || f.file.contains("user_model"))
        })
        .collect();
    assert!(
        naming.is_empty(),
        "snake_case files should not trigger naming drift"
    );
}

#[test]
fn test_naming_drift_generated_file_not_flagged() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(root, "lib/home_page.dart", "class HomePage {}");
    // .g.dart and .freezed.dart are exempted from file naming drift check
    // even when convention is snake_case. The generated files have uppercase
    // names but end with exempted suffixes.
    write_file(root, "lib/user_model.g.dart", "// generated");
    write_file(root, "lib/user_model.freezed.dart", "// generated");

    let report = detect_drift(root, None).unwrap();
    let file_naming_drift: Vec<_> = report
        .findings
        .iter()
        .filter(|f| {
            f.category == DriftCategory::Naming
                && (f.file.ends_with(".g.dart") || f.file.ends_with(".freezed.dart"))
        })
        .collect();
    assert!(
        file_naming_drift.is_empty(),
        ".g.dart and .freezed.dart should be exempt from file naming drift"
    );
}

#[test]
fn test_naming_drift_lowercase_abstract_class_flagged() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Only abstract classes — convention scanner misses them, so
    // class_names is empty → class_naming defaults to "PascalCase".
    // check_naming_drift still checks "abstract class" lines.
    write_file(root, "lib/base.dart", "abstract class BaseRepo {}");
    write_file(root, "lib/helper.dart", "abstract class helperUtils {}");

    let report = detect_drift(root, None).unwrap();
    let class_naming: Vec<_> = report
        .findings
        .iter()
        .filter(|f| {
            f.category == DriftCategory::Naming
                && f.expected == "PascalCase"
                && f.file.contains("helper.dart")
        })
        .collect();
    assert!(
        !class_naming.is_empty(),
        "lowercase abstract class name should trigger PascalCase drift"
    );
}

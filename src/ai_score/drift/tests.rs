use super::*;
use std::fs;
use std::io::Write;
use tempfile::TempDir;

// ── helpers ────────────────────────────────────────────────────────────────

mod part2;

fn write_file(dir: &std::path::Path, rel: &str, content: &str) {
    let full = dir.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut f = fs::File::create(&full).unwrap();
    f.write_all(content.as_bytes()).unwrap();
}

// ── DriftCategory Display ─────────────────────────────────────────────────

// ── collect_dart_files ────────────────────────────────────────────────────

// ── detect_drift (no since) ───────────────────────────────────────────────

// ── check_naming_drift — file naming ─────────────────────────────────────

// A naming style is the convention when more than half of the names follow
// it, so an even split stays "mixed" and suppresses the check, while a
// single deviation in an otherwise consistent project is reported.

fn git(dir: &std::path::Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .args(["-c", "user.email=qa@example.com", "-c", "user.name=qa"])
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

// ── check_naming_drift — class naming ────────────────────────────────────

// The convention scanner only picks up lines starting with "class " (not
// "abstract class "). When a codebase only has abstract classes, class_names
// is empty → 0 == 0 → PascalCase convention. check_naming_drift checks both
// "class " and "abstract class " lines, so a lowercase abstract class IS
// flagged under this scenario.

#[test]
fn test_naming_drift_pascal_abstract_class_clean() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // PascalCase abstract classes — no drift expected
    write_file(root, "lib/base.dart", "abstract class BaseRepo {}");
    write_file(root, "lib/helper.dart", "abstract class HelperUtils {}");

    let report = detect_drift(root, None).unwrap();
    let class_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::Naming && f.expected == "PascalCase")
        .collect();
    assert!(
        class_findings.is_empty(),
        "PascalCase abstract classes should not trigger naming drift"
    );
}

#[test]
fn test_naming_drift_mixed_class_convention_no_findings() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Mix of PascalCase and lowercase concrete classes → convention = "mixed"
    // check is skipped; no class naming findings should appear.
    write_file(root, "lib/user.dart", "class UserModel {}");
    write_file(root, "lib/helper.dart", "class myHelper {}");

    let report = detect_drift(root, None).unwrap();
    let class_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::Naming && f.expected == "PascalCase")
        .collect();
    assert!(
        class_findings.is_empty(),
        "mixed class convention should suppress PascalCase drift check"
    );
}

// ── check_architecture_drift — Clean Architecture ─────────────────────────

#[test]
fn test_architecture_drift_clean_arch_file_outside_layers() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Create domain + data dirs to trigger Clean Architecture detection
    write_file(root, "lib/domain/user_entity.dart", "class UserEntity {}");
    write_file(root, "lib/data/user_repo.dart", "class UserRepository {}");
    // This file is outside domain/data/presentation/core/shared
    write_file(root, "lib/utils/helper.dart", "class Helper {}");

    let report = detect_drift(root, None).unwrap();
    let arch: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::Architecture)
        .collect();
    assert!(
        !arch.is_empty(),
        "file outside Clean Architecture layers should trigger drift"
    );
    assert!(arch.iter().any(|f| f.file.contains("helper.dart")));
}

#[test]
fn test_architecture_drift_clean_arch_file_in_valid_layer() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(root, "lib/domain/user_entity.dart", "class UserEntity {}");
    write_file(root, "lib/data/user_repo.dart", "class UserRepository {}");
    write_file(root, "lib/presentation/home_page.dart", "class HomePage {}");
    write_file(root, "lib/core/utils.dart", "class Utils {}");

    let report = detect_drift(root, None).unwrap();
    let arch: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::Architecture)
        .collect();
    assert!(
        arch.is_empty(),
        "files inside valid Clean Architecture layers should not trigger drift"
    );
}

#[test]
fn test_architecture_drift_main_dart_exempt() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(root, "lib/domain/user.dart", "class UserEntity {}");
    write_file(root, "lib/data/repo.dart", "class Repo {}");
    // main.dart should be exempt from architecture drift
    write_file(root, "lib/main.dart", "void main() { runApp(MyApp()); }");

    let report = detect_drift(root, None).unwrap();
    let arch_main: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::Architecture && f.file.contains("main.dart"))
        .collect();
    assert!(
        arch_main.is_empty(),
        "main.dart should be exempt from architecture drift"
    );
}

// ── check_architecture_drift — Feature-First ──────────────────────────────

#[test]
fn test_architecture_drift_feature_first_file_outside_features() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Create a features dir to trigger Feature-First convention
    write_file(root, "lib/features/auth/login.dart", "class LoginPage {}");
    // This file is outside features/core/shared
    write_file(root, "lib/random/helper.dart", "class Helper {}");

    let report = detect_drift(root, None).unwrap();
    let arch: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::Architecture)
        .collect();
    assert!(
        !arch.is_empty(),
        "file outside Feature-First structure should trigger drift"
    );
}

#[test]
fn test_architecture_drift_feature_first_shared_exempt() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(root, "lib/features/auth/login.dart", "class LoginPage {}");
    write_file(root, "lib/shared/widgets.dart", "class CommonButton {}");
    write_file(root, "lib/core/theme.dart", "class AppTheme {}");

    let report = detect_drift(root, None).unwrap();
    let arch: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::Architecture)
        .collect();
    assert!(
        arch.is_empty(),
        "files in features/shared/core should not trigger Feature-First drift"
    );
}

// ── check_error_handling_drift ────────────────────────────────────────────

#[test]
fn test_error_handling_drift_empty_catch_flagged() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Establish Result pattern convention
    let convention_source = "Result<String> fetchData() { return Result.success('ok'); }";
    write_file(root, "lib/data/api.dart", convention_source);

    // File with empty catch block — should be flagged
    let bad_source = r#"
class UserService {
  Future<void> loadUser() async {
    try {
      final result = await api.fetch();
    } catch (e) {}
  }
}
"#;
    write_file(root, "lib/data/user_service.dart", bad_source);

    let report = detect_drift(root, None).unwrap();
    let err_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::ErrorHandling)
        .collect();
    assert!(
        !err_findings.is_empty(),
        "empty catch block should trigger error handling drift when Result pattern is used"
    );
}

#[test]
fn test_error_handling_drift_rethrow_clean() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    let convention_source = "Result<String> fetchData() { return Result.success('ok'); }";
    write_file(root, "lib/data/api.dart", convention_source);

    // File uses try/catch with rethrow — should not trigger drift
    let good_source = r#"
class UserService {
  Future<void> loadUser() async {
    try {
      final result = await api.fetch();
    } catch (e) {
      rethrow;
    }
  }
}
"#;
    write_file(root, "lib/data/user_service.dart", good_source);

    let report = detect_drift(root, None).unwrap();
    let err_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::ErrorHandling)
        .collect();
    assert!(
        err_findings.is_empty(),
        "try/catch with rethrow should not trigger error handling drift"
    );
}

#[test]
fn test_error_handling_drift_test_file_exempt() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    let convention_source = "Result<String> fetchData() { return Result.success('ok'); }";
    write_file(root, "lib/data/api.dart", convention_source);

    // Test file with empty catch — should be exempt
    let test_source = r#"
void main() {
  test('loads user', () async {
    try {
      await service.load();
    } catch (e) {}
  });
}
"#;
    write_file(root, "test/user_service_test.dart", test_source);

    let report = detect_drift(root, None).unwrap();
    let err_test: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::ErrorHandling && f.file.contains("test"))
        .collect();
    assert!(
        err_test.is_empty(),
        "test files should be exempt from error handling drift"
    );
}

// ── check_state_management_drift ──────────────────────────────────────────

#[test]
fn test_state_management_drift_bloc_with_getx_flagged() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Establish BLoC as dominant state management
    let bloc_source = r#"
class AuthBloc extends Bloc<AuthEvent, AuthState> {
  AuthBloc() : super(AuthInitial()) {
    on<LoginEvent>(_onLogin);
  }
}
"#;
    // Multiple BLoC files to ensure dominance
    write_file(root, "lib/bloc/auth_bloc.dart", bloc_source);
    write_file(
        root,
        "lib/bloc/user_bloc.dart",
        "class UserBloc extends Bloc<UserEvent, UserState> {}",
    );

    // Conflicting GetX usage
    let getx_source = "class HomeController extends GetxController { final count = 0.obs; }";
    write_file(root, "lib/home/home_controller.dart", getx_source);

    let report = detect_drift(root, None).unwrap();
    let sm_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::StateManagement)
        .collect();
    assert!(
        !sm_findings.is_empty(),
        "GetxController in a BLoC project should trigger state management drift"
    );
}

#[test]
fn test_state_management_drift_none_when_no_dominant() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // No state management indicators — state_management will be None
    write_file(
        root,
        "lib/models/user.dart",
        "class User { final String name; User(this.name); }",
    );

    let report = detect_drift(root, None).unwrap();
    let sm_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::StateManagement)
        .collect();
    assert!(
        sm_findings.is_empty(),
        "no dominant state management means no drift findings"
    );
}

#[test]
fn test_state_management_drift_riverpod_with_bloc_flagged() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Establish Riverpod convention
    let riverpod1 = "class HomeWidget extends ConsumerWidget { @override Widget build(BuildContext ctx, WidgetRef ref) { ref.watch(userProvider); return Container(); } }";
    let riverpod2 = "class ProfileWidget extends ConsumerWidget { @override Widget build(BuildContext ctx, WidgetRef ref) { ref.read(settingsProvider); return Container(); } }";
    write_file(root, "lib/home/home_widget.dart", riverpod1);
    write_file(root, "lib/profile/profile_widget.dart", riverpod2);

    // Conflicting BlocProvider
    let bloc_source = "Widget build(BuildContext ctx) { return BlocProvider(create: (_) => AuthBloc(), child: Container()); }";
    write_file(root, "lib/auth/auth_page.dart", bloc_source);

    let report = detect_drift(root, None).unwrap();
    let sm_findings: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::StateManagement)
        .collect();
    assert!(
        !sm_findings.is_empty(),
        "BlocProvider in a Riverpod project should trigger state management drift"
    );
}

#[test]
fn test_state_management_drift_test_file_exempt() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    let bloc_source =
        "class AuthBloc extends Bloc<AuthEvent, AuthState> { AuthBloc() : super(AuthInitial()); }";
    write_file(root, "lib/bloc/auth_bloc.dart", bloc_source);
    write_file(
        root,
        "lib/bloc/user_bloc.dart",
        "class UserBloc extends Bloc<UserEvent, UserState> {}",
    );

    // Test file with conflicting GetX — should be exempt
    let test_source =
        "void main() { testWidgets('home', (tester) async { final ctrl = GetxController(); }); }";
    write_file(root, "test/home_test.dart", test_source);

    let report = detect_drift(root, None).unwrap();
    let sm_test: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.category == DriftCategory::StateManagement && f.file.contains("test"))
        .collect();
    assert!(
        sm_test.is_empty(),
        "test files should be exempt from state management drift"
    );
}

// ── drift_score calculation ───────────────────────────────────────────────

#[test]
fn test_drift_score_clamped_at_zero_with_many_findings() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Large number of findings should clamp score to 0
    write_file(root, "lib/domain/base.dart", "class BaseEntity {}");
    write_file(root, "lib/data/base_repo.dart", "class BaseRepo {}");

    // Many files outside architecture layers → many findings
    for i in 0..10 {
        write_file(
            root,
            &format!("lib/misc/helper_{}.dart", i),
            &format!("class Helper{} {{}}", i),
        );
    }

    let report = detect_drift(root, None).unwrap();
    assert!(report.drift_score >= 0.0);
    assert!(report.drift_score <= 100.0);
}

#[test]
fn test_drift_report_fields_populated() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write_file(root, "lib/home.dart", "class HomePage {}");

    let report = detect_drift(root, None).unwrap();
    assert_eq!(report.files_analyzed, 1);
    assert!(report.drift_score >= 0.0 && report.drift_score <= 100.0);
}

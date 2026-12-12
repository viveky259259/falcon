
use super::*;
use std::fs;
use std::io::Write;
use tempfile::TempDir;

// ── helpers ───────────────────────────────────────────────────────────────

/// Create a Dart file inside `dir` at the given relative path.
fn make_dart(dir: &TempDir, rel: &str, content: &str) {
    let full = dir.path().join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut f = fs::File::create(&full).unwrap();
    write!(f, "{}", content).unwrap();
}

// ── classify_layer ────────────────────────────────────────────────────────

#[test]
fn classify_layer_clean_domain() {
    assert_eq!(
        classify_layer("Clean Architecture", "lib/domain/entities"),
        "Domain"
    );
}

#[test]
fn classify_layer_clean_data() {
    assert_eq!(
        classify_layer("Clean Architecture", "lib/data/repositories"),
        "Data"
    );
}

#[test]
fn classify_layer_clean_presentation() {
    assert_eq!(
        classify_layer("Clean Architecture", "lib/presentation/screens"),
        "Presentation"
    );
}

#[test]
fn classify_layer_clean_core() {
    assert_eq!(
        classify_layer("Clean Architecture", "lib/core/utils"),
        "Core"
    );
}

#[test]
fn classify_layer_clean_other() {
    assert_eq!(classify_layer("Clean Architecture", "lib/helpers"), "Other");
}

#[test]
fn classify_layer_feature_first_features() {
    assert_eq!(
        classify_layer("Feature-First", "lib/features/auth"),
        "Feature"
    );
}

#[test]
fn classify_layer_feature_first_core() {
    assert_eq!(classify_layer("Feature-First", "lib/core"), "Core");
}

#[test]
fn classify_layer_feature_first_shared() {
    assert_eq!(
        classify_layer("Feature-First", "lib/shared/widgets"),
        "Shared"
    );
}

#[test]
fn classify_layer_feature_first_other() {
    assert_eq!(classify_layer("Feature-First", "lib/utils"), "Other");
}

#[test]
fn classify_layer_unknown_pattern() {
    assert_eq!(classify_layer("MVC/MVVM", "lib/domain"), "Unclassified");
    assert_eq!(
        classify_layer("Flat/Custom", "lib/features"),
        "Unclassified"
    );
}

// ── check_arch_violations ─────────────────────────────────────────────────

#[test]
fn no_violations_clean_arch_clean_domain() {
    let mut violations = Vec::new();
    let source = "class UserEntity {}";
    check_arch_violations(
        "Clean Architecture",
        "lib/domain/entities/user.dart",
        source,
        &mut violations,
    );
    assert!(violations.is_empty());
}

#[test]
fn clean_arch_domain_imports_data_triggers_violation() {
    let mut violations = Vec::new();
    let source = "import 'package:app/data/repositories/user_repo.dart';\nclass UserUseCase {}";
    check_arch_violations(
        "Clean Architecture",
        "lib/domain/usecases/user_use_case.dart",
        source,
        &mut violations,
    );
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].violation_type, "layer-violation");
    assert!(violations[0]
        .message
        .contains("Domain layer imports from data/presentation"));
}

#[test]
fn clean_arch_domain_imports_presentation_triggers_violation() {
    let mut violations = Vec::new();
    let source = "import 'package:app/presentation/screens/home.dart';\nclass Domain {}";
    check_arch_violations(
        "Clean Architecture",
        "lib/domain/usecases/something.dart",
        source,
        &mut violations,
    );
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].violation_type, "layer-violation");
}

#[test]
fn clean_arch_data_imports_presentation_triggers_violation() {
    let mut violations = Vec::new();
    let source = "import 'package:app/presentation/widgets/spinner.dart';\nclass DataRepo {}";
    check_arch_violations(
        "Clean Architecture",
        "lib/data/repos/user.dart",
        source,
        &mut violations,
    );
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].violation_type, "layer-violation");
    assert!(violations[0]
        .message
        .contains("Data layer imports from presentation"));
}

#[test]
fn clean_arch_data_no_presentation_import_no_violation() {
    let mut violations = Vec::new();
    let source = "import 'package:app/domain/entities/user.dart';\nclass UserRepo {}";
    check_arch_violations(
        "Clean Architecture",
        "lib/data/repos/user.dart",
        source,
        &mut violations,
    );
    assert!(violations.is_empty());
}

#[test]
fn clean_arch_domain_no_banned_import_no_violation() {
    let mut violations = Vec::new();
    // import present but doesn't reference /data/ or /presentation/
    let source = "import 'package:app/core/utils.dart';\nclass Entity {}";
    check_arch_violations(
        "Clean Architecture",
        "lib/domain/entities/entity.dart",
        source,
        &mut violations,
    );
    assert!(violations.is_empty());
}

#[test]
fn feature_first_cross_feature_import_triggers_violation() {
    let mut violations = Vec::new();
    let source = "import 'package:app/features/auth/login.dart';\nclass ProfilePage {}";
    check_arch_violations(
        "Feature-First",
        "lib/features/profile/profile_page.dart",
        source,
        &mut violations,
    );
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].violation_type, "cross-feature");
    assert!(violations[0].message.contains("profile"));
}

#[test]
fn feature_first_same_feature_import_no_violation() {
    let mut violations = Vec::new();
    let source = "import 'package:app/features/auth/widgets/button.dart';\nclass LoginPage {}";
    check_arch_violations(
        "Feature-First",
        "lib/features/auth/pages/login_page.dart",
        source,
        &mut violations,
    );
    assert!(violations.is_empty());
}

#[test]
fn feature_first_non_feature_file_no_violation() {
    let mut violations = Vec::new();
    let source = "import 'package:app/features/auth/widgets/button.dart';\nclass SharedWidget {}";
    check_arch_violations(
        "Feature-First",
        "lib/shared/widgets/common.dart",
        source,
        &mut violations,
    );
    assert!(violations.is_empty());
}

#[test]
fn unknown_pattern_no_violations() {
    let mut violations = Vec::new();
    let source = "import 'package:app/data/repos/user.dart';\nclass Anything {}";
    check_arch_violations(
        "Flat/Custom",
        "lib/domain/file.dart",
        source,
        &mut violations,
    );
    assert!(violations.is_empty());
}

// ── analyze_architecture (orchestrator) ───────────────────────────────────

#[test]
fn analyze_architecture_empty_dir_returns_flat_custom() {
    let dir = TempDir::new().unwrap();
    let report = analyze_architecture(dir.path()).unwrap();
    assert_eq!(report.detected_pattern, "Flat/Custom");
    assert!(
        (report.layer_compliance - 100.0).abs() < f64::EPSILON,
        "No files → compliance should be 100.0"
    );
    assert!(report.violations.is_empty());
    assert!(report.module_map.is_empty());
    assert!(report.complexity_hotspots.is_empty());
}

#[test]
fn analyze_architecture_flat_custom_suggestion_present() {
    let dir = TempDir::new().unwrap();
    // Place a single Dart file with no domain/data/features dirs
    make_dart(&dir, "lib/main.dart", "void main() {}");
    let report = analyze_architecture(dir.path()).unwrap();
    assert_eq!(report.detected_pattern, "Flat/Custom");
    assert!(report
        .suggestions
        .iter()
        .any(|s| s.contains("Clean Architecture")));
}

#[test]
fn analyze_architecture_clean_arch_detected() {
    let dir = TempDir::new().unwrap();
    // detect_conventions needs both "domain" and "data" directories
    make_dart(&dir, "lib/domain/entities/user.dart", "class User {}");
    make_dart(&dir, "lib/data/repos/user_repo.dart", "class UserRepo {}");
    let report = analyze_architecture(dir.path()).unwrap();
    assert_eq!(report.detected_pattern, "Clean Architecture");
}

#[test]
fn analyze_architecture_feature_first_detected() {
    let dir = TempDir::new().unwrap();
    // detect_conventions needs a "features" directory
    make_dart(&dir, "lib/features/auth/login.dart", "class LoginPage {}");
    let report = analyze_architecture(dir.path()).unwrap();
    assert_eq!(report.detected_pattern, "Feature-First");
}

#[test]
fn analyze_architecture_hotspot_for_large_file() {
    let dir = TempDir::new().unwrap();
    // 501 lines triggers a hotspot; create 6 to also trigger the suggestion
    let big_content = "// line\n".repeat(501);
    for i in 0..6 {
        make_dart(&dir, &format!("lib/big{}.dart", i), &big_content);
    }
    let report = analyze_architecture(dir.path()).unwrap();
    assert!(report.complexity_hotspots.len() >= 6);
    assert!(report.complexity_hotspots[0].lines > 500);
    // With >5 hotspots the suggestion should mention 500 lines
    assert!(report.suggestions.iter().any(|s| s.contains("500 lines")));
}

#[test]
fn analyze_architecture_single_hotspot_no_suggestion() {
    let dir = TempDir::new().unwrap();
    // Only 1 hotspot → no "500 lines" suggestion (threshold is >5)
    let big_content = "// line\n".repeat(501);
    make_dart(&dir, "lib/only_one_big.dart", &big_content);
    let report = analyze_architecture(dir.path()).unwrap();
    assert_eq!(report.complexity_hotspots.len(), 1);
    assert!(report.complexity_hotspots[0].reason.contains("lines"));
    // suggestion only emitted if >5 hotspots; here it should NOT appear
    assert!(!report.suggestions.iter().any(|s| s.contains("500 lines")));
}

#[test]
fn analyze_architecture_small_file_no_hotspot() {
    let dir = TempDir::new().unwrap();
    make_dart(&dir, "lib/small.dart", "class Small {}\n");
    let report = analyze_architecture(dir.path()).unwrap();
    assert!(report.complexity_hotspots.is_empty());
}

#[test]
fn analyze_architecture_test_files_ignored() {
    let dir = TempDir::new().unwrap();
    // Files inside /test/ must be skipped
    let big_content = "// line\n".repeat(501);
    make_dart(&dir, "test/widget_test.dart", &big_content);
    let report = analyze_architecture(dir.path()).unwrap();
    assert!(report.complexity_hotspots.is_empty());
    assert!(report.module_map.is_empty());
}

#[test]
fn analyze_architecture_generated_files_ignored() {
    let dir = TempDir::new().unwrap();
    // .g.dart files must be skipped
    make_dart(&dir, "lib/models/user.g.dart", "class UserG {}");
    let report = analyze_architecture(dir.path()).unwrap();
    assert!(report.module_map.is_empty());
}

#[test]
fn analyze_architecture_module_map_populated() {
    let dir = TempDir::new().unwrap();
    make_dart(&dir, "lib/domain/entities/user.dart", "class User {}");
    make_dart(&dir, "lib/data/repos/user_repo.dart", "class UserRepo {}");
    let report = analyze_architecture(dir.path()).unwrap();
    assert!(!report.module_map.is_empty());
    // each module_map entry has a known layer
    for m in &report.module_map {
        assert!(!m.layer.is_empty());
    }
}

#[test]
fn analyze_architecture_many_violations_triggers_ci_suggestion() {
    let dir = TempDir::new().unwrap();
    // Create 11+ domain files that each import from data → 11 violations
    for i in 0..12 {
        let content = format!(
            "import 'package:app/data/repos/repo{}.dart';\nclass Entity{} {{}}\n",
            i, i
        );
        make_dart(
            &dir,
            &format!("lib/domain/entities/entity{}.dart", i),
            &content,
        );
    }
    // Also need a data dir for Clean Architecture detection
    make_dart(&dir, "lib/data/source.dart", "class Source {}");
    let report = analyze_architecture(dir.path()).unwrap();
    assert_eq!(report.detected_pattern, "Clean Architecture");
    assert!(report.violations.len() > 10);
    assert!(report
        .suggestions
        .iter()
        .any(|s| s.contains("enforce with falcon check-layers")));
}

#[test]
fn analyze_architecture_compliance_decreases_with_violations() {
    let dir = TempDir::new().unwrap();
    make_dart(
        &dir,
        "lib/domain/use.dart",
        "import 'package:app/data/r.dart';\nclass U {}",
    );
    make_dart(&dir, "lib/data/repo.dart", "class Repo {}");
    let report = analyze_architecture(dir.path()).unwrap();
    assert_eq!(report.detected_pattern, "Clean Architecture");
    assert!(
        report.layer_compliance < 100.0,
        "Compliance should drop with violations"
    );
}

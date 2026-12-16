use super::*;

#[test]
fn test_collect_dart_files_excludes_generated() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let lib_dir = dir.path().join("lib");
    fs::create_dir_all(&lib_dir).unwrap();

    fs::write(lib_dir.join("main.dart"), "void main() {}").unwrap();
    fs::write(lib_dir.join("model.g.dart"), "final c = Color(0xFF000000);").unwrap();
    fs::write(lib_dir.join("model.freezed.dart"), "// gen").unwrap();
    fs::write(lib_dir.join("injection.config.dart"), "// gen").unwrap();

    let files = collect_dart_files(dir.path()).unwrap();
    // Only main.dart survives: generated files are skipped by suffix.
    assert_eq!(files.len(), 1);
    assert!(files[0].ends_with("main.dart"));
}

#[test]
fn test_collect_dart_files_excludes_build_dir() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let lib_dir = dir.path().join("lib");
    let build_dir = dir.path().join("build").join("app");
    fs::create_dir_all(&lib_dir).unwrap();
    fs::create_dir_all(&build_dir).unwrap();

    fs::write(lib_dir.join("main.dart"), "void main() {}").unwrap();
    fs::write(build_dir.join("generated.dart"), "// build output").unwrap();

    let files = collect_dart_files(dir.path()).unwrap();
    assert_eq!(files.len(), 1);
    assert!(files[0].ends_with("main.dart"));
}

#[test]
fn test_collect_dart_files_non_dart_excluded() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let lib_dir = dir.path().join("lib");
    fs::create_dir_all(&lib_dir).unwrap();

    fs::write(lib_dir.join("main.dart"), "void main() {}").unwrap();
    fs::write(lib_dir.join("README.md"), "# readme").unwrap();
    fs::write(lib_dir.join("pubspec.yaml"), "name: app").unwrap();

    let files = collect_dart_files(dir.path()).unwrap();
    assert_eq!(files.len(), 1);
}

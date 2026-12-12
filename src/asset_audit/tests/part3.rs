use super::*;

#[test]
fn audit_reports_unreferenced_file_in_declared_directory() {
    let dir = TempDir::new().unwrap();
    make_file(
        dir.path(),
        "pubspec.yaml",
        b"name: app\nflutter:\n  assets:\n    - assets/images/\n",
    );
    make_file(dir.path(), "assets/images/used.png", b"used");
    make_file(dir.path(), "assets/images/orphan.png", b"orphan");
    make_file(dir.path(), "assets/images/nested/deep.png", b"deep");
    make_file(
        dir.path(),
        "lib/main.dart",
        b"final a = Image.asset('assets/images/used.png');\n",
    );
    let report = audit_assets(dir.path()).unwrap();
    let unused: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.category == "Unused")
        .map(|i| crate::paths::slash(&i.file))
        .collect();
    assert_eq!(unused, vec!["assets/images/orphan.png".to_string()]);
}

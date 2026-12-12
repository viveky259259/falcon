use super::*;

#[test]
fn root_is_the_nearest_pubspec_from_a_file_or_folder() {
    let p = project();
    let root = p.path().canonicalize().unwrap();
    assert_eq!(
        project_root(&p.path().join("lib/src/a.dart")),
        Some(root.clone())
    );
    assert_eq!(project_root(&p.path().join("lib")), Some(root));
    assert_eq!(project_root(Path::new("/")), None);
}

#[test]
fn ensure_writes_readme_and_ignores_volatile_folders_once() {
    let p = project();
    let sessions = ensure(p.path(), "sessions").unwrap();
    assert!(sessions.is_dir());
    let ignore = std::fs::read_to_string(p.path().join(".falcon-data/.gitignore")).unwrap();
    assert!(ignore.contains("cache/") && ignore.contains("runtime/"));
    std::fs::write(p.path().join(".falcon-data/README.md"), "mine").unwrap();
    ensure(p.path(), "cache").unwrap();
    assert_eq!(
        std::fs::read_to_string(p.path().join(".falcon-data/README.md")).unwrap(),
        "mine"
    );
}

#[test]
fn stamps_are_utc_and_sortable() {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_796_550_015_123);
    assert_eq!(stamp(t), "20261206-094015-123");
    assert_eq!(stamp(std::time::UNIX_EPOCH), "19700101-000000-000");
}

#[test]
fn outputs_are_placed_indexed_listed_and_pruned() {
    let p = project();
    let shot = output_path(p.path(), "screenshots", "after tap!", "png").unwrap();
    assert!(shot.starts_with(p.path().join(".falcon-data/outputs/screenshots")));
    assert!(shot
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("-after-tap.png"));
    std::fs::write(&shot, b"png").unwrap();
    record_output(p.path(), "screenshots", &shot, "mcp:screenshot", true).unwrap();
    let listed = list_outputs(p.path(), Some("screenshots"));
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].tool, "mcp:screenshot");
    assert!(listed[0].managed);
    assert!(!listed[0].path.starts_with('/'));
    let mut older = Vec::new();
    for i in 0..3 {
        let f = output_path(p.path(), "screenshots", &format!("n{i}"), "png").unwrap();
        std::fs::write(&f, b"").unwrap();
        record_output(p.path(), "screenshots", &f, "mcp:screenshot", true).unwrap();
        older.push(f);
    }
    // Named by a caller, timestamp-shaped and older than everything:
    // never pruned, and neither is a file nobody recorded.
    let dir = p.path().join(".falcon-data/outputs/screenshots");
    let explicit = dir.join("20000101-000000-000-mine.png");
    std::fs::write(&explicit, b"").unwrap();
    record_output(p.path(), "screenshots", &explicit, "mcp:screenshot", false).unwrap();
    let unknown = dir.join("20000102-000000-000-x.png");
    std::fs::write(&unknown, b"").unwrap();
    let pruned = prune_kind(p.path(), "screenshots", 2);
    assert_eq!(pruned.removed, 2, "{pruned:?}");
    assert!(pruned.failed.is_empty());
    assert!(
        !shot.exists() && !older[0].exists(),
        "the oldest managed go"
    );
    assert!(
        older[1].exists() && older[2].exists(),
        "the newest are kept"
    );
    assert!(explicit.exists(), "explicit outputs are kept");
    assert!(unknown.exists(), "unrecorded files are kept");
    let ignore = std::fs::read_to_string(p.path().join(".falcon-data/.gitignore")).unwrap();
    assert!(ignore.contains("outputs/"));
}

use super::*;

#[test]
fn test_audit_config_default_threshold() {
    let cfg = AuditConfig::default();
    assert_eq!(cfg.oversized_threshold_bytes, 200 * 1024);
}

#[test]
fn test_audit_config_default_image_extensions() {
    let cfg = AuditConfig::default();
    assert!(cfg.image_extensions.contains(&"png"));
    assert!(cfg.image_extensions.contains(&"jpg"));
    assert!(cfg.image_extensions.contains(&"svg"));
    assert!(cfg.image_extensions.contains(&"webp"));
}

#[test]
fn test_audit_config_default_webp_candidates() {
    let cfg = AuditConfig::default();
    assert!(cfg.webp_conversion_candidates.contains(&"png"));
    assert!(cfg.webp_conversion_candidates.contains(&"jpg"));
    assert!(cfg.webp_conversion_candidates.contains(&"jpeg"));
}

#[test]
fn test_asset_severity_ordering() {
    assert!(AssetSeverity::Error > AssetSeverity::Warning);
    assert!(AssetSeverity::Warning > AssetSeverity::Info);
}

#[test]
fn test_asset_severity_score_deduction() {
    assert_eq!(AssetSeverity::Info.score_deduction(), 2);
    assert_eq!(AssetSeverity::Warning.score_deduction(), 5);
    assert_eq!(AssetSeverity::Error.score_deduction(), 10);
}

#[test]
fn test_asset_severity_color_name() {
    assert_eq!(AssetSeverity::Info.color_name(), "blue");
    assert_eq!(AssetSeverity::Warning.color_name(), "yellow");
    assert_eq!(AssetSeverity::Error.color_name(), "red");
}

#[test]
fn test_asset_severity_symbol() {
    assert_eq!(AssetSeverity::Info.symbol(), "ℹ");
    assert_eq!(AssetSeverity::Warning.symbol(), "⚠");
    assert_eq!(AssetSeverity::Error.symbol(), "✕");
}

#[test]
fn test_asset_severity_equality() {
    assert_eq!(AssetSeverity::Info, AssetSeverity::Info);
    assert_ne!(AssetSeverity::Info, AssetSeverity::Warning);
}

#[test]
fn test_format_bytes() {
    assert_eq!(format_bytes(512), "512 B");
    assert_eq!(format_bytes(1024), "1.0 KB");
    assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
}

#[test]
fn test_format_bytes_zero() {
    assert_eq!(format_bytes(0), "0 B");
}

#[test]
fn test_format_bytes_boundary_kb() {
    // 1023 bytes is still in B range
    assert!(format_bytes(1023).ends_with(" B"));
    // 1024 bytes is exactly 1.0 KB
    assert_eq!(format_bytes(1024), "1.0 KB");
}

#[test]
fn test_format_bytes_large_mb() {
    let result = format_bytes(5 * 1024 * 1024);
    assert!(result.contains("MB"));
    assert!(result.contains("5.0"));
}

#[test]
fn test_format_bytes_fractional_kb() {
    // 1536 bytes = 1.5 KB
    let result = format_bytes(1536);
    assert!(result.contains("KB"));
    assert!(result.contains("1.5"));
}

#[test]
fn test_format_score_green() {
    let score = format_score(95);
    assert!(score.contains("95"));
}

#[test]
fn test_format_score_yellow() {
    let score = format_score(75);
    assert!(score.contains("75"));
}

#[test]
fn test_format_score_red() {
    let score = format_score(50);
    assert!(score.contains("50"));
}

#[test]
fn test_format_score_boundary_90() {
    // 90 is the lower bound for green
    let score = format_score(90);
    assert!(score.contains("90"));
}

#[test]
fn test_format_score_boundary_70() {
    // 70 is the lower bound for yellow
    let score = format_score(70);
    assert!(score.contains("70"));
}

#[test]
fn test_format_score_zero() {
    let score = format_score(0);
    assert!(score.contains("0"));
}

#[test]
fn test_format_score_100() {
    let score = format_score(100);
    assert!(score.contains("100"));
}

#[test]
fn test_extract_rgb_green() {
    assert_eq!(extract_rgb("#10b981"), "16, 185, 129");
}

#[test]
fn test_extract_rgb_without_hash() {
    assert_eq!(extract_rgb("ff0000"), "255, 0, 0");
}

#[test]
fn test_extract_rgb_black() {
    assert_eq!(extract_rgb("#000000"), "0, 0, 0");
}

#[test]
fn test_extract_rgb_white() {
    assert_eq!(extract_rgb("#ffffff"), "255, 255, 255");
}

#[test]
fn test_extract_rgb_invalid_falls_back() {
    // Non-6-char hex falls back to the default purple
    let result = extract_rgb("#abc");
    assert_eq!(result, "99, 102, 241");
}

#[test]
fn test_extract_rgb_empty_falls_back() {
    let result = extract_rgb("");
    assert_eq!(result, "99, 102, 241");
}

#[test]
fn test_extract_asset_references() {
    let mut referenced = HashSet::new();
    extract_asset_references("Image.asset('assets/images/logo.png')", &mut referenced);
    assert!(referenced.contains(&PathBuf::from("assets/images/logo.png")));
}

#[test]
fn test_extract_asset_references_double_quotes() {
    let mut referenced = HashSet::new();
    extract_asset_references(r#"Image.asset("assets/images/icon.png")"#, &mut referenced);
    assert!(referenced.contains(&PathBuf::from("assets/images/icon.png")));
}

#[test]
fn test_extract_asset_references_ignores_non_assets() {
    let mut referenced = HashSet::new();
    extract_asset_references("String text = 'some random text'", &mut referenced);
    assert!(referenced.is_empty());
}

#[test]
fn test_extract_asset_references_multiple_on_same_line() {
    let mut referenced = HashSet::new();
    extract_asset_references(
        "var a = 'assets/a.png'; var b = 'assets/b.png';",
        &mut referenced,
    );
    assert!(referenced.contains(&PathBuf::from("assets/a.png")));
    assert!(referenced.contains(&PathBuf::from("assets/b.png")));
}

#[test]
fn test_extract_asset_references_escape_sequence() {
    // An escaped backslash inside a string should not break parsing
    let mut referenced = HashSet::new();
    extract_asset_references(r"var x = 'assets/img\\test.png';", &mut referenced);
    // The path is collected (backslash is part of the string)
    assert!(!referenced.is_empty());
}

#[test]
fn test_extract_asset_references_empty_string_ignored() {
    let mut referenced = HashSet::new();
    extract_asset_references("var x = '';", &mut referenced);
    assert!(referenced.is_empty());
}

#[test]
fn test_extract_asset_references_non_asset_string_ignored() {
    let mut referenced = HashSet::new();
    extract_asset_references("var x = 'images/logo.png';", &mut referenced);
    // Does NOT start with 'assets/' so should be ignored
    assert!(referenced.is_empty());
}

#[test]
fn test_parse_pubspec_assets_no_pubspec() {
    let dir = TempDir::new().unwrap();
    let result = parse_pubspec_assets(dir.path()).unwrap();
    assert!(result.is_empty());
}

#[test]
fn test_parse_pubspec_assets_with_assets() {
    let dir = TempDir::new().unwrap();
    let pubspec =
        "name: myapp\nflutter:\n  assets:\n    - assets/logo.png\n    - assets/icon.png\n";
    make_file(dir.path(), "pubspec.yaml", pubspec.as_bytes());
    let result = parse_pubspec_assets(dir.path()).unwrap();
    assert!(result.contains(&PathBuf::from("assets/logo.png")));
    assert!(result.contains(&PathBuf::from("assets/icon.png")));
}

#[test]
fn test_parse_pubspec_assets_empty_assets_section() {
    let dir = TempDir::new().unwrap();
    let pubspec = "name: myapp\nflutter:\n  uses-material-design: true\n";
    make_file(dir.path(), "pubspec.yaml", pubspec.as_bytes());
    let result = parse_pubspec_assets(dir.path()).unwrap();
    assert!(result.is_empty());
}

#[test]
fn test_parse_pubspec_assets_comment_lines_skipped() {
    let dir = TempDir::new().unwrap();
    let pubspec = "name: myapp\nflutter:\n  assets:\n    # a comment\n    - assets/real.png\n";
    make_file(dir.path(), "pubspec.yaml", pubspec.as_bytes());
    let result = parse_pubspec_assets(dir.path()).unwrap();
    assert!(result.contains(&PathBuf::from("assets/real.png")));
    // Comment lines should not produce paths
    assert_eq!(result.len(), 1);
}

#[test]
fn test_parse_pubspec_assets_section_ends_at_non_dash_line() {
    let dir = TempDir::new().unwrap();
    // After the assets section ends we have another key
    let pubspec =
        "name: myapp\nflutter:\n  assets:\n    - assets/img.png\n  uses-material-design: true\n";
    make_file(dir.path(), "pubspec.yaml", pubspec.as_bytes());
    let result = parse_pubspec_assets(dir.path()).unwrap();
    assert!(result.contains(&PathBuf::from("assets/img.png")));
    assert_eq!(result.len(), 1);
}

#[test]
fn test_collect_assets_finds_png() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "assets/logo.png", b"\x89PNG\r\n\x1a\n");
    let cfg = AuditConfig::default();
    let assets = collect_assets(dir.path(), &cfg).unwrap();
    assert!(!assets.is_empty());
    let names: Vec<_> = assets
        .iter()
        .map(|(p, _)| p.to_string_lossy().to_string())
        .collect();
    assert!(names.iter().any(|n| n.contains("logo.png")));
}

#[test]
fn test_collect_assets_skips_build_dir() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "build/outputs/logo.png", b"\x89PNG");
    let cfg = AuditConfig::default();
    let assets = collect_assets(dir.path(), &cfg).unwrap();
    // File inside /build/ must be excluded
    assert!(assets.is_empty());
}

#[test]
fn test_collect_assets_skips_git_dir() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), ".git/objects/logo.png", b"\x89PNG");
    let cfg = AuditConfig::default();
    let assets = collect_assets(dir.path(), &cfg).unwrap();
    assert!(assets.is_empty());
}

#[test]
fn test_collect_assets_ignores_dart_files() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "lib/main.dart", b"void main() {}");
    let cfg = AuditConfig::default();
    let assets = collect_assets(dir.path(), &cfg).unwrap();
    assert!(assets.is_empty());
}

#[test]
fn test_collect_assets_multiple_extensions() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "assets/a.png", b"\x89PNG");
    make_file(dir.path(), "assets/b.jpg", b"\xff\xd8\xff");
    make_file(dir.path(), "assets/c.svg", b"<svg></svg>");
    let cfg = AuditConfig::default();
    let assets = collect_assets(dir.path(), &cfg).unwrap();
    assert_eq!(assets.len(), 3);
}

#[test]
fn test_find_referenced_assets_from_dart_file() {
    let dir = TempDir::new().unwrap();
    let dart_src = "Widget build(ctx) => Image.asset('assets/images/logo.png');";
    make_file(dir.path(), "lib/main.dart", dart_src.as_bytes());
    let referenced = find_referenced_assets(dir.path()).unwrap();
    assert!(referenced.contains(&PathBuf::from("assets/images/logo.png")));
}

#[test]
fn test_find_referenced_assets_skips_comments() {
    let dir = TempDir::new().unwrap();
    let dart_src = "// Image.asset('assets/hidden.png')\nvar x = 1;";
    make_file(dir.path(), "lib/widget.dart", dart_src.as_bytes());
    let referenced = find_referenced_assets(dir.path()).unwrap();
    // Commented-out references should NOT be collected
    assert!(!referenced.contains(&PathBuf::from("assets/hidden.png")));
}

#[test]
fn test_find_referenced_assets_non_dart_files_ignored() {
    let dir = TempDir::new().unwrap();
    // A yaml file with an asset path should not contribute references
    make_file(dir.path(), "config.yaml", b"path: 'assets/background.png'");
    let referenced = find_referenced_assets(dir.path()).unwrap();
    assert!(referenced.is_empty());
}

#[test]
fn test_find_referenced_assets_empty_dir() {
    let dir = TempDir::new().unwrap();
    let referenced = find_referenced_assets(dir.path()).unwrap();
    assert!(referenced.is_empty());
}

#[test]
fn test_compute_file_hash_returns_ok() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "test.bin", b"hello world");
    let hash = compute_file_hash(&dir.path().join("test.bin"));
    assert!(hash.is_ok());
}

#[test]
fn test_compute_file_hash_same_content_same_hash() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "a.bin", b"identical content");
    make_file(dir.path(), "b.bin", b"identical content");
    let ha = compute_file_hash(&dir.path().join("a.bin")).unwrap();
    let hb = compute_file_hash(&dir.path().join("b.bin")).unwrap();
    assert_eq!(ha, hb);
}

#[test]
fn test_compute_file_hash_different_content_different_hash() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "a.bin", b"content A");
    make_file(dir.path(), "b.bin", b"content B");
    let ha = compute_file_hash(&dir.path().join("a.bin")).unwrap();
    let hb = compute_file_hash(&dir.path().join("b.bin")).unwrap();
    assert_ne!(ha, hb);
}

#[test]
fn test_compute_file_hash_empty_file() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "empty.bin", b"");
    let hash = compute_file_hash(&dir.path().join("empty.bin"));
    assert!(hash.is_ok());
    assert_eq!(hash.unwrap(), 0);
}

#[test]
fn test_compute_file_hash_nonexistent_returns_err() {
    let dir = TempDir::new().unwrap();
    let result = compute_file_hash(&dir.path().join("no_such_file.bin"));
    assert!(result.is_err());
}

#[test]
fn test_find_duplicates_identical_files() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "assets/a.png", b"\x89PNG same content");
    make_file(dir.path(), "assets/b.png", b"\x89PNG same content");
    let assets = vec![
        (PathBuf::from("assets/a.png"), 18u64),
        (PathBuf::from("assets/b.png"), 18u64),
    ];
    let dups = find_duplicates(dir.path(), &assets).unwrap();
    assert_eq!(dups.len(), 1);
    assert_eq!(dups[0].len(), 2);
}

#[test]
fn test_find_duplicates_no_duplicates() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "assets/a.png", b"content A");
    make_file(dir.path(), "assets/b.png", b"content B");
    let assets = vec![
        (PathBuf::from("assets/a.png"), 9u64),
        (PathBuf::from("assets/b.png"), 9u64),
    ];
    let dups = find_duplicates(dir.path(), &assets).unwrap();
    assert!(dups.is_empty());
}

#[test]
fn find_duplicates_ignores_files_sharing_only_a_prefix() {
    // Same first 4 KB, different tails and sizes: not duplicates.
    let dir = TempDir::new().unwrap();
    let head = vec![b'A'; 5000];
    let mut a = head.clone();
    a.extend_from_slice(b"tail-a");
    let mut b = head;
    b.extend_from_slice(&[b'B'; 3000]);
    make_file(dir.path(), "assets/a.png", &a);
    make_file(dir.path(), "assets/b.png", &b);
    let assets = vec![
        (PathBuf::from("assets/a.png"), a.len() as u64),
        (PathBuf::from("assets/b.png"), b.len() as u64),
    ];
    assert!(find_duplicates(dir.path(), &assets).unwrap().is_empty());
}

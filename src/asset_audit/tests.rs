use super::*;
use std::io::Write;
use tempfile::TempDir;

// ── helpers ────────────────────────────────────────────────────────────────

mod part2;
mod part3;

fn make_file(dir: &Path, rel: &str, content: &[u8]) {
    let full = dir.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut f = fs::File::create(&full).unwrap();
    f.write_all(content).unwrap();
}

// ── AuditConfig::default ──────────────────────────────────────────────────

// ── AssetSeverity methods ─────────────────────────────────────────────────

// ── format_bytes ──────────────────────────────────────────────────────────

// ── format_score ─────────────────────────────────────────────────────────

// ── extract_rgb ───────────────────────────────────────────────────────────

// ── extract_asset_references ──────────────────────────────────────────────

// ── parse_pubspec_assets ──────────────────────────────────────────────────

// ── collect_assets ────────────────────────────────────────────────────────

// ── find_referenced_assets ────────────────────────────────────────────────

// ── compute_file_hash ─────────────────────────────────────────────────────

// ── find_duplicates ───────────────────────────────────────────────────────

#[test]
fn audit_skips_directory_used_through_interpolation() {
    let dir = TempDir::new().unwrap();
    make_file(
        dir.path(),
        "pubspec.yaml",
        b"name: app\nflutter:\n  assets:\n    - assets/flags/\n",
    );
    make_file(dir.path(), "assets/flags/de.png", b"de");
    make_file(
        dir.path(),
        "lib/main.dart",
        b"final a = Image.asset('assets/flags/$code.png');\n",
    );
    let report = audit_assets(dir.path()).unwrap();
    assert!(report.issues.iter().all(|i| i.category != "Unused"));
}

#[test]
fn audit_skips_directory_used_through_concatenation() {
    for code in [
        "const base = 'assets/icons/';\nfinal a = Image.asset(base + name);\n",
        "final a = Image.asset('assets/icons/icon_' + name + '.png');\n",
    ] {
        let dir = TempDir::new().unwrap();
        make_file(
            dir.path(),
            "pubspec.yaml",
            b"name: app\nflutter:\n  assets:\n    - assets/icons/\n",
        );
        make_file(dir.path(), "assets/icons/icon_home.png", b"home");
        make_file(dir.path(), "lib/main.dart", code.as_bytes());
        let report = audit_assets(dir.path()).unwrap();
        assert!(
            report.issues.iter().all(|i| i.category != "Unused"),
            "{code}: {:?}",
            report.issues
        );
    }
}

#[test]
fn audit_rejects_missing_path() {
    let dir = TempDir::new().unwrap();
    let err = audit_assets(&dir.path().join("missing")).unwrap_err();
    assert!(err.to_string().contains("does not exist"));
}

#[test]
fn test_find_duplicates_empty_asset_list() {
    let dir = TempDir::new().unwrap();
    let dups = find_duplicates(dir.path(), &[]).unwrap();
    assert!(dups.is_empty());
}

// ── check_svg_optimization ────────────────────────────────────────────────

#[test]
fn test_check_svg_optimization_clean_svg() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "assets/icon.svg", b"<svg><circle/></svg>");
    let paths = vec![PathBuf::from("assets/icon.svg")];
    let result = check_svg_optimization(dir.path(), &paths).unwrap();
    assert!(result.is_empty());
}

#[test]
fn test_check_svg_optimization_embedded_font() {
    let dir = TempDir::new().unwrap();
    let svg = b"<svg><defs><font-face/></font></defs></svg>";
    make_file(dir.path(), "assets/font.svg", svg);
    let paths = vec![PathBuf::from("assets/font.svg")];
    let result = check_svg_optimization(dir.path(), &paths).unwrap();
    assert_eq!(result.len(), 1);
    assert!(result[0].1.contains("embedded fonts"));
}

#[test]
fn test_check_svg_optimization_doctype_flag() {
    let dir = TempDir::new().unwrap();
    let svg = b"<!DOCTYPE svg PUBLIC><svg></svg>";
    make_file(dir.path(), "assets/legacy.svg", svg);
    let paths = vec![PathBuf::from("assets/legacy.svg")];
    let result = check_svg_optimization(dir.path(), &paths).unwrap();
    assert_eq!(result.len(), 1);
    assert!(result[0].1.contains("DOCTYPE"));
}

#[test]
fn test_check_svg_optimization_xml_metadata_large() {
    let dir = TempDir::new().unwrap();
    // Make content > 500 bytes containing <?xml
    let mut svg = String::from("<?xml version=\"1.0\"?><svg>");
    for _ in 0..50 {
        svg.push_str("<rect width=\"10\" height=\"10\"/>");
    }
    svg.push_str("</svg>");
    make_file(dir.path(), "assets/meta.svg", svg.as_bytes());
    let paths = vec![PathBuf::from("assets/meta.svg")];
    let result = check_svg_optimization(dir.path(), &paths).unwrap();
    assert!(!result.is_empty());
    assert!(result[0].1.contains("metadata"));
}

#[test]
fn test_check_svg_optimization_missing_file_skipped() {
    let dir = TempDir::new().unwrap();
    // Path doesn't exist — should be silently skipped, not panic
    let paths = vec![PathBuf::from("assets/missing.svg")];
    let result = check_svg_optimization(dir.path(), &paths).unwrap();
    assert!(result.is_empty());
}

// ── audit_assets / audit_assets_with_threshold ────────────────────────────

#[test]
fn test_audit_assets_empty_project() {
    let dir = TempDir::new().unwrap();
    let report = audit_assets(dir.path()).unwrap();
    assert_eq!(report.total_assets, 0);
    assert_eq!(report.total_size_bytes, 0);
    assert!(report.issues.is_empty());
    assert_eq!(report.score, 100);
}

#[test]
fn test_audit_assets_with_threshold_custom_kb() {
    let dir = TempDir::new().unwrap();
    // Create a 10 KB image — below 200 KB default but above 5 KB custom threshold
    let data = vec![0u8; 10 * 1024];
    make_file(dir.path(), "assets/img.png", &data);
    // Use a 5 KB threshold — should flag the file as oversized
    let report = audit_assets_with_threshold(dir.path(), 5).unwrap();
    let oversized: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.category == "Oversized")
        .collect();
    assert!(!oversized.is_empty());
}

#[test]
fn test_audit_assets_counts_files_and_size() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "assets/a.png", b"\x89PNG data");
    make_file(dir.path(), "assets/b.png", b"\x89PNG data2");
    let report = audit_assets(dir.path()).unwrap();
    assert_eq!(report.total_assets, 2);
    assert!(report.total_size_bytes > 0);
}

#[test]
fn test_audit_assets_score_decrements_on_issues() {
    let dir = TempDir::new().unwrap();
    // Oversized image triggers a Warning (5 deduction each)
    let data = vec![0u8; 300 * 1024]; // 300 KB > 200 KB threshold
    make_file(dir.path(), "assets/big.png", &data);
    let report = audit_assets(dir.path()).unwrap();
    assert!(report.score < 100);
}

#[test]
fn test_audit_assets_unused_declared_asset() {
    let dir = TempDir::new().unwrap();
    // Declare asset in pubspec but do NOT create a Dart reference
    let pubspec = "name: app\nflutter:\n  assets:\n    - assets/unused.png\n";
    make_file(dir.path(), "pubspec.yaml", pubspec.as_bytes());
    // Create the actual file so it is considered "exists"
    make_file(dir.path(), "assets/unused.png", b"\x89PNG");
    let report = audit_assets(dir.path()).unwrap();
    let unused: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.category == "Unused")
        .collect();
    assert!(!unused.is_empty());
}

#[test]
fn test_audit_assets_duplicate_detection() {
    let dir = TempDir::new().unwrap();
    make_file(dir.path(), "assets/copy1.png", b"\x89PNG identical");
    make_file(dir.path(), "assets/copy2.png", b"\x89PNG identical");
    let report = audit_assets(dir.path()).unwrap();
    let dups: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.category == "Duplicate Asset")
        .collect();
    assert!(!dups.is_empty());
}

#[test]
fn test_audit_assets_webp_candidate_flagged() {
    let dir = TempDir::new().unwrap();
    // A PNG > 50 KB with no webp sibling triggers "No WebP Alternative"
    let data = vec![0u8; 60 * 1024];
    make_file(dir.path(), "assets/banner.png", &data);
    let report = audit_assets(dir.path()).unwrap();
    let no_webp: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.category == "No WebP Alternative")
        .collect();
    assert!(!no_webp.is_empty());
}

#[test]
fn test_audit_assets_webp_candidate_not_flagged_when_webp_exists() {
    let dir = TempDir::new().unwrap();
    // A PNG > 50 KB AND a matching .webp file — should not be flagged
    let data = vec![0u8; 60 * 1024];
    make_file(dir.path(), "assets/banner.png", &data);
    make_file(dir.path(), "assets/banner.webp", &data);
    let report = audit_assets(dir.path()).unwrap();
    let no_webp: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.category == "No WebP Alternative")
        .collect();
    assert!(no_webp.is_empty());
}

#[test]
fn test_audit_assets_svg_unoptimized_issue() {
    let dir = TempDir::new().unwrap();
    let svg = b"<svg><defs></defs></svg>";
    make_file(dir.path(), "assets/icon.svg", svg);
    let report = audit_assets(dir.path()).unwrap();
    let svg_issues: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.category == "Unoptimized SVG")
        .collect();
    assert!(!svg_issues.is_empty());
}

#[test]
fn test_audit_assets_potential_savings_nonzero_for_issues() {
    let dir = TempDir::new().unwrap();
    let data = vec![0u8; 300 * 1024];
    make_file(dir.path(), "assets/bigimg.png", &data);
    let report = audit_assets(dir.path()).unwrap();
    assert!(report.potential_savings_bytes > 0);
}

// ── write_asset_html_report / generate_html_report ────────────────────────

#[test]
fn test_write_asset_html_report_creates_file() {
    let dir = TempDir::new().unwrap();
    let report = AssetAuditReport {
        total_assets: 0,
        total_size_bytes: 0,
        issues: vec![],
        potential_savings_bytes: 0,
        score: 100,
    };
    let out = dir.path().join("report.html");
    write_asset_html_report(&report, &out).unwrap();
    assert!(out.exists());
}

#[test]
fn test_write_asset_html_report_contains_score() {
    let dir = TempDir::new().unwrap();
    let report = AssetAuditReport {
        total_assets: 3,
        total_size_bytes: 1024,
        issues: vec![],
        potential_savings_bytes: 0,
        score: 87,
    };
    let out = dir.path().join("report.html");
    write_asset_html_report(&report, &out).unwrap();
    let contents = fs::read_to_string(&out).unwrap();
    assert!(contents.contains("87"));
}

#[test]
fn test_generate_html_report_no_issues_message() {
    let report = AssetAuditReport {
        total_assets: 0,
        total_size_bytes: 0,
        issues: vec![],
        potential_savings_bytes: 0,
        score: 100,
    };
    let html = generate_html_report(&report);
    assert!(html.contains("All assets are optimized"));
}

#[test]
fn test_generate_html_report_contains_issue_category() {
    let issue = AssetIssue {
        severity: AssetSeverity::Warning,
        category: "Oversized".to_string(),
        file: PathBuf::from("assets/big.png"),
        detail: "Too large".to_string(),
        suggestion: "Compress it".to_string(),
        savings_bytes: 1024,
    };
    let report = AssetAuditReport {
        total_assets: 1,
        total_size_bytes: 5000,
        issues: vec![issue],
        potential_savings_bytes: 1024,
        score: 95,
    };
    let html = generate_html_report(&report);
    assert!(html.contains("Oversized"));
    assert!(html.contains("big.png"));
}

#[test]
fn test_generate_html_report_score_color_green() {
    let report = AssetAuditReport {
        total_assets: 0,
        total_size_bytes: 0,
        issues: vec![],
        potential_savings_bytes: 0,
        score: 95,
    };
    let html = generate_html_report(&report);
    // Green color hex
    assert!(html.contains("#10b981"));
}

#[test]
fn test_generate_html_report_score_color_yellow() {
    let mut issues = Vec::new();
    // Create enough warnings to push score into 70-89 range
    for i in 0..4 {
        issues.push(AssetIssue {
            severity: AssetSeverity::Warning,
            category: "Oversized".to_string(),
            file: PathBuf::from(format!("assets/img{}.png", i)),
            detail: "too big".to_string(),
            suggestion: "compress".to_string(),
            savings_bytes: 0,
        });
    }
    let report = AssetAuditReport {
        total_assets: 4,
        total_size_bytes: 1000,
        issues,
        potential_savings_bytes: 0,
        score: 80, // Manually set for simplicity
    };
    let html = generate_html_report(&report);
    assert!(html.contains("#f59e0b"));
}

#[test]
fn test_generate_html_report_score_color_red() {
    let report = AssetAuditReport {
        total_assets: 0,
        total_size_bytes: 0,
        issues: vec![],
        potential_savings_bytes: 0,
        score: 60,
    };
    let html = generate_html_report(&report);
    assert!(html.contains("#ef4444"));
}

#[test]
fn test_generate_html_report_severity_counts() {
    let issues = vec![
        AssetIssue {
            severity: AssetSeverity::Error,
            category: "Cat".to_string(),
            file: PathBuf::from("a.png"),
            detail: "d".to_string(),
            suggestion: "s".to_string(),
            savings_bytes: 0,
        },
        AssetIssue {
            severity: AssetSeverity::Warning,
            category: "Cat".to_string(),
            file: PathBuf::from("b.png"),
            detail: "d".to_string(),
            suggestion: "s".to_string(),
            savings_bytes: 0,
        },
        AssetIssue {
            severity: AssetSeverity::Info,
            category: "Cat".to_string(),
            file: PathBuf::from("c.png"),
            detail: "d".to_string(),
            suggestion: "s".to_string(),
            savings_bytes: 0,
        },
    ];
    let report = AssetAuditReport {
        total_assets: 3,
        total_size_bytes: 0,
        issues,
        potential_savings_bytes: 0,
        score: 83,
    };
    let html = generate_html_report(&report);
    // All three severity badges should appear
    assert!(html.contains("Error"));
    assert!(html.contains("Warning"));
    assert!(html.contains("Info"));
}

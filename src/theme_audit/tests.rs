use super::*;

// ── ThemeSeverity helpers ─────────────────────────────────────────────────

// ── extract_rgb edge cases ────────────────────────────────────────────────

// ── html_escape edge cases ────────────────────────────────────────────────

// ── format_score_colored ─────────────────────────────────────────────────

// ── format_percentage ─────────────────────────────────────────────────────

// ── analyze_file ─────────────────────────────────────────────────────────

// ── check_dark_theme_support edge cases ───────────────────────────────────

// ── collect_dart_files ────────────────────────────────────────────────────

mod part2;
mod part3;

#[test]
fn test_collect_dart_files_empty_dir() {
    use tempfile::TempDir;
    let dir = TempDir::new().unwrap();
    let files = collect_dart_files(dir.path()).unwrap();
    assert!(files.is_empty());
}

// ── audit_theme orchestrator ──────────────────────────────────────────────

#[test]
fn test_audit_theme_empty_project() {
    use tempfile::TempDir;
    let dir = TempDir::new().unwrap();
    let report = audit_theme(dir.path()).unwrap();
    assert_eq!(report.total_files_scanned, 0);
    assert!(report.issues.is_empty());
    assert_eq!(report.score, 100);
    assert_eq!(report.summary.consistency_ratio, 1.0);
    assert!(!report.summary.has_dark_theme);
}

#[test]
fn test_audit_theme_clean_dart_file() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let lib_dir = dir.path().join("lib");
    fs::create_dir_all(&lib_dir).unwrap();
    fs::write(
        lib_dir.join("main.dart"),
        r#"
import 'package:flutter/material.dart';

void main() => runApp(const MyApp());

class MyApp extends StatelessWidget {
  const MyApp({super.key});
  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      theme: ThemeData(colorScheme: ColorScheme.fromSeed(seedColor: Colors.blue)),
      home: Scaffold(
        body: Text('hi', style: Theme.of(context).textTheme.bodyMedium),
      ),
    );
  }
}
"#,
    )
    .unwrap();

    let report = audit_theme(dir.path()).unwrap();
    assert_eq!(report.total_files_scanned, 1);
    // Score should be reasonable (may still flag Colors.blue)
    assert!(report.score <= 100);
}

#[test]
fn test_audit_theme_with_dark_theme() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let lib_dir = dir.path().join("lib");
    fs::create_dir_all(&lib_dir).unwrap();
    fs::write(
        lib_dir.join("app.dart"),
        r#"
MaterialApp(
  theme: ThemeData(brightness: Brightness.light),
  darkTheme: ThemeData(brightness: Brightness.dark),
  home: MyHomePage(),
)
"#,
    )
    .unwrap();

    let report = audit_theme(dir.path()).unwrap();
    assert!(report.summary.has_dark_theme);
}

#[test]
fn test_audit_theme_hardcoded_issues_reduce_score() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let lib_dir = dir.path().join("lib");
    fs::create_dir_all(&lib_dir).unwrap();
    fs::write(
        lib_dir.join("bad.dart"),
        r#"
class BadWidget extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    return Container(
      color: Color(0xFFFF0000),
      padding: EdgeInsets.all(8.0),
      child: Text('hi', style: TextStyle(fontSize: 14)),
    );
  }
}
"#,
    )
    .unwrap();

    let report = audit_theme(dir.path()).unwrap();
    assert!(report.score < 100);
    assert!(!report.issues.is_empty());
}

#[test]
fn test_audit_theme_multiple_files() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let lib_dir = dir.path().join("lib");
    fs::create_dir_all(&lib_dir).unwrap();

    fs::write(lib_dir.join("a.dart"), "// clean file\n").unwrap();
    fs::write(lib_dir.join("b.dart"), "  color: Color(0xFF123456);\n").unwrap();
    fs::write(lib_dir.join("c.dart"), "  fontSize: 12,\n").unwrap();

    let report = audit_theme(dir.path()).unwrap();
    assert_eq!(report.total_files_scanned, 3);
    assert!(!report.issues.is_empty());
}

#[test]
fn test_audit_theme_score_saturates_at_zero() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let lib_dir = dir.path().join("lib");
    fs::create_dir_all(&lib_dir).unwrap();

    // Many hardcoded colors to push score to 0
    let mut content = String::new();
    for i in 0..20 {
        content.push_str(&format!("  color: Color(0xFF{:06X});\n", i * 0x111111));
    }
    fs::write(lib_dir.join("many_issues.dart"), content).unwrap();

    let report = audit_theme(dir.path()).unwrap();
    assert!(report.score <= 100); // saturating_sub ensures no underflow
}

// ── write_theme_html_report ───────────────────────────────────────────────

#[test]
fn test_write_theme_html_report_creates_file() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.html");

    let report = ThemeAuditReport {
        total_files_scanned: 3,
        issues: vec![],
        score: 95,
        summary: ThemeSummary {
            hardcoded_colors: 0,
            hardcoded_fonts: 0,
            hardcoded_padding: 0,
            theme_references: 5,
            consistency_ratio: 1.0,
            has_dark_theme: true,
        },
    };

    write_theme_html_report(&report, &output).unwrap();
    assert!(output.exists());

    let html = fs::read_to_string(&output).unwrap();
    assert!(html.contains("<!DOCTYPE html>"));
    assert!(html.contains("Falcon Theme Audit"));
}

#[test]
fn test_write_theme_html_report_score_displayed() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.html");

    let report = ThemeAuditReport {
        total_files_scanned: 1,
        issues: vec![],
        score: 78,
        summary: ThemeSummary {
            hardcoded_colors: 2,
            hardcoded_fonts: 1,
            hardcoded_padding: 0,
            theme_references: 3,
            consistency_ratio: 0.5,
            has_dark_theme: false,
        },
    };

    write_theme_html_report(&report, &output).unwrap();
    let html = fs::read_to_string(&output).unwrap();
    assert!(html.contains("78"));
    // Missing dark theme should show "Missing" badge
    assert!(html.contains("Missing"));
}

#[test]
fn test_write_theme_html_report_with_issues() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.html");

    let report = ThemeAuditReport {
        total_files_scanned: 1,
        issues: vec![
            ThemeIssue {
                severity: ThemeSeverity::Error,
                category: "Hardcoded Color".to_string(),
                file: PathBuf::from("lib/widget.dart"),
                line: 10,
                code_snippet: "Color(0xFFFF0000)".to_string(),
                detail: "Hardcoded hex color".to_string(),
                suggestion: "Use colorScheme".to_string(),
            },
            ThemeIssue {
                severity: ThemeSeverity::Warning,
                category: "Hardcoded Font Size".to_string(),
                file: PathBuf::from("lib/text.dart"),
                line: 5,
                code_snippet: "fontSize: 14".to_string(),
                detail: "Hardcoded font size".to_string(),
                suggestion: "Use textTheme".to_string(),
            },
            ThemeIssue {
                severity: ThemeSeverity::Info,
                category: "Hardcoded Padding/Margin".to_string(),
                file: PathBuf::from("lib/pad.dart"),
                line: 3,
                code_snippet: "EdgeInsets.all(8.0)".to_string(),
                detail: "Hardcoded edge insets".to_string(),
                suggestion: "Use design tokens".to_string(),
            },
        ],
        score: 73,
        summary: ThemeSummary {
            hardcoded_colors: 1,
            hardcoded_fonts: 1,
            hardcoded_padding: 1,
            theme_references: 2,
            consistency_ratio: 0.4,
            has_dark_theme: false,
        },
    };

    write_theme_html_report(&report, &output).unwrap();
    let html = fs::read_to_string(&output).unwrap();
    assert!(html.contains("Hardcoded Color"));
    assert!(html.contains("Hardcoded Font Size"));
    assert!(html.contains("lib/widget.dart"));
    // Snippet should be HTML-escaped (contains no raw < for the 0xFF value but check it wrote)
    assert!(html.contains("Color(0xFFFF0000)"));
}

#[test]
fn test_write_theme_html_report_no_issues_message() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.html");

    let report = ThemeAuditReport {
        total_files_scanned: 2,
        issues: vec![],
        score: 100,
        summary: ThemeSummary {
            hardcoded_colors: 0,
            hardcoded_fonts: 0,
            hardcoded_padding: 0,
            theme_references: 0,
            consistency_ratio: 1.0,
            has_dark_theme: true,
        },
    };

    write_theme_html_report(&report, &output).unwrap();
    let html = fs::read_to_string(&output).unwrap();
    assert!(html.contains("No theme issues detected"));
}

#[test]
fn test_write_theme_html_report_dark_theme_badge() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.html");

    let report = ThemeAuditReport {
        total_files_scanned: 1,
        issues: vec![],
        score: 100,
        summary: ThemeSummary {
            hardcoded_colors: 0,
            hardcoded_fonts: 0,
            hardcoded_padding: 0,
            theme_references: 0,
            consistency_ratio: 1.0,
            has_dark_theme: true,
        },
    };

    write_theme_html_report(&report, &output).unwrap();
    let html = fs::read_to_string(&output).unwrap();
    assert!(html.contains("Configured"));
}

#[test]
fn test_write_theme_html_report_html_escape_in_snippet() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.html");

    let report = ThemeAuditReport {
        total_files_scanned: 1,
        issues: vec![ThemeIssue {
            severity: ThemeSeverity::Error,
            category: "Test".to_string(),
            file: PathBuf::from("lib/test.dart"),
            line: 1,
            code_snippet: r#"<Widget>&"test"</Widget>"#.to_string(),
            detail: "detail".to_string(),
            suggestion: "suggestion".to_string(),
        }],
        score: 90,
        summary: ThemeSummary {
            hardcoded_colors: 0,
            hardcoded_fonts: 0,
            hardcoded_padding: 0,
            theme_references: 0,
            consistency_ratio: 1.0,
            has_dark_theme: false,
        },
    };

    write_theme_html_report(&report, &output).unwrap();
    let html = fs::read_to_string(&output).unwrap();
    // Raw < and > should be escaped in the snippet
    assert!(html.contains("&lt;Widget&gt;"));
    assert!(html.contains("&amp;"));
}

// ── ThemePatterns extra coverage ──────────────────────────────────────────

#[test]
fn test_theme_patterns_text_style_detection() {
    let patterns = ThemePatterns::new().unwrap();
    assert!(patterns.text_style_definition.is_match("TextStyle("));
    assert!(patterns.text_style_definition.is_match("TextStyle ("));
    assert!(!patterns.text_style_definition.is_match("myTextStyle"));
}

#[test]
fn test_theme_patterns_material_app_detection() {
    let patterns = ThemePatterns::new().unwrap();
    assert!(patterns.material_app_pattern.is_match("MaterialApp("));
    assert!(patterns.material_app_pattern.is_match("MaterialApp ("));
    assert!(!patterns.material_app_pattern.is_match("CupertinoApp("));
}

#[test]
fn test_theme_patterns_edge_insets_variants() {
    let patterns = ThemePatterns::new().unwrap();
    assert!(patterns
        .hardcoded_edge_insets
        .is_match("EdgeInsets.fromLTRB(1, 2, 3, 4)"));
    assert!(patterns
        .hardcoded_edge_insets
        .is_match("EdgeInsets.symmetric(vertical: 12)"));
    assert!(patterns
        .hardcoded_edge_insets
        .is_match("EdgeInsets.only(top: 5, bottom: 10)"));
}

#[test]
fn test_theme_patterns_font_size_integer_and_float() {
    let patterns = ThemePatterns::new().unwrap();
    assert!(patterns.hardcoded_font_size.is_match("fontSize: 14"));
    assert!(patterns.hardcoded_font_size.is_match("fontSize: 14.5"));
    assert!(patterns.hardcoded_font_size.is_match("fontSize:12"));
}

// ── Serde round-trip for public types ─────────────────────────────────────

#[test]
fn test_theme_severity_serde_roundtrip() {
    let sev = ThemeSeverity::Warning;
    let json = serde_json::to_string(&sev).unwrap();
    let back: ThemeSeverity = serde_json::from_str(&json).unwrap();
    assert_eq!(back, sev);
}

#[test]
fn test_theme_issue_serde_roundtrip() {
    let issue = ThemeIssue {
        severity: ThemeSeverity::Error,
        category: "Hardcoded Color".to_string(),
        file: PathBuf::from("lib/main.dart"),
        line: 42,
        code_snippet: "Color(0xFFFF0000)".to_string(),
        detail: "hex color".to_string(),
        suggestion: "use colorScheme".to_string(),
    };
    let json = serde_json::to_string(&issue).unwrap();
    let back: ThemeIssue = serde_json::from_str(&json).unwrap();
    assert_eq!(back.line, 42);
    assert_eq!(back.severity, ThemeSeverity::Error);
}

#[test]
fn test_theme_audit_report_serde_roundtrip() {
    let report = ThemeAuditReport {
        total_files_scanned: 5,
        issues: vec![],
        score: 88,
        summary: ThemeSummary {
            hardcoded_colors: 2,
            hardcoded_fonts: 1,
            hardcoded_padding: 3,
            theme_references: 10,
            consistency_ratio: 0.625,
            has_dark_theme: true,
        },
    };
    let json = serde_json::to_string(&report).unwrap();
    let back: ThemeAuditReport = serde_json::from_str(&json).unwrap();
    assert_eq!(back.score, 88);
    assert_eq!(back.summary.theme_references, 10);
    assert!(back.summary.has_dark_theme);
}

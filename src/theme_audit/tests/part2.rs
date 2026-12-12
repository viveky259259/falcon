use super::*;

#[test]
fn test_theme_severity_ordering() {
    assert!(ThemeSeverity::Error > ThemeSeverity::Warning);
    assert!(ThemeSeverity::Warning > ThemeSeverity::Info);
}

#[test]
fn test_theme_severity_score_deduction() {
    assert_eq!(ThemeSeverity::Info.score_deduction(), 2);
    assert_eq!(ThemeSeverity::Warning.score_deduction(), 5);
    assert_eq!(ThemeSeverity::Error.score_deduction(), 10);
}

#[test]
fn test_html_escape() {
    assert_eq!(html_escape("<div>"), "&lt;div&gt;");
    assert_eq!(html_escape("a & b"), "a &amp; b");
    assert_eq!(html_escape(r#""quote""#), r#"&quot;quote&quot;"#);
}

#[test]
fn test_extract_rgb() {
    assert_eq!(extract_rgb("#10b981"), "16, 185, 129");
    assert_eq!(extract_rgb("10b981"), "16, 185, 129");
}

#[test]
fn test_detect_hardcoded_hex_color() {
    let patterns = ThemePatterns::new().unwrap();
    assert!(patterns.hardcoded_color_hex.is_match("Color(0xFFFF0000)"));
    assert!(patterns.hardcoded_color_hex.is_match("Color(0xff00ff00)"));
    assert!(!patterns.hardcoded_color_hex.is_match("Color(0xZZZZZZZZ)"));
}

#[test]
fn test_detect_colors_class() {
    let patterns = ThemePatterns::new().unwrap();
    assert!(patterns.hardcoded_color_colors.is_match("Colors.red"));
    assert!(patterns.hardcoded_color_colors.is_match("Colors.blue"));
    assert!(patterns
        .hardcoded_color_colors
        .is_match("Colors.transparent"));
}

#[test]
fn test_detect_font_size() {
    let patterns = ThemePatterns::new().unwrap();
    assert!(patterns.hardcoded_font_size.is_match("fontSize: 14"));
    assert!(patterns.hardcoded_font_size.is_match("fontSize:14.5"));
    assert!(patterns.hardcoded_font_size.is_match("fontSize : 14"));
}

#[test]
fn test_detect_edge_insets() {
    let patterns = ThemePatterns::new().unwrap();
    assert!(patterns
        .hardcoded_edge_insets
        .is_match("EdgeInsets.all(8.0)"));
    assert!(patterns
        .hardcoded_edge_insets
        .is_match("EdgeInsets.symmetric(horizontal: 16.0)"));
    assert!(patterns
        .hardcoded_edge_insets
        .is_match("EdgeInsets.only(left: 10)"));
}

#[test]
fn test_detect_theme_reference() {
    let patterns = ThemePatterns::new().unwrap();
    assert!(patterns.theme_reference.is_match("Theme.of(context)"));
    assert!(patterns.theme_reference.is_match("Theme.of( context )"));
    assert!(patterns.theme_reference.is_match("context.theme"));
}

#[test]
fn test_detect_material_shade() {
    let patterns = ThemePatterns::new().unwrap();
    assert!(patterns.material_color_shade.is_match("Colors.blue[700]"));
    assert!(patterns.material_color_shade.is_match("Colors.red[500]"));
}

#[test]
fn test_dark_theme_detection() {
    let content_with_dark = r#"
            MaterialApp(
              theme: ThemeData(...),
              darkTheme: ThemeData(...),
            )
        "#;
    assert!(check_dark_theme_support(content_with_dark));

    let content_without_dark = r#"
            MaterialApp(
              theme: ThemeData(...),
            )
        "#;
    assert!(!check_dark_theme_support(content_without_dark));
}

#[test]
fn test_consistency_ratio_calculation() {
    let report = ThemeAuditReport {
        total_files_scanned: 5,
        issues: vec![],
        score: 100,
        summary: ThemeSummary {
            hardcoded_colors: 0,
            hardcoded_fonts: 0,
            hardcoded_padding: 0,
            theme_references: 10,
            consistency_ratio: 1.0,
            has_dark_theme: true,
        },
    };
    assert_eq!(report.summary.consistency_ratio, 1.0);
}

#[test]
fn test_score_calculation_with_issues() {
    let issues = vec![
        ThemeIssue {
            severity: ThemeSeverity::Error,
            category: "Test".to_string(),
            file: PathBuf::from("test.dart"),
            line: 1,
            code_snippet: "test".to_string(),
            detail: "test".to_string(),
            suggestion: "test".to_string(),
        },
        ThemeIssue {
            severity: ThemeSeverity::Warning,
            category: "Test".to_string(),
            file: PathBuf::from("test.dart"),
            line: 2,
            code_snippet: "test".to_string(),
            detail: "test".to_string(),
            suggestion: "test".to_string(),
        },
    ];

    let mut score: u32 = 100;
    for issue in &issues {
        score = score.saturating_sub(issue.severity.score_deduction());
    }
    assert_eq!(score, 85); // 100 - 10 - 5 = 85
}

#[test]
fn test_theme_severity_color_name() {
    assert_eq!(ThemeSeverity::Info.color_name(), "blue");
    assert_eq!(ThemeSeverity::Warning.color_name(), "yellow");
    assert_eq!(ThemeSeverity::Error.color_name(), "red");
}

#[test]
fn test_theme_severity_symbol() {
    assert_eq!(ThemeSeverity::Info.symbol(), "ℹ");
    assert_eq!(ThemeSeverity::Warning.symbol(), "⚠");
    assert_eq!(ThemeSeverity::Error.symbol(), "✕");
}

#[test]
fn test_theme_severity_equality() {
    assert_eq!(ThemeSeverity::Info, ThemeSeverity::Info);
    assert_ne!(ThemeSeverity::Info, ThemeSeverity::Error);
}

#[test]
fn test_extract_rgb_without_hash() {
    assert_eq!(extract_rgb("ef4444"), "239, 68, 68");
}

#[test]
fn test_extract_rgb_with_hash() {
    assert_eq!(extract_rgb("#ef4444"), "239, 68, 68");
    assert_eq!(extract_rgb("#f59e0b"), "245, 158, 11");
    assert_eq!(extract_rgb("#000000"), "0, 0, 0");
    assert_eq!(extract_rgb("#ffffff"), "255, 255, 255");
}

#[test]
fn test_extract_rgb_invalid_falls_back() {
    // Too short — not exactly 6 hex chars after stripping '#'
    let result = extract_rgb("#abc");
    assert_eq!(result, "6, 182, 212");
}

#[test]
fn test_extract_rgb_empty_falls_back() {
    let result = extract_rgb("");
    assert_eq!(result, "6, 182, 212");
}

#[test]
fn test_html_escape_single_quote() {
    assert_eq!(html_escape("it's"), "it&#39;s");
}

#[test]
fn test_html_escape_all_entities() {
    let input = r#"<a href="url" class='x'>a & b</a>"#;
    let expected = "&lt;a href=&quot;url&quot; class=&#39;x&#39;&gt;a &amp; b&lt;/a&gt;";
    assert_eq!(html_escape(input), expected);
}

#[test]
fn test_html_escape_no_special_chars() {
    let s = "hello world 123";
    assert_eq!(html_escape(s), s);
}

#[test]
fn test_html_escape_empty() {
    assert_eq!(html_escape(""), "");
}

#[test]
fn test_format_score_colored_high() {
    let result = format_score_colored(90);
    // Should contain the number
    assert!(result.contains("90"));
}

#[test]
fn test_format_score_colored_medium() {
    let result = format_score_colored(75);
    assert!(result.contains("75"));
}

#[test]
fn test_format_score_colored_low() {
    let result = format_score_colored(50);
    assert!(result.contains("50"));
}

#[test]
fn test_format_score_colored_boundaries() {
    // Exactly at boundary values
    let r85 = format_score_colored(85);
    assert!(r85.contains("85"));
    let r70 = format_score_colored(70);
    assert!(r70.contains("70"));
    let r69 = format_score_colored(69);
    assert!(r69.contains("69"));
}

#[test]
fn test_format_percentage_high() {
    let result = format_percentage(0.90);
    assert!(result.contains("90%"));
}

#[test]
fn test_format_percentage_medium() {
    let result = format_percentage(0.65);
    assert!(result.contains("65%"));
}

#[test]
fn test_format_percentage_low() {
    let result = format_percentage(0.40);
    assert!(result.contains("40%"));
}

#[test]
fn test_format_percentage_zero() {
    let result = format_percentage(0.0);
    assert!(result.contains("0%"));
}

#[test]
fn test_format_percentage_one() {
    let result = format_percentage(1.0);
    assert!(result.contains("100%"));
}

#[test]
fn test_analyze_file_clean_content() {
    let patterns = ThemePatterns::new().unwrap();
    let path = Path::new("lib/main.dart");
    let content = r#"
import 'package:flutter/material.dart';

class MyWidget extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    return Text('Hello', style: Theme.of(context).textTheme.bodyMedium);
  }
}
"#;
    let analysis = analyze_file(path, content, &patterns).unwrap();
    assert_eq!(analysis.hardcoded_colors, 0);
    assert_eq!(analysis.hardcoded_fonts, 0);
    assert_eq!(analysis.hardcoded_padding, 0);
    assert_eq!(analysis.theme_refs, 1);
    assert!(analysis.issues.is_empty());
}

#[test]
fn test_analyze_file_hardcoded_hex_color() {
    let patterns = ThemePatterns::new().unwrap();
    let path = Path::new("lib/widget.dart");
    let content = "  final color = Color(0xFFFF5500);";
    let analysis = analyze_file(path, content, &patterns).unwrap();
    assert_eq!(analysis.hardcoded_colors, 1);
    assert!(!analysis.issues.is_empty());
    assert_eq!(analysis.issues[0].severity, ThemeSeverity::Error);
    assert_eq!(analysis.issues[0].category, "Hardcoded Color");
}

#[test]
fn test_analyze_file_hardcoded_colors_class() {
    let patterns = ThemePatterns::new().unwrap();
    let path = Path::new("lib/widget.dart");
    let content = "  color: Colors.red,";
    let analysis = analyze_file(path, content, &patterns).unwrap();
    assert_eq!(analysis.hardcoded_colors, 1);
    assert!(!analysis.issues.is_empty());
    assert_eq!(analysis.issues[0].severity, ThemeSeverity::Warning);
}

#[test]
fn test_analyze_file_hardcoded_font_size() {
    let patterns = ThemePatterns::new().unwrap();
    let path = Path::new("lib/text.dart");
    let content = "  TextStyle(fontSize: 16.0)";
    let analysis = analyze_file(path, content, &patterns).unwrap();
    assert_eq!(analysis.hardcoded_fonts, 1);
    let font_issues: Vec<_> = analysis
        .issues
        .iter()
        .filter(|i| i.category == "Hardcoded Font Size")
        .collect();
    assert!(!font_issues.is_empty());
    assert_eq!(font_issues[0].severity, ThemeSeverity::Warning);
}

#[test]
fn test_analyze_file_hardcoded_edge_insets() {
    let patterns = ThemePatterns::new().unwrap();
    let path = Path::new("lib/padding.dart");
    let content = "  padding: EdgeInsets.all(8.0),";
    let analysis = analyze_file(path, content, &patterns).unwrap();
    assert_eq!(analysis.hardcoded_padding, 1);
    let pad_issues: Vec<_> = analysis
        .issues
        .iter()
        .filter(|i| i.category == "Hardcoded Padding/Margin")
        .collect();
    assert!(!pad_issues.is_empty());
    assert_eq!(pad_issues[0].severity, ThemeSeverity::Info);
}

#[test]
fn test_analyze_file_material_shade() {
    let patterns = ThemePatterns::new().unwrap();
    let path = Path::new("lib/colors.dart");
    let content = "  final c = Colors.blue[700];";
    let analysis = analyze_file(path, content, &patterns).unwrap();
    let shade_issues: Vec<_> = analysis
        .issues
        .iter()
        .filter(|i| i.category == "Direct Material Shade Access")
        .collect();
    assert!(!shade_issues.is_empty());
}

#[test]
fn test_analyze_file_skips_comments() {
    let patterns = ThemePatterns::new().unwrap();
    let path = Path::new("lib/commented.dart");
    let content = "  // Color(0xFFFF0000) this is a comment\n  // fontSize: 14 also comment";
    let analysis = analyze_file(path, content, &patterns).unwrap();
    assert_eq!(analysis.hardcoded_colors, 0);
    assert_eq!(analysis.hardcoded_fonts, 0);
    assert!(analysis.issues.is_empty());
}

#[test]
fn test_analyze_file_multiple_issues_same_line() {
    let patterns = ThemePatterns::new().unwrap();
    let path = Path::new("lib/multi.dart");
    // Two hex colors on same line
    let content = "  foo(Color(0xFFFF0000), Color(0xFF00FF00));";
    let analysis = analyze_file(path, content, &patterns).unwrap();
    // Two hex color issues
    let hex_issues: Vec<_> = analysis
        .issues
        .iter()
        .filter(|i| i.category == "Hardcoded Color")
        .collect();
    assert_eq!(hex_issues.len(), 2);
}

#[test]
fn test_analyze_file_theme_ref_count() {
    let patterns = ThemePatterns::new().unwrap();
    let path = Path::new("lib/themed.dart");
    let content = r#"
  var a = Theme.of(context).colorScheme.primary;
  var b = Theme.of(context).textTheme.bodyLarge;
  var c = context.theme.colorScheme.onPrimary;
"#;
    let analysis = analyze_file(path, content, &patterns).unwrap();
    assert_eq!(analysis.theme_refs, 3);
}

#[test]
fn test_analyze_file_path_stored_correctly() {
    let patterns = ThemePatterns::new().unwrap();
    let path = Path::new("lib/home/home_page.dart");
    let content = "final x = 1;";
    let analysis = analyze_file(path, content, &patterns).unwrap();
    assert_eq!(analysis.path, PathBuf::from("lib/home/home_page.dart"));
}

#[test]
fn test_dark_theme_requires_both_keywords() {
    // Has darkTheme: but no ThemeData(
    assert!(!check_dark_theme_support(
        "MaterialApp(darkTheme: myDark, theme: lightMode)"
    ));
    // Has ThemeData( but no darkTheme:
    assert!(!check_dark_theme_support(
        "MaterialApp(theme: ThemeData(primary: Colors.blue))"
    ));
    // Has both
    assert!(check_dark_theme_support(
        "darkTheme: ThemeData(brightness: Brightness.dark)"
    ));
}

#[test]
fn test_dark_theme_false_for_empty_content() {
    assert!(!check_dark_theme_support(""));
}

#[test]
fn test_collect_dart_files_basic() {
    use std::fs;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    let lib_dir = dir.path().join("lib");
    fs::create_dir_all(&lib_dir).unwrap();

    fs::write(lib_dir.join("main.dart"), "void main() {}").unwrap();
    fs::write(lib_dir.join("widget.dart"), "class W {}").unwrap();

    let files = collect_dart_files(dir.path()).unwrap();
    assert_eq!(files.len(), 2);
}

#[test]
fn audit_theme_rejects_missing_path() {
    let dir = tempfile::TempDir::new().unwrap();
    let err = audit_theme(&dir.path().join("missing")).unwrap_err();
    assert!(err.to_string().contains("does not exist"));
}

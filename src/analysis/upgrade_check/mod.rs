//! Flutter Upgrade Compatibility Checker — detect deprecated APIs
//! and patterns that may break in future Flutter versions.

mod api_use;

use crate::config::Severity;
use crate::reporters::Issue;
use api_use::{code_only, find_uses, ApiUse, Owner};
use colored::Colorize;
use std::path::Path;

/// A compatibility finding with migration guidance.
#[derive(Debug, Clone)]
pub struct CompatFinding {
    pub issue: Issue,
    pub deprecated_in: String,
    pub removed_in: Option<String>,
    pub migration: String,
}

/// A known deprecated Flutter/Dart API with version info.
struct DeprecatedApi {
    api: ApiUse,
    deprecated_in: &'static str,
    removed_in: Option<&'static str>,
    migration: &'static str,
    message: &'static str,
}

const fn call(
    name: &'static str,
    deprecated_in: &'static str,
    removed_in: Option<&'static str>,
    migration: &'static str,
    message: &'static str,
) -> DeprecatedApi {
    DeprecatedApi {
        api: ApiUse::Call(name),
        deprecated_in,
        removed_in,
        migration,
        message,
    }
}

/// A 2018-era `TextTheme` style removed in favour of the Material 3 names.
/// Names with a digit (`headline6`) exist nowhere else, so `.headline6` on
/// any receiver counts; generic ones (`caption`, `button`) only count on a
/// `textTheme` receiver or as a `TextTheme(...)` argument.
const fn text_style(
    name: &'static str,
    migration: &'static str,
    message: &'static str,
) -> DeprecatedApi {
    let bytes = name.as_bytes();
    let distinctive = bytes[bytes.len() - 1].is_ascii_digit();
    DeprecatedApi {
        api: ApiUse::Property {
            name,
            owner: Owner::TextTheme,
            any_receiver: distinctive,
        },
        deprecated_in: "Flutter 3.0",
        removed_in: Some("Flutter 4.0"),
        migration,
        message,
    }
}

const DEPRECATED_APIS: &[DeprecatedApi] = &[
    call(
        "FlatButton",
        "Flutter 1.22",
        Some("Flutter 2.0"),
        "Replace with TextButton",
        "FlatButton is removed — use TextButton with TextButton.styleFrom()",
    ),
    call(
        "RaisedButton",
        "Flutter 1.22",
        Some("Flutter 2.0"),
        "Replace with ElevatedButton",
        "RaisedButton is removed — use ElevatedButton",
    ),
    call(
        "OutlineButton",
        "Flutter 1.22",
        Some("Flutter 2.0"),
        "Replace with OutlinedButton",
        "OutlineButton is removed — use OutlinedButton",
    ),
    DeprecatedApi {
        api: ApiUse::Property {
            name: "accentColor",
            owner: Owner::ThemeData,
            any_receiver: false,
        },
        deprecated_in: "Flutter 2.0",
        removed_in: Some("Flutter 3.0"),
        migration: "Use colorScheme.secondary",
        message: "ThemeData.accentColor is removed — use Theme.of(context).colorScheme.secondary",
    },
    text_style(
        "bodyText1",
        "Use bodyLarge",
        "TextTheme.bodyText1 → bodyLarge",
    ),
    text_style(
        "bodyText2",
        "Use bodyMedium",
        "TextTheme.bodyText2 → bodyMedium",
    ),
    text_style(
        "headline1",
        "Use displayLarge",
        "TextTheme.headline1 → displayLarge",
    ),
    text_style(
        "headline2",
        "Use displayMedium",
        "TextTheme.headline2 → displayMedium",
    ),
    text_style(
        "headline3",
        "Use displaySmall",
        "TextTheme.headline3 → displaySmall",
    ),
    text_style(
        "headline4",
        "Use headlineMedium",
        "TextTheme.headline4 → headlineMedium",
    ),
    text_style(
        "headline5",
        "Use headlineSmall",
        "TextTheme.headline5 → headlineSmall",
    ),
    text_style(
        "headline6",
        "Use titleLarge",
        "TextTheme.headline6 → titleLarge",
    ),
    text_style(
        "subtitle1",
        "Use titleMedium",
        "TextTheme.subtitle1 → titleMedium",
    ),
    text_style(
        "subtitle2",
        "Use titleSmall",
        "TextTheme.subtitle2 → titleSmall",
    ),
    text_style("caption", "Use bodySmall", "TextTheme.caption → bodySmall"),
    text_style(
        "overline",
        "Use labelSmall",
        "TextTheme.overline → labelSmall",
    ),
    text_style("button", "Use labelLarge", "TextTheme.button → labelLarge"),
    DeprecatedApi {
        api: ApiUse::Static("ThemeData", "brightnessOf"),
        deprecated_in: "Flutter 3.0",
        removed_in: None,
        migration: "Use MediaQuery.platformBrightnessOf",
        message: "ThemeData.brightnessOf is deprecated",
    },
    call(
        "WillPopScope",
        "Flutter 3.12",
        None,
        "Use PopScope",
        "WillPopScope is deprecated — use PopScope with canPop and onPopInvokedWithResult",
    ),
];

/// Check a project for Flutter upgrade compatibility issues.
pub fn check_upgrade_compatibility(root: &Path) -> Vec<CompatFinding> {
    let mut findings = Vec::new();

    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "dart"))
        .filter(|e| {
            !crate::paths::has_generated_suffix(e.path())
                && !crate::paths::in_test_dir(root, e.path())
        })
    {
        let source = match std::fs::read_to_string(entry.path()) {
            Ok(s) => s,
            Err(_) => continue,
        };

        check_file_compat(entry.path(), &source, &mut findings);
    }

    findings
}

fn check_file_compat(file: &Path, source: &str, findings: &mut Vec<CompatFinding>) {
    let code: String = source.lines().map(code_only).collect::<Vec<_>>().join("\n");
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(code.match_indices('\n').map(|(i, _)| i + 1))
        .collect();

    let mut hits: Vec<(usize, usize)> = Vec::new();
    for (index, api) in DEPRECATED_APIS.iter().enumerate() {
        for at in find_uses(&code, api.api) {
            let line = line_starts.partition_point(|&start| start <= at);
            hits.push((line, index));
        }
    }
    hits.sort_unstable();
    hits.dedup();

    for (line, index) in hits {
        let api = &DEPRECATED_APIS[index];
        let severity = if api.removed_in.is_some() {
            Severity::Error
        } else {
            Severity::Warning
        };
        findings.push(CompatFinding {
            issue: Issue {
                rule: "flutter-upgrade-compat".to_string(),
                message: api.message.to_string(),
                severity,
                file: file.to_path_buf(),
                line,
                column: 1,
            },
            deprecated_in: api.deprecated_in.to_string(),
            removed_in: api.removed_in.map(|s| s.to_string()),
            migration: api.migration.to_string(),
        });
    }
}

/// Print upgrade compatibility report.
pub fn print_compat_report(findings: &[CompatFinding]) {
    println!();
    println!(
        "  {} Flutter Upgrade Compatibility Check",
        "falcon".bright_cyan().bold()
    );
    println!();

    if findings.is_empty() {
        println!(
            "  {} No deprecated API usage detected — ready for upgrade!",
            "✓".green().bold()
        );
        println!();
        return;
    }

    let removed: Vec<&CompatFinding> = findings.iter().filter(|f| f.removed_in.is_some()).collect();
    let deprecated: Vec<&CompatFinding> =
        findings.iter().filter(|f| f.removed_in.is_none()).collect();

    if !removed.is_empty() {
        println!(
            "  {} Removed APIs ({} usages) — will cause compile errors:",
            "●".bright_red().bold(),
            removed.len()
        );
        for f in removed.iter().take(15) {
            let rel = f
                .issue
                .file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("?");
            println!(
                "    {} {}:{} {}",
                "✗".red(),
                rel,
                f.issue.line,
                f.issue.message
            );
            println!(
                "      {} {} → {}",
                "→".green(),
                f.deprecated_in.dimmed(),
                f.migration.bright_white()
            );
        }
        if removed.len() > 15 {
            println!("    ... and {} more", removed.len() - 15);
        }
        println!();
    }

    if !deprecated.is_empty() {
        println!(
            "  {} Deprecated APIs ({} usages) — will warn but still compile:",
            "●".yellow(),
            deprecated.len()
        );
        for f in deprecated.iter().take(10) {
            let rel = f
                .issue
                .file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("?");
            println!(
                "    {} {}:{} {}",
                "⚠".yellow(),
                rel,
                f.issue.line,
                f.issue.message
            );
            println!("      {} {}", "→".green(), f.migration.bright_white());
        }
        if deprecated.len() > 10 {
            println!("    ... and {} more", deprecated.len() - 10);
        }
        println!();
    }

    println!(
        "  Total: {} issues ({} removed, {} deprecated)",
        findings.len(),
        removed.len(),
        deprecated.len()
    );
    println!();
}

#[cfg(test)]
mod code_match_tests {
    use super::*;
    use std::path::Path;

    fn findings(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        check_file_compat(Path::new("lib/a.dart"), src, &mut out);
        out.into_iter().map(|f| f.issue.message).collect()
    }

    #[test]
    fn words_inside_strings_and_comments_are_ignored() {
        let src = "Text('You have pushed the button this many times:'), // caption here\n";
        assert!(findings(src).is_empty(), "{:?}", findings(src));
    }

    #[test]
    fn deprecated_text_theme_members_are_found() {
        let found = findings("final s = Theme.of(context).textTheme.button;\n");
        assert_eq!(found, vec!["TextTheme.button → labelLarge".to_string()]);
    }

    #[test]
    fn identifiers_that_only_contain_a_name_are_ignored() {
        assert!(findings("final submitButton = button2; myButton(caption: x);\n").is_empty());
        assert_eq!(findings("ThemeData(accentColor: c)\n").len(), 1);
        assert_eq!(findings("child: FlatButton(onPressed: f)\n").len(), 1);
    }

    /// localsend's `dynamic_colors.dart` keeps the platform accent colour in
    /// a local named `accentColor`; that is not `ThemeData.accentColor`.
    #[test]
    fn local_accent_color_variable_is_not_the_removed_theme_property() {
        let src = "Future<void> load() async {\n  final accentColor = await DynamicColorPlugin.getAccentColor();\n  if (accentColor != null) {\n    ColorScheme.fromSeed(\n      seedColor: accentColor,\n    );\n  }\n}\n";
        assert!(findings(src).is_empty(), "{:?}", findings(src));
        let theme = "final t = ThemeData(\n  accentColor: Colors.red,\n);\nfinal c = Theme.of(context).accentColor;\n";
        let lines: Vec<usize> = {
            let mut out = Vec::new();
            check_file_compat(Path::new("lib/a.dart"), theme, &mut out);
            out.iter().map(|f| f.issue.line).collect()
        };
        assert_eq!(lines, vec![2, 4]);
    }
}

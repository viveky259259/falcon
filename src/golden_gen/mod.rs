use anyhow::Result;
use colored::Colorize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Represents the type of widget discovered in source code
#[derive(Debug, Clone, PartialEq)]
pub enum WidgetType {
    Stateless,
    Stateful,
    Consumer,
}

/// Represents a constructor parameter of a widget
#[derive(Debug, Clone)]
pub struct WidgetParam {
    pub name: String,
    pub type_name: String,
    pub is_required: bool,
    pub default_value: String,
    /// Named (inside `{...}`) rather than positional.
    pub is_named: bool,
}

/// Represents a discovered widget class
#[derive(Debug, Clone)]
pub struct DiscoveredWidget {
    pub name: String,
    pub file: PathBuf,
    pub widget_type: WidgetType,
    pub params: Vec<WidgetParam>,
}

/// Represents a generated test file
#[derive(Debug, Clone)]
pub struct GeneratedTest {
    pub widget_name: String,
    pub source_file: PathBuf,
    pub test_file: PathBuf,
    pub test_content: String,
    pub constructor_params: Vec<WidgetParam>,
}

/// Report of golden test generation
#[derive(Debug)]
pub struct GoldenGenReport {
    pub widgets_found: usize,
    pub widgets_already_tested: usize,
    pub files_generated: usize,
    pub generated: Vec<GeneratedTest>,
    pub skipped: Vec<String>,
}

/// Discovers all testable widgets in a Flutter project
///
/// Walks through all .dart files (excluding build/, .dart_tool/, test/, and generated files)
/// and finds StatelessWidget, StatefulWidget, and ConsumerWidget classes.
pub fn discover_widgets(path: &Path) -> Result<Vec<DiscoveredWidget>> {
    let mut widgets = Vec::new();

    let mut entries: Vec<_> = WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "dart"))
        .filter(|e| {
            let rel_path = e.path().strip_prefix(path).unwrap_or_else(|_| e.path());
            !is_excluded_source(rel_path)
        })
        .collect();
    entries.sort_by(|a, b| a.path().cmp(b.path()));

    for entry in entries {
        let file_path = entry.path();
        match fs::read_to_string(file_path) {
            Ok(content) => {
                if let Ok(mut file_widgets) = parse_widgets_from_file(&content, file_path) {
                    widgets.append(&mut file_widgets);
                }
            }
            Err(e) => {
                log::warn!("Failed to read {}: {}", file_path.display(), e);
            }
        }
    }

    Ok(widgets)
}

/// Generates golden test files for discovered widgets
pub fn generate_golden_tests(
    path: &Path,
    output_dir: &Path,
    dry_run: bool,
) -> Result<GoldenGenReport> {
    crate::paths::require_dir(path)?;
    let widgets = discover_widgets(path)?;
    let mut planned: HashSet<PathBuf> = HashSet::new();
    let mut report = GoldenGenReport {
        widgets_found: widgets.len(),
        widgets_already_tested: 0,
        files_generated: 0,
        generated: Vec::new(),
        skipped: Vec::new(),
    };

    for widget in widgets {
        let test_file_path = get_test_file_path(&widget, output_dir);
        // Two widgets whose names map to the same test file (Home and
        // HomeWidget): the later one must not pass as "already tested". A
        // widget claims the file only once it is tested or generated, so one
        // that is skipped does not block the other.
        if planned.contains(&test_file_path) {
            report.skipped.push(format!(
                "{} clashes with another widget's test file {}",
                widget.name,
                test_file_path.display()
            ));
            continue;
        }

        // Check if test already exists
        if test_file_path.exists() {
            planned.insert(test_file_path.clone());
            report.widgets_already_tested += 1;
            report
                .skipped
                .push(format!("Test already exists for {}", widget.name));
            continue;
        }

        if widget.name.starts_with('_') {
            report.skipped.push(format!(
                "{} is private to its library and cannot be imported by a test",
                widget.name
            ));
            continue;
        }
        if let Some(param) = widget.params.iter().find(|p| required_value(p).is_none()) {
            report.skipped.push(format!(
                "{}: no sample value for required parameter `{}` of type `{}`",
                widget.name,
                param.name,
                if param.type_name.is_empty() {
                    "unknown"
                } else {
                    &param.type_name
                }
            ));
            continue;
        }

        planned.insert(test_file_path.clone());
        let test_content = generate_test_content(&widget, path, &test_file_path)?;
        let generated_test = GeneratedTest {
            widget_name: widget.name.clone(),
            source_file: widget.file,
            test_file: test_file_path,
            test_content,
            constructor_params: widget.params,
        };

        if !dry_run {
            // Ensure test directory exists
            if let Some(parent) = generated_test.test_file.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&generated_test.test_file, &generated_test.test_content)?;
        }

        report.files_generated += 1;
        report.generated.push(generated_test);
    }

    Ok(report)
}

/// Prints the golden test generation report to stdout with colors
pub fn print_golden_report(report: &GoldenGenReport) {
    println!(
        "\n{}",
        "=== Golden Test Generation Report ===".bright_cyan().bold()
    );
    println!(
        "  {} widgets discovered",
        report.widgets_found.to_string().bright_green()
    );
    println!(
        "  {} widgets already tested",
        report.widgets_already_tested.to_string().bright_yellow()
    );
    println!(
        "  {} test files generated",
        report.files_generated.to_string().bright_green()
    );

    if !report.generated.is_empty() {
        println!("\n{}:", "Generated Tests".bright_cyan());
        for test in &report.generated {
            println!("  ✓ {} -> {}", test.widget_name, test.test_file.display());
        }
    }

    if !report.skipped.is_empty() {
        println!("\n{}:", "Skipped".bright_yellow());
        for skip in &report.skipped {
            println!("  ⊘ {}", skip);
        }
    }
}

/// Writes an HTML report of the golden test generation
pub fn write_golden_html_report(report: &GoldenGenReport, path: &Path) -> Result<()> {
    let html = format!(
        r#"<!DOCTYPE html>
<html>
<head>
    <title>Golden Test Generation Report</title>
    <style>
        body {{ font-family: Arial, sans-serif; margin: 20px; background: #f5f5f5; }}
        .container {{ max-width: 900px; margin: 0 auto; background: white; padding: 20px; border-radius: 8px; }}
        h1 {{ color: #333; border-bottom: 2px solid #0066cc; padding-bottom: 10px; }}
        .stats {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 15px; margin: 20px 0; }}
        .stat {{ background: #f0f0f0; padding: 15px; border-left: 4px solid #0066cc; border-radius: 4px; }}
        .stat-value {{ font-size: 24px; font-weight: bold; color: #0066cc; }}
        .stat-label {{ font-size: 14px; color: #666; margin-top: 5px; }}
        .generated, .skipped {{ margin: 20px 0; }}
        table {{ width: 100%; border-collapse: collapse; margin: 10px 0; }}
        th {{ background: #0066cc; color: white; padding: 10px; text-align: left; }}
        td {{ padding: 10px; border-bottom: 1px solid #eee; }}
        tr:hover {{ background: #f9f9f9; }}
        .status-generated {{ color: #28a745; font-weight: bold; }}
        .status-skipped {{ color: #ffc107; font-weight: bold; }}
    </style>
</head>
<body>
    <div class="container">
        <h1>Golden Test Generation Report</h1>

        <div class="stats">
            <div class="stat">
                <div class="stat-value">{}</div>
                <div class="stat-label">Widgets Discovered</div>
            </div>
            <div class="stat">
                <div class="stat-value">{}</div>
                <div class="stat-label">Already Tested</div>
            </div>
            <div class="stat">
                <div class="stat-value">{}</div>
                <div class="stat-label">Tests Generated</div>
            </div>
        </div>

        <div class="generated">
            <h2>Generated Tests</h2>
            <table>
                <thead>
                    <tr>
                        <th>Widget Name</th>
                        <th>Source File</th>
                        <th>Test File</th>
                        <th>Parameters</th>
                    </tr>
                </thead>
                <tbody>
                    {}
                </tbody>
            </table>
        </div>

        <div class="skipped">
            <h2>Skipped</h2>
            <table>
                <thead>
                    <tr>
                        <th>Reason</th>
                    </tr>
                </thead>
                <tbody>
                    {}
                </tbody>
            </table>
        </div>
    </div>
</body>
</html>"#,
        report.widgets_found,
        report.widgets_already_tested,
        report.files_generated,
        report
            .generated
            .iter()
            .map(|test| {
                let params = test
                    .constructor_params
                    .iter()
                    .map(|p| format!("{}: {}", p.name, p.type_name))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    test.widget_name,
                    test.source_file.display(),
                    test.test_file.display(),
                    params
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        report
            .skipped
            .iter()
            .map(|skip| format!("<tr><td>{}</td></tr>", skip))
            .collect::<Vec<_>>()
            .join("\n")
    );

    fs::write(path, html)?;
    Ok(())
}

// Private helper functions

fn parse_widgets_from_file(content: &str, file_path: &Path) -> Result<Vec<DiscoveredWidget>> {
    let mut widgets = Vec::new();
    let lines: Vec<&str> = content.lines().collect();

    for (idx, line) in lines.iter().enumerate() {
        if let Some(widget_type) = detect_widget_type(line) {
            if let Some(class_name) = extract_class_name(line) {
                let mut params = extract_constructor_params(&lines, idx)?;
                for param in params.iter_mut().filter(|p| p.type_name.is_empty()) {
                    if let Some(t) = field_type(&lines, idx, &param.name) {
                        param.default_value = infer_default_value(&t);
                        param.type_name = t;
                    }
                }
                widgets.push(DiscoveredWidget {
                    name: class_name,
                    file: file_path.to_path_buf(),
                    widget_type,
                    params,
                });
            }
        }
    }

    Ok(widgets)
}

fn detect_widget_type(line: &str) -> Option<WidgetType> {
    if line.contains("extends StatelessWidget") {
        Some(WidgetType::Stateless)
    } else if line.contains("extends StatefulWidget") {
        Some(WidgetType::Stateful)
    } else if line.contains("extends ConsumerWidget") {
        Some(WidgetType::Consumer)
    } else {
        None
    }
}

fn extract_class_name(line: &str) -> Option<String> {
    // Match: class ClassName extends WidgetType
    let line_trimmed = line.trim();
    if !line_trimmed.starts_with("class ") {
        return None;
    }

    let after_class = &line_trimmed[6..];
    if let Some(space_idx) = after_class.find(' ') {
        return Some(after_class[..space_idx].to_string());
    }

    None
}

fn extract_constructor_params(lines: &[&str], class_line_idx: usize) -> Result<Vec<WidgetParam>> {
    let params = Vec::new();

    // Find constructor: look for class_name({
    for idx in class_line_idx..lines.len() {
        let line = lines[idx];

        // Look for constructor
        if (line.contains("const ") || idx == class_line_idx) && line.find('(').is_some() {
            // Collect full parameter list
            let mut param_content = String::new();
            let mut brace_count = 0;
            let mut in_params = false;

            for check_line in lines.iter().skip(idx) {
                for ch in check_line.chars() {
                    match ch {
                        '(' => {
                            in_params = true;
                            brace_count += 1;
                        }
                        ')' => {
                            brace_count -= 1;
                            if brace_count == 0 && in_params {
                                return Ok(parse_params(&param_content));
                            }
                        }
                        _ if in_params && brace_count > 0 => {
                            param_content.push(ch);
                        }
                        _ => {}
                    }
                }
                if brace_count == 0 && in_params {
                    break;
                }
            }
        }
    }

    Ok(params)
}

fn parse_params(param_str: &str) -> Vec<WidgetParam> {
    let mut params = Vec::new();

    // Split by comma, but respect nested braces
    let mut current_param = String::new();
    let mut brace_depth = 0;
    // `None` before any `{...}` / `[...]` group: positional parameters.
    let mut group: Option<char> = None;
    let push = |text: &str, group: Option<char>, params: &mut Vec<WidgetParam>| {
        if let Some(mut param) = parse_single_param(text) {
            param.is_named = group == Some('{');
            // Positional parameters outside `[...]` must always be passed.
            if group.is_none() {
                param.is_required = true;
            }
            params.push(param);
        }
    };

    for ch in param_str.chars() {
        match ch {
            // The `{...}` / `[...]` around named or optional parameters is a
            // group, not nesting: split on the commas inside it.
            '{' | '[' if brace_depth == 0 && current_param.trim().is_empty() => {
                group = Some(ch);
            }
            '}' | ']' if brace_depth == 0 => {}
            '{' | '<' => {
                brace_depth += 1;
                current_param.push(ch);
            }
            '}' | '>' => {
                brace_depth -= 1;
                current_param.push(ch);
            }
            ',' if brace_depth == 0 => {
                if !current_param.trim().is_empty() {
                    push(current_param.trim(), group, &mut params);
                }
                current_param.clear();
            }
            _ => current_param.push(ch),
        }
    }

    if !current_param.trim().is_empty() {
        push(current_param.trim(), group, &mut params);
    }

    params
}

fn parse_single_param(param_str: &str) -> Option<WidgetParam> {
    let trimmed = param_str.trim();
    if trimmed.is_empty() {
        return None;
    }

    let is_required = trimmed.starts_with("required ");
    let param_str = if is_required {
        trimmed[9..].trim()
    } else {
        trimmed
    };

    // Parse: type name [= default]
    let parts: Vec<&str> = param_str.split('=').collect();
    let type_and_name = parts[0].trim();

    let (type_name, name) = {
        let tokens: Vec<&str> = type_and_name.split_whitespace().collect();
        match tokens.as_slice() {
            // `this.title`: the type comes from the field (filled in later).
            [single] if single.starts_with("this.") => {
                (String::new(), single["this.".len()..].to_string())
            }
            // `super.key` and friends are forwarded and always optional here.
            [single] if single.starts_with("super.") && !is_required => return None,
            [single] if single.starts_with("super.") => {
                (String::new(), single["super.".len()..].to_string())
            }
            [first, .., last] => (first.to_string(), last.to_string()),
            _ => return None,
        }
    };

    let default_value = if parts.len() > 1 {
        parts[1].trim().to_string()
    } else {
        infer_default_value(&type_name)
    };

    Some(WidgetParam {
        is_named: true,
        name,
        type_name,
        is_required,
        default_value,
    })
}

fn infer_default_value(type_name: &str) -> String {
    match type_name {
        "String" => "'Test String'".to_string(),
        "int" => "0".to_string(),
        "double" => "0.0".to_string(),
        "bool" => "false".to_string(),
        "Widget" => "const SizedBox()".to_string(),
        t if t.starts_with("List<") => "const []".to_string(),
        t if t.ends_with("?") => "null".to_string(),
        t if t.contains("Callback") || t.contains("Function") => "() {}".to_string(),
        t if t.contains("Color") => "Colors.black".to_string(),
        t if t.contains("TextStyle") => "const TextStyle()".to_string(),
        t if t.contains("EdgeInsets") => "EdgeInsets.zero".to_string(),
        _ => "null".to_string(),
    }
}

/// Type of the field `name` declared in the class starting at `class_idx`
/// (`final String title;`), used for `this.title` constructor parameters.
fn field_type(lines: &[&str], class_idx: usize, name: &str) -> Option<String> {
    for line in lines.iter().skip(class_idx + 1) {
        let trimmed = line.trim();
        if trimmed.starts_with("class ") {
            break;
        }
        let Some(decl) = trimmed.strip_suffix(';') else {
            continue;
        };
        let tokens: Vec<&str> = decl.split_whitespace().collect();
        if tokens.len() < 2 || tokens[tokens.len() - 1] != name || decl.contains('=') {
            continue;
        }
        let type_tokens: Vec<&str> = tokens[..tokens.len() - 1]
            .iter()
            .copied()
            .filter(|t| !matches!(*t, "final" | "late" | "static" | "const"))
            .collect();
        if !type_tokens.is_empty() {
            return Some(type_tokens.join(" "));
        }
    }
    None
}

/// A value a generated test can pass for a required parameter, or `None` when
/// any guess would not compile (an unknown non-nullable type).
fn required_value(param: &WidgetParam) -> Option<String> {
    if !param.is_required {
        return Some(String::new());
    }
    let t = param.type_name.as_str();
    if t.is_empty() {
        return None;
    }
    if t.ends_with('?') {
        return Some("null".to_string());
    }
    if matches!(t, "VoidCallback" | "GestureTapCallback" | "void Function()") {
        return Some("() {}".to_string());
    }
    if t.starts_with("ValueChanged<") || t.starts_with("ValueSetter<") {
        return Some("(_) {}".to_string());
    }
    if t.contains("Callback") || t.contains("Function") {
        return None;
    }
    let value = infer_default_value(t);
    (value != "null").then_some(value)
}

/// `name` from the project's pubspec.yaml, falling back to the directory name.
fn package_name(project_path: &Path) -> String {
    let from_pubspec = fs::read_to_string(project_path.join("pubspec.yaml"))
        .ok()
        .and_then(|content| {
            content.lines().find_map(|line| {
                line.strip_prefix("name:")
                    .map(|rest| rest.trim().trim_matches(['"', '\'']).to_string())
            })
        })
        .filter(|name| !name.is_empty());
    from_pubspec.unwrap_or_else(|| {
        project_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("my_app")
            .to_string()
    })
}

/// Import URI for `source` as seen from `test_file`: a `package:` URI for
/// files under `lib/`, otherwise a relative path.
fn import_uri(project_path: &Path, source: &Path, test_file: &Path) -> String {
    let rel = source.strip_prefix(project_path).unwrap_or(source);
    let rel_str = crate::paths::slash(rel);
    if let Some(in_lib) = rel_str.strip_prefix("lib/") {
        return format!("package:{}/{}", package_name(project_path), in_lib);
    }
    let test_dir = test_file
        .parent()
        .and_then(|d| d.strip_prefix(project_path).ok())
        .map(|d| d.components().count())
        .unwrap_or(0);
    format!("{}{}", "../".repeat(test_dir), rel_str)
}

/// Directories and generated files golden tests are never made for. Matches
/// whole directory names, so `lib/latest/` is not mistaken for `test/`.
fn is_excluded_source(rel_path: &Path) -> bool {
    const SKIP_DIRS: [&str; 7] = [
        "build",
        ".dart_tool",
        ".git",
        "test",
        "integration_test",
        "test_driver",
        "generated",
    ];
    let name = rel_path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    rel_path
        .parent()
        .into_iter()
        .flat_map(|p| p.components())
        .any(|c| SKIP_DIRS.contains(&c.as_os_str().to_string_lossy().as_ref()))
        || name.ends_with(".g.dart")
        || name.ends_with(".freezed.dart")
}

fn get_test_file_path(widget: &DiscoveredWidget, output_dir: &Path) -> PathBuf {
    let test_file_name = format!(
        "{}_test.dart",
        widget.name.to_lowercase().replace("widget", "")
    );
    output_dir.join(test_file_name)
}

fn generate_test_content(
    widget: &DiscoveredWidget,
    project_path: &Path,
    test_file: &Path,
) -> Result<String> {
    let import = import_uri(project_path, &widget.file, test_file);
    let args = widget
        .params
        .iter()
        .filter(|p| p.is_required)
        .filter_map(|p| {
            required_value(p).map(|v| {
                if p.is_named {
                    format!("{}: {}", p.name, v)
                } else {
                    v
                }
            })
        })
        .collect::<Vec<_>>();
    let ctor_args = if args.is_empty() {
        String::new()
    } else {
        format!("\n          {},\n        ", args.join(",\n          "))
    };

    let name = &widget.name;
    let lower = widget.name.to_lowercase();
    Ok(format!(
        r#"import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import '{import}';

void main() {{
  testWidgets('{name} renders correctly', (tester) async {{
    await tester.pumpWidget(
      MaterialApp(
        home: {name}({ctor_args}),
      ),
    );

    expect(find.byType({name}), findsOneWidget);

    await expectLater(
      find.byType({name}),
      matchesGoldenFile('goldens/{lower}.png'),
    );
  }});
}}
"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_detect_widget_type_stateless() {
        let line = "class MyWidget extends StatelessWidget {";
        assert_eq!(detect_widget_type(line), Some(WidgetType::Stateless));
    }

    #[test]
    fn test_detect_widget_type_stateful() {
        let line = "class MyWidget extends StatefulWidget {";
        assert_eq!(detect_widget_type(line), Some(WidgetType::Stateful));
    }

    #[test]
    fn test_detect_widget_type_consumer() {
        let line = "class MyWidget extends ConsumerWidget {";
        assert_eq!(detect_widget_type(line), Some(WidgetType::Consumer));
    }

    #[test]
    fn test_detect_widget_type_none() {
        let line = "class MyClass {";
        assert_eq!(detect_widget_type(line), None);
    }

    #[test]
    fn test_extract_class_name() {
        let line = "class MyTestWidget extends StatelessWidget {";
        assert_eq!(extract_class_name(line), Some("MyTestWidget".to_string()));
    }

    #[test]
    fn test_infer_default_value_string() {
        assert_eq!(infer_default_value("String"), "'Test String'");
    }

    #[test]
    fn test_infer_default_value_int() {
        assert_eq!(infer_default_value("int"), "0");
    }

    #[test]
    fn test_infer_default_value_bool() {
        assert_eq!(infer_default_value("bool"), "false");
    }

    #[test]
    fn test_infer_default_value_widget() {
        assert_eq!(infer_default_value("Widget"), "const SizedBox()");
    }

    #[test]
    fn test_infer_default_value_list() {
        assert_eq!(infer_default_value("List<String>"), "const []");
    }

    #[test]
    fn test_parse_single_param_simple() {
        let param = "String name";
        let result = parse_single_param(param);
        assert!(result.is_some());
        let p = result.unwrap();
        assert_eq!(p.name, "name");
        assert_eq!(p.type_name, "String");
        assert!(!p.is_required);
    }

    #[test]
    fn test_parse_single_param_required() {
        let param = "required String name";
        let result = parse_single_param(param);
        assert!(result.is_some());
        let p = result.unwrap();
        assert_eq!(p.name, "name");
        assert_eq!(p.type_name, "String");
        assert!(p.is_required);
    }

    #[test]
    fn test_parse_params_multiple() {
        let params = "String name, int age, bool active";
        let result = parse_params(params);
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].name, "name");
        assert_eq!(result[1].name, "age");
        assert_eq!(result[2].name, "active");
    }

    #[test]
    fn positional_params_are_required_and_passed_by_position() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("pubspec.yaml"), "name: pkg\n").unwrap();
        fs::create_dir_all(dir.path().join("lib")).unwrap();
        fs::write(
            dir.path().join("lib/counter.dart"),
            "class Counter extends StatefulWidget {\n  const Counter(this.start, {super.key, this.step = 1});\n  final int start;\n  final int step;\n}\n",
        )
        .unwrap();
        let report = generate_golden_tests(dir.path(), &dir.path().join("out"), true).unwrap();
        let content = &report.generated[0].test_content;
        assert!(
            content.contains("Counter(\n          0,\n        )"),
            "{content}"
        );
        assert!(!content.contains("step"), "{content}");
    }

    #[test]
    fn widgets_mapping_to_one_test_file_are_reported_as_a_clash() {
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join("lib")).unwrap();
        fs::write(
            dir.path().join("lib/a.dart"),
            "class HomeWidget extends StatelessWidget {\n  const HomeWidget({super.key});\n}\nclass Home extends StatelessWidget {\n  const Home({super.key});\n}\n",
        )
        .unwrap();
        let report = generate_golden_tests(dir.path(), &dir.path().join("out"), true).unwrap();
        assert_eq!(report.files_generated, 1);
        assert_eq!(report.widgets_already_tested, 0);
        assert!(report.skipped.iter().any(|s| s.contains("clashes")));
    }

    #[test]
    fn skipped_widget_does_not_block_its_test_file() {
        // HomeWidget is skipped (no sample value), so Home still gets home_test.dart.
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join("lib")).unwrap();
        fs::write(
            dir.path().join("lib/a.dart"),
            "class HomeWidget extends StatelessWidget {\n  const HomeWidget({super.key, required this.onPick});\n  final void Function(int, String) onPick;\n}\nclass Home extends StatelessWidget {\n  const Home({super.key});\n}\n",
        )
        .unwrap();
        let report = generate_golden_tests(dir.path(), &dir.path().join("out"), true).unwrap();
        assert_eq!(report.files_generated, 1, "{:?}", report.skipped);
        assert_eq!(report.generated[0].widget_name, "Home");
        assert!(report.skipped.iter().all(|s| !s.contains("clashes")));
    }

    #[test]
    fn exclusions_match_whole_directory_names() {
        assert!(!is_excluded_source(Path::new("lib/latest/news.dart")));
        assert!(!is_excluded_source(Path::new("lib/contest/entry.dart")));
        assert!(is_excluded_source(Path::new("test/widget_test.dart")));
        assert!(is_excluded_source(Path::new("lib/models/user.g.dart")));
        assert!(is_excluded_source(Path::new("integration_test/app.dart")));
    }

    #[test]
    fn generate_rejects_missing_project() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("missing");
        let err = generate_golden_tests(&missing, &missing.join("out"), true).unwrap_err();
        assert!(err.to_string().contains("does not exist"));
    }

    #[test]
    fn test_parse_params_named_group() {
        let result = parse_params("{super.key, required this.label, int count = 0}");
        let names: Vec<_> = result.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["label", "count"]);
        assert!(result[0].is_required);
        assert!(
            result[0].type_name.is_empty(),
            "filled from the field later"
        );
    }

    #[test]
    fn test_golden_gen_report_creation() {
        let report = GoldenGenReport {
            widgets_found: 5,
            widgets_already_tested: 1,
            files_generated: 4,
            generated: vec![],
            skipped: vec!["TestWidget".to_string()],
        };

        assert_eq!(report.widgets_found, 5);
        assert_eq!(report.widgets_already_tested, 1);
        assert_eq!(report.files_generated, 4);
        assert_eq!(report.skipped.len(), 1);
    }

    #[test]
    fn test_write_golden_html_report() {
        let temp_dir = TempDir::new().unwrap();
        let report_path = temp_dir.path().join("report.html");

        let report = GoldenGenReport {
            widgets_found: 3,
            widgets_already_tested: 0,
            files_generated: 3,
            generated: vec![GeneratedTest {
                widget_name: "TestWidget".to_string(),
                source_file: PathBuf::from("lib/widgets/test_widget.dart"),
                test_file: PathBuf::from("test/widgets/test_widget_test.dart"),
                test_content: "// test".to_string(),
                constructor_params: vec![],
            }],
            skipped: vec![],
        };

        let result = write_golden_html_report(&report, &report_path);
        assert!(result.is_ok());
        assert!(report_path.exists());

        let content = fs::read_to_string(&report_path).unwrap();
        assert!(content.contains("Golden Test Generation Report"));
        assert!(content.contains("TestWidget"));
    }
}

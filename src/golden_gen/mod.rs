use anyhow::Result;
use colored::Colorize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

mod parse;
mod report;

use parse::*;
pub use report::{print_golden_report, write_golden_html_report};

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
mod tests;

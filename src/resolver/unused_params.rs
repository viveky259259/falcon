use crate::config::Severity;
use crate::parser::DartParser;
use crate::reporters::Issue;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Detect unused method/function parameters across the project.
pub fn detect_unused_params(root: &Path, exclude: &[glob::Pattern]) -> Vec<Issue> {
    let mut issues = Vec::new();

    let dart_files: Vec<PathBuf> = WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "dart"))
        .filter(|e| {
            let rel = e.path().strip_prefix(root).unwrap_or(e.path());
            !exclude.iter().any(|p| p.matches_path(rel))
        })
        .map(|e| e.path().to_path_buf())
        .collect();

    for file in &dart_files {
        let source = match std::fs::read_to_string(file) {
            Ok(s) => s,
            Err(_) => continue,
        };

        let mut parser = match DartParser::new() {
            Ok(p) => p,
            Err(_) => continue,
        };
        let tree = match parser.parse(&source) {
            Some(t) => t,
            None => continue,
        };

        let root_node = tree.root_node();
        find_unused_params_in_node(root_node, &source, file, &mut issues);
    }

    issues
}

fn find_unused_params_in_node(
    node: tree_sitter::Node,
    source: &str,
    file: &Path,
    issues: &mut Vec<Issue>,
) {
    let mut cursor = node.walk();

    for child in node.children(&mut cursor) {
        let kind = child.kind();
        // A method's function_signature is checked through its enclosing
        // method_signature, whose sibling is the body.
        let nested_in_method = kind == "function_signature" && node.kind() == "method_signature";
        if (kind == "function_signature" && !nested_in_method) || kind == "method_signature" {
            check_function_params(child, source, file, issues);
        }
        find_unused_params_in_node(child, source, file, issues);
    }
}

fn check_function_params(
    sig_node: tree_sitter::Node,
    source: &str,
    file: &Path,
    issues: &mut Vec<Issue>,
) {
    let func_name = crate::parser::dart_ast::get_declaration_name(sig_node, source)
        .unwrap_or("")
        .to_string();

    let skip_names: HashSet<&str> = [
        "main",
        "build",
        "createState",
        "initState",
        "dispose",
        "didChangeDependencies",
        "didUpdateWidget",
        "deactivate",
        "reassemble",
        "toString",
        "hashCode",
        "noSuchMethod",
    ]
    .into_iter()
    .collect();

    if skip_names.contains(func_name.as_str()) {
        return;
    }

    if func_name.starts_with('_') {
        return;
    }

    let params = collect_param_names(sig_node, source);
    if params.is_empty() {
        return;
    }

    // An override cannot drop parameters its supertype declares.
    if is_override(sig_node, source) {
        return;
    }

    // Abstract and external members have no body to search.
    let Some(body) = function_body_text(sig_node, source) else {
        return;
    };

    for (param_name, param_line) in &params {
        if param_name.starts_with('_') {
            continue;
        }
        if !mentions_identifier(body, param_name) {
            issues.push(Issue {
                rule: "unused-method-parameter".to_string(),
                message: format!(
                    "Parameter '{}' in function '{}' is not used.",
                    param_name, func_name
                ),
                severity: Severity::Info,
                file: file.to_path_buf(),
                line: *param_line,
                column: 1,
            });
        }
    }
}

fn collect_param_names(sig_node: tree_sitter::Node, source: &str) -> Vec<(String, usize)> {
    let mut params = Vec::new();
    collect_params_recursive(sig_node, source, &mut params);
    params
}

fn collect_params_recursive(
    node: tree_sitter::Node,
    source: &str,
    params: &mut Vec<(String, usize)>,
) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let kind = child.kind();

        if kind == "formal_parameter"
            || kind == "simple_formal_parameter"
            || kind == "default_formal_parameter"
            || kind == "field_formal_parameter"
        {
            let mut inner = child.walk();
            let mut last_ident = None;
            for inner_child in child.children(&mut inner) {
                if inner_child.kind() == "identifier" {
                    last_ident = Some((
                        inner_child
                            .utf8_text(source.as_bytes())
                            .unwrap_or("")
                            .to_string(),
                        inner_child.start_position().row + 1,
                    ));
                }
            }
            if let Some(param) = last_ident {
                if !param.0.is_empty() {
                    params.push(param);
                }
            }
        } else {
            collect_params_recursive(child, source, params);
        }
    }
}

/// Source text of the `function_body` that follows a signature, if any.
fn function_body_text<'a>(sig_node: tree_sitter::Node, source: &'a str) -> Option<&'a str> {
    let body = sig_node.next_named_sibling()?;
    if body.kind() != "function_body" {
        return None;
    }
    source.get(body.byte_range())
}

/// True when the member carries an `@override` annotation.
fn is_override(sig_node: tree_sitter::Node, source: &str) -> bool {
    let mut prev = sig_node.prev_named_sibling();
    while let Some(node) = prev {
        if node.kind() == "annotation" && source.get(node.byte_range()) == Some("@override") {
            return true;
        }
        prev = node.prev_named_sibling();
    }
    false
}

/// Whole-word search, so parameter `a` is not "used" by every `a` letter in
/// the body. `$` counts as a boundary so `'$name'` interpolation matches.
fn mentions_identifier(body: &str, name: &str) -> bool {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    body.match_indices(name).any(|(i, _)| {
        let before = body[..i].chars().next_back();
        let after = body[i + name.len()..].chars().next();
        !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unused(src: &str) -> Vec<String> {
        let mut parser = DartParser::new().unwrap();
        let tree = parser.parse(src).unwrap();
        let mut issues = Vec::new();
        find_unused_params_in_node(tree.root_node(), src, Path::new("a.dart"), &mut issues);
        issues.into_iter().map(|i| i.message).collect()
    }

    #[test]
    fn searches_only_the_function_body_by_whole_word() {
        // Regression: the "body" ran to the end of the file and was matched
        // by substring, so `c` and `d` counted as used by later code.
        let found = unused(
            "void f(int a, {int c = 0}) {\n  print(a);\n}\n\
             void g(int b, [int? d]) {\n  print(b);\n}\n\
             void later() { var c = 1; var d = 2; print('$c$d'); }\n",
        );
        assert!(
            found.iter().any(|m| m.contains("'c' in function 'f'")),
            "{found:?}"
        );
        assert!(
            found.iter().any(|m| m.contains("'d' in function 'g'")),
            "{found:?}"
        );
        assert!(
            !found.iter().any(|m| m.contains("'a'") || m.contains("'b'")),
            "{found:?}"
        );
    }

    #[test]
    fn interpolation_counts_as_use_and_return_type_is_not_the_name() {
        let found = unused("dynamic h(String s, int n) => '$s';\n");
        assert_eq!(
            found,
            vec!["Parameter 'n' in function 'h' is not used.".to_string()]
        );
    }

    #[test]
    fn overrides_and_abstract_members_are_skipped() {
        let found = unused(
            "abstract class A {\n  void abs(int x);\n}\n\
             class B extends A {\n  @override\n  void abs(int x) {}\n}\n",
        );
        assert!(found.is_empty(), "{found:?}");
    }
}

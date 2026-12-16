use crate::config::Severity;
use crate::parser::node_start_line;
use crate::reporters::Issue;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

pub struct PreferSpecificCatchType;

impl Rule for PreferSpecificCatchType {
    fn name(&self) -> &'static str {
        "prefer-specific-catch-type"
    }

    fn description(&self) -> &'static str {
        "Prefer specific exception types in catch clauses instead of catching all exceptions."
    }

    fn default_severity(&self) -> Severity {
        Severity::Warning
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();
        find_generic_catches(root, source, file, &mut issues);
        issues
    }
}

fn find_generic_catches(node: Node, source: &str, file: &Path, issues: &mut Vec<Issue>) {
    if node.kind() == "try_statement" {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.kind() == "catch_clause" && !has_on_type(child, source) {
                issues.push(Issue {
                    rule: "prefer-specific-catch-type".to_string(),
                    message: "Generic `catch (e)` — prefer `on SpecificException catch (e)` for targeted error handling.".to_string(),
                    severity: Severity::Warning,
                    file: file.to_path_buf(),
                    line: node_start_line(child),
                    column: child.start_position().column + 1,
                });
            }
        }
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        find_generic_catches(child, source, file, issues);
    }
}

/// Whether a `catch_clause` is preceded by `on Type`. The grammar puts the
/// `on` keyword and the type as siblings of the clause inside
/// `try_statement`, between the previous block and the clause.
fn has_on_type(catch_clause: Node, source: &str) -> bool {
    let mut prev = catch_clause.prev_sibling();
    while let Some(node) = prev {
        match node.kind() {
            "on" => return true,
            "block" | "try" | "catch_clause" | "finally_clause" => return false,
            _ if &source[node.byte_range()] == "on" => return true,
            _ => {}
        }
        prev = node.prev_sibling();
    }
    false
}

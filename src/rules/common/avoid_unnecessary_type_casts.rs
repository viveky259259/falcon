use crate::config::Severity;
use crate::parser::{node_start_line, walk_tree};
use crate::reporters::Issue;
use crate::rules::common::avoid_unnecessary_type_assertions::target_type;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

/// Warns about unnecessary type casts (e.g. `x as Object`, `x as dynamic`).
pub struct AvoidUnnecessaryTypeCasts;

impl Rule for AvoidUnnecessaryTypeCasts {
    fn name(&self) -> &'static str {
        "avoid-unnecessary-type-casts"
    }

    fn description(&self) -> &'static str {
        "Avoid unnecessary type casts that have no effect."
    }

    fn default_severity(&self) -> Severity {
        Severity::Warning
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();

        walk_tree(root, &mut |node| {
            if node.kind() != "type_cast" {
                return;
            }
            if !matches!(target_type(node, source, "as"), "Object" | "Object?") {
                return;
            }
            let expr = node.parent().unwrap_or(node);
            issues.push(Issue {
                rule: self.name().to_string(),
                message: "Unnecessary cast to Object.".to_string(),
                severity: self.default_severity(),
                file: file.to_path_buf(),
                line: node_start_line(expr),
                column: expr.start_position().column + 1,
            });
        });

        issues
    }
}

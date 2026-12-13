use crate::config::Severity;
use crate::parser::{dart_ast, node_start_line, walk_tree};
use crate::reporters::Issue;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

pub struct AvoidExpandedAsSpacer;

impl Rule for AvoidExpandedAsSpacer {
    fn name(&self) -> &'static str {
        "avoid-expanded-as-spacer"
    }

    fn description(&self) -> &'static str {
        "Use Spacer widget instead of Expanded with an empty Container/SizedBox."
    }

    fn default_severity(&self) -> Severity {
        Severity::Info
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();

        walk_tree(root, &mut |node| {
            if node.kind() != "identifier" || &source[node.byte_range()] != "Expanded" {
                return;
            }
            let Some(args) = dart_ast::call_arguments(node) else {
                return;
            };
            let named = dart_ast::named_arguments(args, source);
            // Only `flex:` and `child:` may be present (`Spacer` takes `flex`).
            if named.len() != dart_ast::argument_count(args)
                || named.iter().any(|(l, _)| !matches!(*l, "child" | "flex"))
            {
                return;
            }
            let Some((_, child)) = named.iter().find(|(l, _)| *l == "child") else {
                return;
            };
            let label_end = child
                .named_child(0)
                .map_or(child.start_byte(), |l| l.end_byte());
            if !is_empty_box(&source[label_end..child.end_byte()]) {
                return;
            }
            issues.push(Issue {
                rule: self.name().to_string(),
                message: "Use 'Spacer()' instead of 'Expanded' with an empty child.".to_string(),
                severity: self.default_severity(),
                file: file.to_path_buf(),
                line: node_start_line(node),
                column: node.start_position().column + 1,
            });
        });

        issues
    }
}

/// `SizedBox()`, `const Container()`, `SizedBox.shrink()` and the like: a box
/// with no arguments, which only takes up the space `Expanded` gives it.
fn is_empty_box(value: &str) -> bool {
    let compact: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    let compact = compact.strip_prefix("const").unwrap_or(&compact);
    matches!(compact, "SizedBox()" | "Container()" | "SizedBox.shrink()")
}

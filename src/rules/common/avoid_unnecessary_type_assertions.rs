use crate::config::Severity;
use crate::parser::{node_start_line, walk_tree};
use crate::reporters::Issue;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

/// Warns about unnecessary type assertions like `x is String` when x is already typed as String,
/// or `x is Object` / `x is dynamic` which are always true.
pub struct AvoidUnnecessaryTypeAssertions;

impl Rule for AvoidUnnecessaryTypeAssertions {
    fn name(&self) -> &'static str {
        "avoid-unnecessary-type-assertions"
    }

    fn description(&self) -> &'static str {
        "Avoid unnecessary type assertions that are always true or always false."
    }

    fn default_severity(&self) -> Severity {
        Severity::Warning
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();

        walk_tree(root, &mut |node| {
            let message = match node.kind() {
                "type_test" => {
                    let target = target_type(node, source, "is_operator");
                    if !matches!(target, "Object" | "Object?" | "dynamic") {
                        return;
                    }
                    "Unnecessary type check. Every non-null value is an Object."
                }
                "type_cast" => {
                    if target_type(node, source, "as") != "dynamic"
                        || is_dynamic_member_access(node)
                    {
                        return;
                    }
                    "Unnecessary cast to dynamic."
                }
                _ => return,
            };
            let expr = node.parent().unwrap_or(node);
            issues.push(Issue {
                rule: self.name().to_string(),
                message: message.to_string(),
                severity: self.default_severity(),
                file: file.to_path_buf(),
                line: node_start_line(expr),
                column: expr.start_position().column + 1,
            });
        });

        issues
    }
}

/// The type text of a `type_test` (`is T`) or `type_cast` (`as T`) node,
/// i.e. everything after its leading operator child.
pub(crate) fn target_type<'a>(node: Node, source: &'a str, operator_kind: &str) -> &'a str {
    let mut cursor = node.walk();
    let start = node
        .children(&mut cursor)
        .find(|c| c.kind() == operator_kind)
        .map_or(node.start_byte(), |op| op.end_byte());
    source[start..node.end_byte()].trim()
}

/// `(x as dynamic).member`: the cast is there to make a dynamic call, which
/// is deliberate rather than unnecessary.
fn is_dynamic_member_access(type_cast: Node) -> bool {
    type_cast
        .parent()
        .and_then(|cast| cast.parent())
        .filter(|p| p.kind() == "parenthesized_expression")
        .and_then(|p| p.next_named_sibling())
        .is_some_and(|next| next.kind() == "selector")
}

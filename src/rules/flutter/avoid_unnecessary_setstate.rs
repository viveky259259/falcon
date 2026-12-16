use crate::config::Severity;
use crate::parser::dart_ast;
use crate::parser::{find_descendants_by_kind, node_start_line};
use crate::reporters::Issue;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

pub struct AvoidUnnecessarySetState;

impl Rule for AvoidUnnecessarySetState {
    fn name(&self) -> &'static str {
        "avoid-unnecessary-setstate"
    }

    fn description(&self) -> &'static str {
        "Avoid calling setState in initState, didChangeDependencies, or dispose."
    }

    fn default_severity(&self) -> Severity {
        Severity::Warning
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();

        for sig in find_descendants_by_kind(root, "function_signature") {
            let Some(name) = sig
                .child_by_field_name("name")
                .or_else(|| first_identifier(sig))
                .map(|n| &source[n.byte_range()])
            else {
                continue;
            };
            if !matches!(
                name,
                "initState" | "didChangeDependencies" | "dispose" | "deactivate"
            ) {
                continue;
            }
            let Some(body) = dart_ast::get_signature_body(sig) else {
                continue;
            };
            let mut calls = Vec::new();
            direct_set_state_calls(body, source, &mut calls);
            for call in calls {
                issues.push(Issue {
                    rule: self.name().to_string(),
                    message: format!(
                        "Avoid calling 'setState' in '{}'. This may cause unexpected rebuilds.",
                        name
                    ),
                    severity: self.default_severity(),
                    file: file.to_path_buf(),
                    line: node_start_line(call),
                    column: call.start_position().column + 1,
                });
            }
        }

        issues
    }
}

fn first_identifier(sig: Node) -> Option<Node> {
    let mut cursor = sig.walk();
    let found = sig
        .named_children(&mut cursor)
        .find(|c| c.kind() == "identifier");
    found
}

/// `setState(...)` calls made by the lifecycle method itself. Calls inside a
/// nested closure (a listener or a future callback registered in `initState`)
/// run later, after the lifecycle method returns, and are legitimate.
fn direct_set_state_calls<'a>(node: Node<'a>, source: &str, out: &mut Vec<Node<'a>>) {
    if node.kind() == "function_expression" {
        return;
    }
    if node.kind() == "identifier"
        && &source[node.byte_range()] == "setState"
        && dart_ast::call_arguments(node).is_some()
    {
        out.push(node);
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        direct_set_state_calls(child, source, out);
    }
}

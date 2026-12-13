use crate::config::Severity;
use crate::parser::{dart_ast, find_descendants_by_kind, node_start_line};
use crate::reporters::Issue;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

/// Warns when `ref.read` is used inside a `build` method.
pub struct AvoidRefReadInsideBuild;

impl Rule for AvoidRefReadInsideBuild {
    fn name(&self) -> &'static str {
        "avoid-ref-read-inside-build"
    }

    fn description(&self) -> &'static str {
        "Avoid using ref.read inside build methods. Use ref.watch instead."
    }

    fn default_severity(&self) -> Severity {
        Severity::Warning
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();

        let sigs = find_descendants_by_kind(root, "function_signature");
        for sig in sigs {
            if !has_identifier_child(sig, source, "build") {
                continue;
            }

            if let Some(body) = dart_ast::get_signature_body(sig) {
                let body_text = &source[body.byte_range()];
                if !body_text.contains("ref.read") && !body_text.contains("ref?.read") {
                    continue;
                }

                let mut reads = Vec::new();
                direct_ref_reads(body, source, &mut reads);
                for node in reads {
                    issues.push(Issue {
                        rule: self.name().to_string(),
                        message: "Avoid 'ref.read' inside build(). Use 'ref.watch' to reactively rebuild.".to_string(),
                        severity: self.default_severity(),
                        file: file.to_path_buf(),
                        line: node_start_line(node),
                        column: node.start_position().column + 1,
                    });
                }
            }
        }

        issues
    }
}

fn has_identifier_child(node: Node, source: &str, name: &str) -> bool {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "identifier" && &source[child.byte_range()] == name {
            return true;
        }
    }
    false
}

/// `read` identifiers of `ref.read` calls run while `build` runs. Reads
/// inside closures (`onPressed: () => ref.read(...)`) run later, on an event,
/// which is the intended use of `ref.read`.
fn direct_ref_reads<'a>(node: Node<'a>, source: &str, out: &mut Vec<Node<'a>>) {
    if node.kind() == "function_expression" {
        return;
    }
    if node.kind() == "identifier" && &source[node.byte_range()] == "read" {
        let receiver = node
            .parent()
            .filter(|p| p.kind() == "unconditional_assignable_selector")
            .and_then(|p| p.parent())
            .and_then(|gp| gp.prev_sibling());
        if receiver.is_some_and(|r| &source[r.byte_range()] == "ref") {
            out.push(node);
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        direct_ref_reads(child, source, out);
    }
}

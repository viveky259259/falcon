use crate::config::Severity;
use crate::parser::{node_start_line, walk_tree};
use crate::reporters::Issue;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

/// Suggests using `ref.read` instead of `ref.watch` when calling methods
/// on a provider (not subscribing to state changes).
pub struct PreferRefReadForMethods;

impl Rule for PreferRefReadForMethods {
    fn name(&self) -> &'static str {
        "prefer-ref-read-for-methods"
    }

    fn description(&self) -> &'static str {
        "Use ref.read when calling provider methods, not ref.watch."
    }

    fn default_severity(&self) -> Severity {
        Severity::Info
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();

        walk_tree(root, &mut |node| {
            if node.kind() != "identifier" || &source[node.byte_range()] != "ref" {
                return;
            }
            let Some(method) = method_called_on_watch(node, source) else {
                return;
            };
            issues.push(Issue {
                rule: self.name().to_string(),
                message: format!(
                    "Use 'ref.read' instead of 'ref.watch' when calling method '{}'.",
                    method
                ),
                severity: self.default_severity(),
                file: file.to_path_buf(),
                line: node_start_line(node),
                column: node.start_position().column + 1,
            });
        });

        issues
    }
}

/// AsyncValue / union helpers that are meant to be called on a watched value.
const WATCH_HELPERS: &[&str] = &[
    "when",
    "maybeWhen",
    "whenOrNull",
    "whenData",
    "map",
    "maybeMap",
    "mapOrNull",
];

/// For `ref.watch(p).method(...)`, the name of `method`. The grammar lays the
/// chain out as sibling selectors after `ref`: `.watch`, `(p)`, `.method`,
/// `(...)`.
fn method_called_on_watch<'a>(ref_node: Node, source: &'a str) -> Option<&'a str> {
    let watch = ref_node.next_named_sibling()?;
    if member_name(watch, source)? != "watch" {
        return None;
    }
    let watch_args = watch.next_named_sibling()?;
    if !is_call_selector(watch_args) {
        return None;
    }
    let member = watch_args.next_named_sibling()?;
    let method = member_name(member, source)?;
    let call = member.next_named_sibling()?;
    if !is_call_selector(call) || WATCH_HELPERS.contains(&method) {
        return None;
    }
    Some(method)
}

fn member_name<'a>(selector: Node, source: &'a str) -> Option<&'a str> {
    if selector.kind() != "selector" {
        return None;
    }
    let access = selector.named_child(0)?;
    if !matches!(
        access.kind(),
        "unconditional_assignable_selector" | "conditional_assignable_selector"
    ) {
        return None;
    }
    let mut cursor = access.walk();
    let name = access
        .named_children(&mut cursor)
        .find(|c| c.kind() == "identifier")
        .map(|id| &source[id.byte_range()]);
    name
}

fn is_call_selector(node: Node) -> bool {
    node.kind() == "selector"
        && node
            .named_child(0)
            .is_some_and(|c| c.kind() == "argument_part")
}

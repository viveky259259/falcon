use crate::config::Severity;
use crate::parser::{node_start_line, walk_tree};
use crate::reporters::Issue;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

const CONST_ELIGIBLE_WIDGETS: &[&str] = &[
    "Text",
    "Icon",
    "SizedBox",
    "Spacer",
    "Divider",
    "EdgeInsets",
    "BorderRadius",
    "Duration",
    "Offset",
    "Size",
    "Radius",
    "Color",
];

/// Named constructors / static methods on eligible types that are not const.
const NON_CONST_NAMED: &[&str] = &[
    "BorderRadius.circular",
    "BorderRadius.lerp",
    "Color.lerp",
    "Color.alphaBlend",
    "EdgeInsets.lerp",
    "EdgeInsets.fromViewPadding",
    "EdgeInsets.fromWindowPadding",
    "Offset.lerp",
    "Offset.fromDirection",
    "Radius.lerp",
    "Size.lerp",
];

pub struct PreferConstConstructors;

impl Rule for PreferConstConstructors {
    fn name(&self) -> &'static str {
        "prefer-const-constructors"
    }

    fn description(&self) -> &'static str {
        "Prefer using const constructors when all arguments are const-evaluable."
    }

    fn default_severity(&self) -> Severity {
        Severity::Info
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();
        // Byte ranges of calls already reported, so `BorderRadius.all(Radius.circular(16))`
        // is reported once (adding `const` to the outer call covers the inner one).
        let mut reported: Vec<std::ops::Range<usize>> = Vec::new();

        walk_tree(root, &mut |node| {
            if node.kind() != "identifier" {
                return;
            }
            let text = &source[node.byte_range()];
            if !CONST_ELIGIBLE_WIDGETS.contains(&text) {
                return;
            }
            if reported.iter().any(|r| r.contains(&node.start_byte())) {
                return;
            }
            let Some(call_end) = const_call_end(node, source) else {
                return;
            };
            if in_const_context(node) {
                return;
            }
            reported.push(node.start_byte()..call_end);
            issues.push(Issue {
                rule: self.name().to_string(),
                message: format!(
                    "Consider using 'const {}(...)' for better performance.",
                    text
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

/// Following siblings of `node` that belong to the same postfix expression.
fn selectors_after(node: Node) -> Vec<Node> {
    let mut out = Vec::new();
    let mut next = node.next_sibling();
    while let Some(n) = next {
        if n.kind() != "selector" {
            break;
        }
        out.push(n);
        next = n.next_sibling();
    }
    out
}

fn selector_arguments(selector: Node) -> Option<Node> {
    let part = selector.named_child(0)?;
    if part.kind() != "argument_part" {
        return None;
    }
    let mut cursor = part.walk();
    let args = part.children(&mut cursor).find(|c| c.kind() == "arguments");
    args
}

fn selector_member<'a>(selector: Node, source: &'a str) -> Option<&'a str> {
    let inner = selector.named_child(0)?;
    if inner.kind() != "unconditional_assignable_selector" {
        return None;
    }
    let mut cursor = inner.walk();
    let ident = inner
        .children(&mut cursor)
        .find(|c| c.kind() == "identifier")
        .map(|c| &source[c.byte_range()]);
    ident
}

/// If `type_node` starts a constructor call (`Type(...)` or `Type.named(...)`)
/// whose arguments are all compile-time constants, returns the call's end byte.
/// Type mentions that are not calls (`Color? color`, `widget<Text>(...)`) and
/// calls with runtime arguments (`Text(label)`) return `None`.
fn const_call_end(type_node: Node, source: &str) -> Option<usize> {
    let type_name = &source[type_node.byte_range()];
    let selectors = selectors_after(type_node);
    let (args_selector, rest) = match selectors.as_slice() {
        [args, rest @ ..] if selector_arguments(*args).is_some() => (*args, rest),
        [member, args, rest @ ..] if selector_arguments(*args).is_some() => {
            let member = selector_member(*member, source)?;
            if NON_CONST_NAMED.contains(&format!("{type_name}.{member}").as_str()) {
                return None;
            }
            (*args, rest)
        }
        _ => return None,
    };
    // `Text('a').data` is a member access on the instance, not a bare constructor.
    if !rest.is_empty() {
        return None;
    }
    let args = selector_arguments(args_selector)?;
    all_args_const(args, source).then(|| args_selector.end_byte())
}

fn all_args_const(args: Node, source: &str) -> bool {
    let mut cursor = args.walk();
    let all = args
        .children(&mut cursor)
        .filter(|c| c.kind() == "argument" || c.kind() == "named_argument")
        .all(|arg| {
            let arg = if arg.kind() == "argument" {
                match arg.named_child(0) {
                    Some(n) if n.kind() == "named_argument" => n,
                    _ => arg,
                }
            } else {
                arg
            };
            let mut c = arg.walk();
            let parts: Vec<Node> = arg
                .named_children(&mut c)
                .filter(|n| n.kind() != "label")
                .collect();
            is_const_expression(&parts, source)
        });
    all
}

/// Whether a flattened expression (a head node plus its selectors) is a
/// compile-time constant.
fn is_const_expression(parts: &[Node], source: &str) -> bool {
    let Some(head) = parts.first() else {
        return false;
    };
    if parts.len() == 1 {
        return match head.kind() {
            "decimal_integer_literal"
            | "decimal_floating_point_literal"
            | "hex_integer_literal"
            | "true"
            | "false"
            | "null_literal"
            | "const_object_expression" => true,
            "string_literal" => !has_descendant(*head, "template_substitution"),
            "unary_expression" => {
                let mut c = head.walk();
                let inner: Vec<Node> = head
                    .named_children(&mut c)
                    .filter(|n| n.kind() != "prefix_operator")
                    .collect();
                is_const_expression(&inner, source)
            }
            "identifier" => looks_like_constant(&source[head.byte_range()]),
            _ => false,
        };
    }
    if head.kind() != "identifier" {
        return false;
    }
    let head_text = &source[head.byte_range()];
    // `Colors.red`, `FontWeight.w300`, `TextOverflow.ellipsis`: static consts / enum values.
    if parts.len() == 2 && starts_upper(head_text) && selector_member(parts[1], source).is_some() {
        return true;
    }
    // A nested eligible constructor with const args, e.g. `Radius.circular(16)`.
    CONST_ELIGIBLE_WIDGETS.contains(&head_text) && const_call_end(*head, source).is_some()
}

fn looks_like_constant(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next() == Some('k') && chars.next().is_some_and(|c| c.is_ascii_uppercase())
}

fn starts_upper(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

fn has_descendant(node: Node, kind: &str) -> bool {
    let mut found = false;
    walk_tree(node, &mut |n| {
        if n.kind() == kind {
            found = true;
        }
    });
    found
}

/// True when the node already sits inside a const expression or a const
/// declaration, where an extra `const` is redundant.
fn in_const_context(node: Node) -> bool {
    let mut cur = node.parent();
    while let Some(n) = cur {
        match n.kind() {
            "const_object_expression" => return true,
            "list_literal" | "set_or_map_literal" => {
                if n.child(0).is_some_and(|c| c.kind() == "const") {
                    return true;
                }
            }
            "initialized_variable_definition" | "static_final_declaration_list" => {
                let decl = if n.kind() == "initialized_variable_definition" {
                    Some(n)
                } else {
                    n.parent()
                };
                if let Some(decl) = decl {
                    let mut c = decl.walk();
                    if decl.children(&mut c).any(|k| k.kind() == "const") {
                        return true;
                    }
                }
                if n.kind() == "static_final_declaration_list"
                    && n.prev_sibling().is_some_and(|p| p.kind() == "const")
                {
                    return true;
                }
            }
            "function_body" | "class_body" | "function_expression_body" => return false,
            _ => {}
        }
        cur = n.parent();
    }
    false
}

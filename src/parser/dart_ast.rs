use tree_sitter::Node;

pub const CLASS_DECLARATION: &str = "class_declaration";
pub const FUNCTION_DECLARATION: &str = "function_signature";
pub const FUNCTION_BODY: &str = "function_body";
pub const METHOD_DECLARATION: &str = "method_signature";
pub const CONSTRUCTOR_DECLARATION: &str = "constructor_signature";
pub const FORMAL_PARAMETER_LIST: &str = "formal_parameter_list";
pub const FORMAL_PARAMETER: &str = "formal_parameter";
pub const BLOCK: &str = "block";
pub const IF_STATEMENT: &str = "if_statement";
pub const FOR_STATEMENT: &str = "for_statement";
pub const WHILE_STATEMENT: &str = "while_statement";
pub const DO_STATEMENT: &str = "do_statement";
pub const SWITCH_STATEMENT: &str = "switch_statement";
pub const SWITCH_CASE: &str = "switch_expression_case";
pub const TRY_STATEMENT: &str = "try_statement";
pub const CATCH_CLAUSE: &str = "catch_clause";
pub const CONDITIONAL_EXPRESSION: &str = "conditional_expression";
pub const BINARY_EXPRESSION: &str = "binary_expression";
pub const RETURN_STATEMENT: &str = "return_statement";
pub const VARIABLE_DECLARATION: &str = "initialized_variable_definition";
pub const IMPORT_DIRECTIVE: &str = "import_or_export";
pub const LIBRARY_DIRECTIVE: &str = "library_name";
pub const PART_DIRECTIVE: &str = "part_directive";
pub const PART_OF_DIRECTIVE: &str = "part_of_directive";
pub const ENUM_DECLARATION: &str = "enum_declaration";
pub const MIXIN_DECLARATION: &str = "mixin_declaration";
pub const EXTENSION_DECLARATION: &str = "extension_declaration";
pub const TYPE_ALIAS: &str = "type_alias";
pub const TOP_LEVEL_DEFINITION: &str = "top_level_definition";
pub const IDENTIFIER: &str = "identifier";
pub const TYPE_IDENTIFIER: &str = "type_identifier";
pub const STRING_LITERAL: &str = "string_literal";
pub const NUMBER_LITERAL: &str = "decimal_integer_literal";
pub const FLOATING_POINT_LITERAL: &str = "decimal_floating_point_literal";
pub const HEX_LITERAL: &str = "hex_integer_literal";
pub const COMMENT: &str = "comment";
pub const DOCUMENTATION_COMMENT: &str = "documentation_comment";
pub const EXPRESSION_STATEMENT: &str = "expression_statement";
pub const INVOCATION: &str = "selector";
pub const ARGUMENT_LIST: &str = "arguments";
pub const ASSIGNMENT_EXPRESSION: &str = "assignment_expression";
pub const CLASS_BODY: &str = "class_body";
pub const DECLARATION: &str = "declaration";
pub const SUPER_CLASS: &str = "superclass";
pub const INTERFACES: &str = "interfaces";
pub const MIXINS: &str = "mixins";

pub fn is_function_like(node: Node) -> bool {
    matches!(
        node.kind(),
        "function_signature" | "method_signature" | "constructor_signature"
    )
}

pub fn is_class_like(node: Node) -> bool {
    matches!(
        node.kind(),
        "class_declaration" | "enum_declaration" | "mixin_declaration" | "extension_declaration"
    )
}

pub fn is_declaration(node: Node) -> bool {
    matches!(
        node.kind(),
        "class_declaration"
            | "enum_declaration"
            | "mixin_declaration"
            | "extension_declaration"
            | "type_alias"
            | "function_signature"
            | "initialized_variable_definition"
    )
}

pub fn is_control_flow(node: Node) -> bool {
    matches!(
        node.kind(),
        "if_statement"
            | "for_statement"
            | "while_statement"
            | "do_statement"
            | "switch_statement"
            | "try_statement"
    )
}

pub fn get_declaration_name<'a>(node: Node<'a>, source: &'a str) -> Option<&'a str> {
    // Prefer the grammar's `name` field: the first identifier child can be a
    // return type (`dynamic f()`, `String g()`), not the declared name.
    if let Some(name) = node.child_by_field_name("name") {
        return Some(&source[name.byte_range()]);
    }
    // In a signature the return type comes first as a `type_identifier`
    // (`Future<void> _press(...)`), so the name is the first `identifier`.
    if matches!(
        node.kind(),
        "function_signature" | "getter_signature" | "setter_signature"
    ) {
        let mut cursor = node.walk();
        let name = node
            .children(&mut cursor)
            .find(|c| c.kind() == "identifier")
            .map(|c| &source[c.byte_range()]);
        if name.is_some() {
            return name;
        }
    }
    if node.kind() == "operator_signature" {
        if let Some(name) = operator_name(node, source) {
            return Some(name);
        }
    }
    if node.kind() == "method_signature" {
        let mut cursor = node.walk();
        let inner = node.children(&mut cursor).find(|c| {
            matches!(
                c.kind(),
                "function_signature" | "getter_signature" | "setter_signature"
            )
        });
        if let Some(inner) = inner {
            if let Some(name) = get_declaration_name(inner, source) {
                return Some(name);
            }
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "identifier" || child.kind() == "type_identifier" {
            return Some(&source[child.byte_range()]);
        }
    }
    // For method_signature, the name lives inside a nested signature
    // (function, getter, setter, operator or constructor).
    let mut cursor2 = node.walk();
    for child in node.children(&mut cursor2) {
        if child.kind().ends_with("_signature") {
            // A named constructor's `name` field spans several nodes
            // (`Q`, `.`, `named`); take them all so it reads `Q.named`.
            let mut c = child.walk();
            let parts: Vec<Node> = child.children_by_field_name("name", &mut c).collect();
            if let (Some(first), Some(last)) = (parts.first(), parts.last()) {
                return Some(&source[first.start_byte()..last.end_byte()]);
            }
            if child.kind() == "operator_signature" {
                if let Some(name) = operator_name(child, source) {
                    return Some(name);
                }
            }
            let mut inner = child.walk();
            for inner_child in child.children(&mut inner) {
                if inner_child.kind() == "identifier" {
                    return Some(&source[inner_child.byte_range()]);
                }
            }
        }
    }
    None
}

/// `bool operator ==(Object other)` → `"operator =="`: an operator has no
/// identifier, so name it from the keyword up to its parameters rather than
/// by its return type.
fn operator_name<'a>(node: Node<'a>, source: &'a str) -> Option<&'a str> {
    let mut start = None;
    let mut end = node.end_byte();
    let mut cursor = node.walk();
    for part in node.children(&mut cursor) {
        match part.kind() {
            "operator" => start = Some(part.start_byte()),
            "formal_parameter_list" => end = part.start_byte(),
            _ => {}
        }
    }
    start.map(|start| source[start..end].trim())
}

/// The signature node that owns a function's parameters: the nested
/// signature for a `method_signature`, otherwise the node itself.
pub fn inner_signature(node: Node) -> Node {
    if node.kind() == "method_signature" {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.kind().ends_with("_signature") {
                return child;
            }
        }
    }
    node
}

pub fn get_function_parameters(node: Node) -> Vec<Node> {
    let mut params = Vec::new();
    let mut cursor = node.walk();

    for child in node.children(&mut cursor) {
        if child.kind() == "formal_parameter_list" {
            let mut param_cursor = child.walk();
            for param_child in child.children(&mut param_cursor) {
                if param_child.kind() == "formal_parameter" {
                    params.push(param_child);
                }
            }
            break;
        }
    }

    params
}

/// The `function_body` that belongs to a signature node.
///
/// The body is the signature's next sibling. Top-level functions are
/// siblings in `program`, so searching the parent for any body would return
/// the first function's body for all of them. Pass a method's
/// `method_signature`, not the `function_signature` nested inside it: the
/// nested one has no sibling body, so callers that walk both kinds see each
/// method once.
pub fn get_function_body(node: Node) -> Option<Node> {
    let mut sibling = node.next_named_sibling();
    while let Some(candidate) = sibling {
        match candidate.kind() {
            "function_body" => return Some(candidate),
            "comment" | "documentation_comment" => sibling = candidate.next_named_sibling(),
            _ => return None,
        }
    }
    None
}

/// The body of any function or method signature.
///
/// Unlike [`get_function_body`], this also accepts the `function_signature`
/// nested in a method's `method_signature`, whose body is the outer
/// signature's sibling. Use it when walking `function_signature` nodes and
/// both top-level functions and class methods should be seen.
pub fn get_signature_body(node: Node) -> Option<Node> {
    get_function_body(node).or_else(|| {
        node.parent()
            .filter(|p| p.kind() == METHOD_DECLARATION)
            .and_then(get_function_body)
    })
}

/// Whether the method owning `signature` carries an `@override` annotation.
pub fn has_override_annotation(signature: Node, source: &str) -> bool {
    let method = match signature.parent() {
        Some(p) if p.kind() == METHOD_DECLARATION => p,
        _ => signature,
    };
    let mut prev = method.prev_named_sibling();
    while let Some(node) = prev {
        match node.kind() {
            "annotation" if &source[node.byte_range()] == "@override" => return true,
            "annotation" | "comment" | "documentation_comment" => {}
            _ => return false,
        }
        prev = node.prev_named_sibling();
    }
    false
}

/// The `arguments` node of a call whose callee ends at `callee`.
///
/// The grammar lays a call out as flat siblings: `Foo` `<T>` `.named` `(...)`.
/// Starting from the callee identifier, this skips type-argument and
/// named-constructor selectors and returns the first argument list.
pub fn call_arguments(callee: Node) -> Option<Node> {
    let mut next = callee.next_named_sibling();
    while let Some(sel) = next {
        if sel.kind() != "selector" {
            return None;
        }
        let inner = sel.named_child(0)?;
        match inner.kind() {
            "argument_part" => {
                let mut cursor = inner.walk();
                let args = inner
                    .named_children(&mut cursor)
                    .find(|c| c.kind() == "arguments");
                return args;
            }
            "type_arguments" | "unconditional_assignable_selector" => {}
            _ => return None,
        }
        next = sel.next_named_sibling();
    }
    None
}

/// The `named_argument` nodes of an `arguments` node, keyed by label.
pub fn named_arguments<'a>(arguments: Node<'a>, source: &'a str) -> Vec<(&'a str, Node<'a>)> {
    let mut out = Vec::new();
    let mut cursor = arguments.walk();
    for arg in arguments.named_children(&mut cursor) {
        let Some(named) = arg.named_child(0).filter(|n| n.kind() == "named_argument") else {
            continue;
        };
        if let Some(label) = named.named_child(0).filter(|l| l.kind() == "label") {
            let name = source[label.byte_range()].trim_end_matches(':').trim();
            out.push((name, named));
        }
    }
    out
}

/// Number of argument nodes (positional and named) in an `arguments` node.
pub fn argument_count(arguments: Node) -> usize {
    let mut cursor = arguments.walk();
    let count = arguments
        .named_children(&mut cursor)
        .filter(|c| c.kind() == "argument")
        .count();
    count
}

pub fn get_class_methods(node: Node) -> Vec<Node> {
    let mut methods = Vec::new();
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "class_body" {
            let mut body_cursor = child.walk();
            for body_child in child.children(&mut body_cursor) {
                if body_child.kind() == "class_member" || body_child.kind() == "declaration" {
                    let mut decl_cursor = body_child.walk();
                    for decl_child in body_child.children(&mut decl_cursor) {
                        if is_function_like(decl_child) {
                            methods.push(decl_child);
                        }
                    }
                }
            }
        }
    }
    methods
}

pub fn get_class_superclass(node: Node, source: &str) -> Option<String> {
    find_named_type_after_keyword(node, source, "extends")
}

pub fn get_class_mixins(node: Node, source: &str) -> Vec<String> {
    find_named_types_after_keyword(node, source, "with")
}

pub fn get_class_interfaces(node: Node, source: &str) -> Vec<String> {
    find_named_types_after_keyword(node, source, "implements")
}

pub fn get_method_names(node: Node, source: &str) -> Vec<String> {
    get_class_methods(node)
        .into_iter()
        .filter_map(|method| get_declaration_name(method, source).map(ToString::to_string))
        .collect()
}

fn find_named_type_after_keyword(node: Node, source: &str, keyword: &str) -> Option<String> {
    find_named_types_after_keyword(node, source, keyword)
        .into_iter()
        .next()
}

fn find_named_types_after_keyword(node: Node, source: &str, keyword: &str) -> Vec<String> {
    let text = node.utf8_text(source.as_bytes()).unwrap_or("");
    let Some(after_keyword) = text.split_once(keyword).map(|(_, after)| after) else {
        return Vec::new();
    };
    let mut end = after_keyword
        .find(['{', '\n'])
        .unwrap_or(after_keyword.len());
    for boundary in [" extends ", " with ", " implements "] {
        if boundary.trim() != keyword {
            if let Some(pos) = after_keyword.find(boundary) {
                end = end.min(pos);
            }
        }
    }
    after_keyword[..end]
        .split([',', '<', '>', ' '])
        .map(str::trim)
        .filter(|part| {
            !part.is_empty()
                && *part != "with"
                && *part != "implements"
                && part
                    .chars()
                    .next()
                    .is_some_and(|ch| ch == '_' || ch.is_alphabetic())
        })
        .map(ToString::to_string)
        .collect()
}

#[cfg(test)]
mod tests;

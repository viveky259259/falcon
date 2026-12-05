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
mod tests {
    //! Helper coverage for AST classification predicates and name extraction.
    use super::*;
    use crate::parser::{find_descendants_by_kind, DartParser};

    fn parse(src: &str) -> tree_sitter::Tree {
        let mut p = DartParser::new().unwrap();
        p.parse(src).unwrap()
    }

    #[test]
    fn classification_predicates_split_class_like_and_function_like() {
        let src = r#"
            class C {}
            enum E { a, b }
            mixin M {}
            extension X on String { void foo() {} }
            int top() => 1;
        "#;
        let tree = parse(src);
        let root = tree.root_node();

        for kind in [
            "class_declaration",
            "enum_declaration",
            "mixin_declaration",
            "extension_declaration",
        ] {
            for n in find_descendants_by_kind(root, kind) {
                assert!(is_class_like(n), "{} should be class-like", kind);
                assert!(is_declaration(n), "{} should be a declaration", kind);
                assert!(!is_function_like(n), "{} should NOT be function-like", kind);
            }
        }

        let fns = find_descendants_by_kind(root, "function_signature");
        assert!(!fns.is_empty(), "expected at least one function_signature");
        for n in fns {
            assert!(is_function_like(n));
            assert!(!is_class_like(n));
        }
    }

    #[test]
    fn get_declaration_name_names_operators_not_their_return_type() {
        let src = "class V {\n\
                     bool operator ==(Object o) => true;\n\
                     int operator [](int i) => i;\n\
                     operator []=(int i, int v) {}\n\
                     V operator -() => this;\n\
                   }";
        let tree = parse(src);
        let root = tree.root_node();
        let names = |kind: &str| -> Vec<&str> {
            find_descendants_by_kind(root, kind)
                .into_iter()
                .filter_map(|n| get_declaration_name(n, src))
                .collect()
        };
        let expected = ["operator ==", "operator []", "operator []=", "operator -"];
        assert_eq!(names("operator_signature"), expected);
        assert_eq!(names("method_signature"), expected);
    }

    #[test]
    fn get_declaration_name_extracts_class_name_and_handles_anonymous() {
        let src = "class Widget {} void main() { { } }";
        let tree = parse(src);
        let root = tree.root_node();

        let class = find_descendants_by_kind(root, "class_declaration")
            .into_iter()
            .next()
            .expect("class_declaration");
        assert_eq!(get_declaration_name(class, src), Some("Widget"));

        // A `block` has no identifier child, so name extraction returns None.
        let blocks = find_descendants_by_kind(root, "block");
        assert!(!blocks.is_empty());
        for b in blocks {
            assert!(get_declaration_name(b, src).is_none());
        }
    }

    #[test]
    fn get_declaration_name_handles_generics_getters_and_methods() {
        let src = "Future<void> main() async {}\n\
                   int add(int a) => a;\n\
                   class W {\n\
                     Widget build(BuildContext c) { return c; }\n\
                     List<int> get items => [];\n\
                     static Stream<T> s<T>() => x;\n\
                     void plain() {}\n\
                   }";
        let tree = parse(src);
        let root = tree.root_node();
        let names = |kind: &str| -> Vec<&str> {
            find_descendants_by_kind(root, kind)
                .into_iter()
                .filter_map(|n| get_declaration_name(n, src))
                .collect()
        };

        assert_eq!(
            names("function_signature"),
            ["main", "add", "build", "s", "plain"]
        );
        assert_eq!(names("method_signature"), ["build", "items", "s", "plain"]);
        assert_eq!(names("getter_signature"), ["items"]);
    }

    #[test]
    fn get_declaration_name_skips_return_types() {
        let src =
            "dynamic fetch() => null;\nString greet() => 'hi';\nclass C { dynamic m() => 1; }";
        let tree = parse(src);
        let root = tree.root_node();

        let names: Vec<_> = find_descendants_by_kind(root, "function_signature")
            .into_iter()
            .filter_map(|n| get_declaration_name(n, src))
            .collect();
        assert_eq!(names, vec!["fetch", "greet", "m"]);

        let method = find_descendants_by_kind(root, "method_signature")
            .into_iter()
            .next()
            .expect("method_signature");
        assert_eq!(get_declaration_name(method, src), Some("m"));
    }

    #[test]
    fn function_param_and_class_method_helpers_agree_with_grammar() {
        // Two-arg function → two formal parameters.
        let src1 = "int add(int a, int b) => a + b;";
        let tree1 = parse(src1);
        let sig = find_descendants_by_kind(tree1.root_node(), "function_signature")
            .into_iter()
            .next()
            .expect("function_signature");
        assert_eq!(get_function_parameters(sig).len(), 2);

        // `class A` has two methods (`m`, `n`); `field` must NOT be counted.
        let src2 = "class A { void m() {} int n(int x) => x; int field = 0; }";
        let tree2 = parse(src2);
        let class = find_descendants_by_kind(tree2.root_node(), "class_declaration")
            .into_iter()
            .next()
            .unwrap();
        let methods = get_class_methods(class);
        assert!(methods.len() >= 2, "got {}", methods.len());
        for m in methods {
            assert!(is_function_like(m));
        }
    }

    #[test]
    fn signature_names_skip_return_types_and_bodies_are_per_function() {
        let src = "int first() { return 1; }\nString second() { return 'b'; }\n\
                   class C { Widget build(int x) { return x; } }";
        let tree = parse(src);
        let root = tree.root_node();

        let sigs = find_descendants_by_kind(root, "function_signature");
        let names: Vec<_> = sigs
            .iter()
            .map(|s| get_declaration_name(*s, src).unwrap())
            .collect();
        assert_eq!(names, vec!["first", "second", "build"]);

        // Each top-level function finds its own body, not the first one.
        let body = get_function_body(sigs[1]).expect("second body");
        assert_eq!(&src[body.byte_range()], "{ return 'b'; }");

        // A method is named and bodied through its method_signature; the
        // nested function_signature has no body of its own.
        let method = find_descendants_by_kind(root, "method_signature")[0];
        assert_eq!(get_declaration_name(method, src), Some("build"));
        assert!(get_function_body(method).is_some());
        assert!(get_function_body(sigs[2]).is_none());
        assert_eq!(get_function_parameters(inner_signature(method)).len(), 1);
    }

    #[test]
    fn operator_methods_are_named_after_the_operator() {
        let src = "class P { @override bool operator ==(Object other) => true; }";
        let tree = parse(src);
        let method = find_descendants_by_kind(tree.root_node(), "method_signature")[0];
        assert_eq!(get_declaration_name(method, src), Some("operator =="));
    }

    #[test]
    fn constructors_are_named_with_their_constructor_name() {
        let src = "class Q { Q(int a) {} Q.named(int n) {} factory Q.make() { return Q(1); } }";
        let tree = parse(src);
        let names: Vec<_> = find_descendants_by_kind(tree.root_node(), "method_signature")
            .into_iter()
            .map(|m| get_declaration_name(m, src))
            .collect();
        assert_eq!(names, vec![Some("Q"), Some("Q.named"), Some("Q.make")]);
    }
}
